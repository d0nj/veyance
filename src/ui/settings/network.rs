use rune::{El, TextStyle, Tx, col, row, text};
use rune_kit::TextInput;
use veyance_core::{APP_VERSION, GITHUB_REPO, ProxyMode, UpdateState};

use crate::format::{format_percent, format_ram_mb, proxy_mode_from_index, proxy_mode_index};
use crate::icons;
use crate::state::VeyanceApp;
use crate::theme::{MotionMode, ThemeMode, VeyanceTheme};
use crate::ui::controls::{machined_segment, machined_switch, plate_btn, primary_btn, spec_chip};
use crate::ui::settings::setting_row;

fn kv_row(label: &'static str, value: String, theme: &VeyanceTheme) -> El {
    row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(16.0)
        .py(10.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], theme.border_subtle)
        .child(
            text(label)
                .font(TextStyle::new(12.5, 500.0).lh(16.0))
                .color(theme.fg_muted),
        )
        .child(
            text(value)
                .font(TextStyle::new(12.5, 500.0).lh(16.0))
                .font_features([(*b"tnum", 1)])
                .color(theme.fg)
                .truncate_middle(),
        )
}

pub(super) fn proxy_section(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    let proxy_mode = app.snapshot.config.proxy.mode;
    let mut body = col().w_full().child(setting_row(
        "Proxy mode",
        None,
        machined_segment(
            "settings-proxy-mode",
            &[("System", None), ("Direct", None), ("Manual", None)],
            Some(proxy_mode_index(proxy_mode)),
            theme,
            |s: &mut VeyanceApp, idx, tx| {
                s.apply_proxy_settings(proxy_mode_from_index(idx), Some(tx));
            },
        ),
        theme,
    ));

    if proxy_mode == ProxyMode::Manual {
        body = body
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .pb(8.0)
                    .child(
                        TextInput::new(&app.settings_form.proxy_url)
                            .placeholder("http://127.0.0.1:8080 or socks5://127.0.0.1:1080")
                            .width(None)
                            .height(28.0)
                            .on_edit(|s: &mut VeyanceApp| &mut s.settings_form.proxy_url)
                            .build(&theme.kit)
                            .grow(1.0)
                            .min_w(0.0)
                            .key("settings-proxy-url"),
                    )
                    .child(plate_btn(
                        "settings-proxy-save",
                        "Save proxy",
                        None,
                        28.0,
                        false,
                        theme,
                        |s: &mut VeyanceApp, tx: &mut Tx| {
                            s.apply_proxy_settings(ProxyMode::Manual, Some(tx));
                        },
                    )),
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .pb(12.0)
                    .child(
                        TextInput::new(&app.settings_form.proxy_user)
                            .placeholder("Username (optional)")
                            .width(None)
                            .height(28.0)
                            .on_edit(|s: &mut VeyanceApp| &mut s.settings_form.proxy_user)
                            .build(&theme.kit)
                            .grow(1.0)
                            .min_w(0.0)
                            .key("settings-proxy-user"),
                    )
                    .child(
                        TextInput::new(&app.settings_form.proxy_pass)
                            .placeholder("Password (optional)")
                            .secure()
                            .width(None)
                            .height(28.0)
                            .on_edit(|s: &mut VeyanceApp| &mut s.settings_form.proxy_pass)
                            .build(&theme.kit)
                            .grow(1.0)
                            .min_w(0.0)
                            .key("settings-proxy-pass"),
                    ),
            );
    }

    body
}

