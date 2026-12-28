#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod format;
mod icons;
mod state;
mod theme;
mod ui;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use rune::tray::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};
use rune::{App, AppSpec, KeyEvent, Titlebar, Tx};
use veyance_core::{AddDownloadRequest, EngineEvent, EngineHandle, validate_download_url};

use crate::state::{SCENES, VeyanceApp};
use crate::theme::ThemeMode;

static WINDOW_VISIBLE: AtomicBool = AtomicBool::new(true);

fn is_headless_invocation(args: &[String]) -> bool {
    args.iter().any(|a| {
        matches!(
            a.as_str(),
            "--snap"
                | "--tree"
                | "--list-scenes"
                | "--script"
                | "--scene"
                | "--strip"
                | "--video"
                | "--html"
                | "--help"
                | "-h"
        )
    })
}

fn fixture_arg(args: &[String]) -> Option<&str> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--fixture" {
            return iter.next().map(String::as_str);
        }
        if let Some(rest) = arg.strip_prefix("--fixture=") {
            return Some(rest);
        }
    }
    None
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn protocol_download_url(args: &[String]) -> Option<String> {
    for arg in args {
        let lower = arg.to_ascii_lowercase();
        if !lower.starts_with("veyance://") {
            continue;
        }
        let query = arg.split_once('?')?.1;
        for pair in query.split('&') {
            if let Some((key, val)) = pair.split_once('=')
                && key.eq_ignore_ascii_case("url")
            {
                let decoded = percent_decode(val);
                if let Ok(valid) = validate_download_url(&decoded) {
                    return Some(valid.to_string());
                }
            }
        }
    }
    None
}

fn build_tray_icon() -> TrayIcon {
    let size = 16usize;
    let mut pixels = vec![0u8; size * size * 4];
    let set_px = |buf: &mut [u8], x: usize, y: usize, r: u8, g: u8, b: u8, a: u8| {
        if x < size && y < size {
            let idx = (y * size + x) * 4;
            buf[idx] = r;
            buf[idx + 1] = g;
            buf[idx + 2] = b;
            buf[idx + 3] = a;
        }
    };

    for y in 2..14 {
        let t = (y - 2) as f32 / 11.0;
        let dx = ((1.0 - t) * 6.0).round() as usize;
        let left = 7usize.saturating_sub(dx);
        let right = (8 + dx).min(15);
        set_px(&mut pixels, left, y, 240, 108, 52, 255);
        set_px(&mut pixels, left.saturating_add(1), y, 240, 108, 52, 255);
        set_px(&mut pixels, right, y, 240, 108, 52, 255);
        set_px(&mut pixels, right.saturating_sub(1), y, 240, 108, 52, 255);
    }
    for y in 3..9 {
        let t = (y - 3) as f32 / 5.0;
        let dx = ((1.0 - t) * 2.5).round() as usize;
        let left = 7usize.saturating_sub(dx);
        let right = (8 + dx).min(15);
        set_px(&mut pixels, left, y, 245, 232, 212, 255);
        set_px(&mut pixels, right, y, 245, 232, 212, 255);
    }

    TrayIcon::rgba(size as u32, size as u32, pixels)
}

fn on_key(app: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx) -> bool {
    app.handle_key(ev, tx)
}

fn on_poll(app: &mut VeyanceApp, _now_secs: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    if let Some(toast) = &app.toast {
        let now = Instant::now();
        if now >= toast.expires_at {
            app.toast = None;
            changed = true;
        } else {
            tx.wake_after(toast.expires_at.saturating_duration_since(now));
        }
    }
    changed
}

fn on_close(app: &mut VeyanceApp, tx: &mut Tx) {
    if !app.snapshot.config.close_to_tray || !app.tray_available {
        tx.quit();
    } else {
        WINDOW_VISIBLE.store(false, Ordering::Relaxed);
    }
}

fn on_quit(app: &mut VeyanceApp, _: &mut Tx) {
    if let Some(engine) = app.engine.take() {
        engine.shutdown();
    }
}

fn on_focus(app: &mut VeyanceApp, focused: bool, tx: &mut Tx) {
    if focused {
        WINDOW_VISIBLE.store(true, Ordering::Relaxed);
        if app.snapshot.config.clipboard_monitor {
            tx.read_clipboard(|s: &mut VeyanceApp, content, _| {
                s.check_clipboard_text(content.text());
            });
        }
    }
}