pub(super) fn rpc_section(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    let cfg = &app.snapshot.config;
    let token_copy = cfg.rpc_token.clone();
    let masked_token = if cfg.rpc_token.len() > 8 {
        format!(
            "{}••••••••{}",
            &cfg.rpc_token[..4],
            &cfg.rpc_token[cfg.rpc_token.len() - 4..]
        )
    } else {
        String::from("••••••••")
    };
    let curl_example = format!(
        "curl -X POST http://127.0.0.1:{}/api/v1/downloads -H \"Authorization: Bearer {}\" -H \"Content-Type: application/json\" -d '{{\"url\":\"https://example.com/file.zip\"}}'",
        cfg.rpc_port, cfg.rpc_token
    );

    col()
        .w_full()
        .child(setting_row(
            "Browser API",
            Some("Accept authenticated requests on 127.0.0.1"),
            machined_switch(
                "settings-rpc-enabled",
                "Enable Browser API",
                cfg.rpc_enabled,
                theme,
                |s: &mut VeyanceApp, _| {
                    let mut next = s.snapshot.config.clone();
                    next.rpc_enabled = !next.rpc_enabled;
                    s.update_config(next);
                },
            ),
            theme,
        ))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .px(12.0)
                .py(8.0)
                .mb(12.0)
                .radius(4.0)
                .fill(theme.plate_bg)
                .child(spec_chip(
                    format!("127.0.0.1:{}", cfg.rpc_port),
                    if app.snapshot.rpc_running {
                        theme.completed
                    } else {
                        theme.fg_faint
                    },
                    if app.snapshot.rpc_running {
                        theme.completed_soft
                    } else {
                        theme.control_bg
                    },
                ))
                .child(
                    text(format!("Token: {masked_token}"))
                        .font(TextStyle::new(11.5, 500.0).lh(15.0))
                        .color(theme.fg_muted)
                        .truncate()
                        .grow(1.0),
                )
                .child(plate_btn(
                    "settings-copy-token",
                    "Copy token",
                    Some(&icons::COPY),
                    24.0,
                    false,
                    theme,
                    move |s: &mut VeyanceApp, tx: &mut Tx| {
                        tx.copy(token_copy.clone());
                        s.show_toast("Copied RPC Bearer token", false, Some(tx));
                    },
                ))
                .child(plate_btn(
                    "settings-copy-curl",
                    "Copy cURL",
                    None,
                    24.0,
                    false,
                    theme,
                    move |s: &mut VeyanceApp, tx: &mut Tx| {
                        tx.copy(curl_example.clone());
                        s.show_toast("Copied cURL API example", false, Some(tx));
                    },
                )),
        )
        .child(setting_row(
            "Clipboard links",
            Some("Offer to download copied HTTP or HTTPS file links"),
            machined_switch(
                "settings-clipboard-mon",
                "Detect clipboard links",
                cfg.clipboard_monitor,
                theme,
                |s: &mut VeyanceApp, _| {
                    let mut next = s.snapshot.config.clone();
                    next.clipboard_monitor = !next.clipboard_monitor;
                    s.update_config(next);
                },
            ),
            theme,
        ))
}

pub(super) fn behavior_section(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    let cfg = &app.snapshot.config;
    let motion_desc = match app.motion_mode {
        MotionMode::System if theme.system_reduced_motion => "Following system preference (active)",
        MotionMode::System => "Follows system animation preference",
        MotionMode::Reduced => "Disables scaling, transitions, and scroll glide",
        MotionMode::Full => "Keeps transitions and press feedback enabled",
    };

    col()
        .w_full()
        .child(setting_row(
            "Open on startup",
            Some("Launch Veyance automatically when you sign in"),
            machined_switch(
                "settings-launch-at-login",
                "Open on startup",
                cfg.launch_at_login,
                theme,
                |s: &mut VeyanceApp, tx: &mut Tx| {
                    let next = !s.snapshot.config.launch_at_login;
                    s.set_launch_at_login(next, Some(tx));
                },
            ),
            theme,
        ))
        .child(setting_row(
            "Auto-resume on startup",
            None,
            machined_switch(
                "settings-auto-resume",
                "Auto-resume on startup",
                cfg.auto_resume_on_start,
                theme,
                |s: &mut VeyanceApp, _| {
                    let mut next = s.snapshot.config.clone();
                    next.auto_resume_on_start = !next.auto_resume_on_start;
                    s.update_config(next);
                },
            ),
            theme,
        ))
        .child(setting_row(
            "Close to system tray",
            Some("Keep transfers running in the tray when closed"),
            machined_switch(
                "settings-close-tray",
                "Close to system tray",
                cfg.close_to_tray,
                theme,
                |s: &mut VeyanceApp, _| {
                    let mut next = s.snapshot.config.clone();
                    next.close_to_tray = !next.close_to_tray;
                    s.update_config(next);
                },
            ),
            theme,
        ))
        .child(setting_row(
            "Appearance",
            None,
            machined_segment(
                "settings-theme-mode",
                &[
                    ("System", Some(&icons::MONITOR)),
                    ("Dark", Some(&icons::MOON)),
                    ("Light", Some(&icons::SUN)),
                ],
                Some(app.theme_mode.index()),
                theme,
                |s: &mut VeyanceApp, idx, tx| {
                    s.set_theme_mode(ThemeMode::from_index(idx), tx);
                },
            ),
            theme,
        ))
        .child(setting_row(
            "Reduce motion",
            Some(motion_desc),
            machined_segment(
                "settings-motion-mode",
                &[("System", None), ("On", None), ("Off", None)],
                Some(app.motion_mode.index()),
                theme,
                |s: &mut VeyanceApp, idx, _| {
                    s.set_motion_mode(MotionMode::from_index(idx));
                },
            ),
            theme,
        ))
}