fn init_empty() -> VeyanceApp {
    VeyanceApp::new(None, None, false)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    if args.iter().any(|a| a == "--uninstall") {
        match veyance_win_install::uninstall_self() {
            Ok(()) => std::process::exit(0),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        }
    }
    let protocol_url = protocol_download_url(&args);
    let headless = is_headless_invocation(&args);
    let fixture = fixture_arg(&args).map(str::to_owned);

    let spec = AppSpec {
        min_size: Some((760.0, 500.0)),
        scenes: SCENES,
        on_key: Some(on_key),
        poll: Some(on_poll),
        ..AppSpec::new("Veyance", (1200.0, 760.0), init_empty, ui::view)
    };

    if headless {
        App::new(spec).titlebar(Titlebar::new(48.0)).run();
        return;
    }

    if let Some(scene_name) = fixture {
        let app = App::new(spec).titlebar(Titlebar::new(48.0)).init(move || {
            let mut state = VeyanceApp::new(None, None, false);
            if let Some((_, apply)) = SCENES.iter().find(|(n, _)| *n == scene_name) {
                apply(&mut state);
            }
            state
        });
        app.run();
        return;
    }

    if !rune::single_instance("dev.veyance.app") {
        return;
    }

    let app = App::new(spec)
        .titlebar(Titlebar::new(48.0))
        .keep_running()
        .release_gpu_when_closed()
        .on_close(on_close)
        .on_quit(on_quit)
        .on_focus(on_focus);

    let handle = app.handle();
    let handle_for_engine = handle.clone();
    let (engine, startup_error) = match EngineHandle::start(
        None,
        Arc::new(move |ev| {
            let should_open = matches!(ev, EngineEvent::ConfirmCapture(_));
            if should_open {
                WINDOW_VISIBLE.store(true, Ordering::Relaxed);
                handle_for_engine.open();
            }
            handle_for_engine.update_if(move |s, tx| {
                s.apply_engine_event(ev, Some(tx));
                should_open || WINDOW_VISIBLE.load(Ordering::Relaxed)
            });
        }),
    ) {
        Ok(eng) => {
            if let Some(url) = protocol_url {
                eng.add_download(AddDownloadRequest::new(url));
            }
            (Some(eng), None)
        }
        Err(err) => (None, Some(err)),
    };

    let initial_scheme = engine
        .as_ref()
        .map(|e| ThemeMode::parse(&e.snapshot().config.theme_mode).color_scheme())
        .unwrap_or_default();

    let tray_engine = engine.clone();
    let tray_handle = handle.clone();
    let tray_menu = vec![
        TrayItem::Action {
            id: String::from("show"),
            label: String::from("Show Veyance"),
            enabled: true,
        },
        TrayItem::Separator,
        TrayItem::Action {
            id: String::from("pause-all"),
            label: String::from("Pause All"),
            enabled: true,
        },
        TrayItem::Action {
            id: String::from("resume-all"),
            label: String::from("Resume All"),
            enabled: true,
        },
        TrayItem::Separator,
        TrayItem::Action {
            id: String::from("quit"),
            label: String::from("Quit"),
            enabled: true,
        },
    ];
    let tray_spec = TraySpec::new("dev.veyance.app", "Veyance", build_tray_icon())
        .tooltip("Veyance Download Manager")
        .menu(tray_menu);
    let tray = Tray::new(tray_spec, move |ev| match ev {
        TrayEvent::Activate { .. } => {
            WINDOW_VISIBLE.store(true, Ordering::Relaxed);
            tray_handle.open();
        }
        TrayEvent::Menu(id) => match id.as_str() {
            "show" => {
                WINDOW_VISIBLE.store(true, Ordering::Relaxed);
                tray_handle.open();
            }
            "pause-all" => {
                if let Some(eng) = &tray_engine {
                    eng.pause_all();
                }
            }
            "resume-all" => {
                if let Some(eng) = &tray_engine {
                    eng.resume_all();
                }
            }
            "quit" => {
                tray_handle.quit();
            }
            _ => {}
        },
        _ => {}
    })
    .ok();
    let tray_available = tray.is_some();

    app.color_scheme(initial_scheme)
        .init(move || {
            #[cfg_attr(not(windows), allow(unused_mut))]
            let mut state = VeyanceApp::new(engine, startup_error, tray_available);
            #[cfg(windows)]
            if state.engine.is_some() {
                let reg_enabled = veyance_win_install::is_launch_at_login_enabled();
                if state.snapshot.config.launch_at_login != reg_enabled {
                    let mut cfg = state.snapshot.config.clone();
                    cfg.launch_at_login = reg_enabled;
                    state.update_config(cfg);
                }
            }
            state
        })
        .run();
}