pub(super) fn updates_section(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    let cfg = &app.snapshot.config;
    let releases_url = format!("https://github.com/{GITHUB_REPO}/releases");

    let (status_text, status_color) = match &app.snapshot.update_state {
        UpdateState::Idle => (String::from(""), theme.fg_faint),
        UpdateState::Checking => (String::from("Checking..."), theme.fg_muted),
        UpdateState::UpToDate { .. } => (String::from("Up to date"), theme.completed),
        UpdateState::Available { version, .. } => (format!("v{version} available"), theme.accent),
        UpdateState::Downloading {
            downloaded_bytes,
            total_bytes,
            ..
        } => {
            let pct = if *total_bytes > 0 {
                Some(*downloaded_bytes as f32 / *total_bytes as f32)
            } else {
                None
            };
            (format!("Downloading {}", format_percent(pct)), theme.accent)
        }
        UpdateState::ReadyToInstall { version, .. } => {
            (format!("v{version} ready"), theme.completed)
        }
        UpdateState::Error { message } => (message.clone(), theme.failed),
    };

    let action_btn = match &app.snapshot.update_state {
        UpdateState::Available { .. } => plate_btn(
            "settings-update-download",
            "Download update",
            None,
            28.0,
            true,
            theme,
            |s: &mut VeyanceApp, _| s.download_update(),
        ),
        UpdateState::ReadyToInstall { .. } => primary_btn(
            "settings-update-install",
            "Install and restart",
            None,
            28.0,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.install_update(tx),
        ),
        _ => plate_btn(
            "settings-update-check",
            "Check for updates",
            Some(&icons::REFRESH),
            28.0,
            false,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.check_for_updates(Some(tx)),
        ),
    };

    let mut version_meta = row().center_y().gap(10.0).child(
        text(format!("v{APP_VERSION}"))
            .font(TextStyle::new(12.0, 500.0).lh(16.0))
            .font_features([(*b"tnum", 1)])
            .color(theme.fg_muted),
    );
    if !status_text.is_empty() {
        version_meta = version_meta.child(
            text(status_text)
                .font(TextStyle::new(12.0, 500.0).lh(16.0))
                .color(status_color)
                .truncate(),
        );
    }

    let version_row = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(16.0)
        .py(12.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], theme.border_subtle)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text("Version")
                        .font(TextStyle::new(13.0, 500.0).lh(18.0))
                        .color(theme.fg),
                )
                .child(version_meta),
        )
        .child(
            row()
                .center_y()
                .gap(8.0)
                .child(plate_btn(
                    "settings-github-releases",
                    "GitHub releases",
                    Some(&icons::EXTERNAL_OPEN),
                    28.0,
                    false,
                    theme,
                    move |_: &mut VeyanceApp, tx: &mut Tx| {
                        let _ = tx.open_url(&releases_url);
                    },
                ))
                .child(action_btn),
        );

    col().w_full().child(version_row).child(setting_row(
        "Check for updates automatically",
        None,
        machined_switch(
            "settings-auto-updates",
            "Check for updates automatically",
            cfg.auto_check_updates,
            theme,
            |s: &mut VeyanceApp, _| {
                let mut next = s.snapshot.config.clone();
                next.auto_check_updates = !next.auto_check_updates;
                s.update_config(next);
            },
        ),
        theme,
    ))
}

pub(super) fn runtime_section(app: &VeyanceApp, dir_str: String, theme: &VeyanceTheme) -> El {
    let mem = app.snapshot.memory;
    let rpc_endpoint = app
        .snapshot
        .rpc_address
        .clone()
        .unwrap_or_else(|| String::from("Disabled"));

    col()
        .w_full()
        .child(kv_row(
            "Working set",
            format_ram_mb(mem.working_set_bytes),
            theme,
        ))
        .child(kv_row(
            "Private memory",
            format_ram_mb(mem.private_bytes),
            theme,
        ))
        .child(kv_row(
            "Buffer per connection",
            String::from("128 KiB"),
            theme,
        ))
        .child(kv_row("Local RPC", rpc_endpoint, theme))
        .child(kv_row("Downloads", dir_str, theme))
}
