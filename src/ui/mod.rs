pub mod add_bar;
pub mod capture_dialog;
pub mod context_menu;
pub mod controls;
pub mod inspector;
pub mod list;
pub mod settings;
pub mod sidebar;
pub mod status_bar;
pub mod toolbar;

use std::rc::Rc;

use rune::{Anim, Cx, El, Spring, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::root;
use veyance_core::UpdateState;

use crate::format::format_bytes;
use crate::icons;
use crate::state::{NavView, VeyanceApp};
use crate::theme::{SidebarMetrics, VeyanceTheme};
use crate::ui::controls::{ghost_icon_btn, plate_btn, primary_btn};

pub fn view(app: &VeyanceApp, cx: &mut Cx<VeyanceApp>) -> El {
    let dark = app.theme_mode.is_dark(cx.system_dark());
    let system_reduced_motion = cx.system_reduced_motion();
    let reduced_motion = app.motion_mode.is_reduced(system_reduced_motion);
    cx.reduced_motion(reduced_motion);
    let theme = Rc::new(VeyanceTheme::build(
        dark,
        reduced_motion,
        system_reduced_motion,
    ));
    cx.caption_color(theme.titlebar_fg);

    let insets = cx.chrome_insets();
    let window_w = cx.window_width();
    let sidebar_w = SidebarMetrics::DEFAULT.width(app.sidebar_collapsed);
    let show_inspector = app.inspector_open && app.nav != NavView::Settings && window_w >= 940.0;
    let toolbar_avail_w = (window_w - sidebar_w - insets.trailing).max(200.0);
    let main_pane_w = (window_w - sidebar_w - if show_inspector { 316.0 } else { 0.0 }).max(240.0);

    let mut main_body = col()
        .key("main-body")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .fill(theme.deck_bg);

    if let Some(err) = &app.startup_error {
        main_body = main_body.child(
            row()
                .key("startup-error-banner")
                .w_full()
                .px(16.0)
                .py(8.0)
                .gap(8.0)
                .center_y()
                .fill(theme.failed_soft)
                .border_sides([0.0, 0.0, 1.0, 0.0], theme.failed.alpha(0.35))
                .child(icon(&icons::FAILED_ALERT, 14.0).color(theme.failed))
                .child(
                    text(format!("Engine unavailable: {err}"))
                        .font(TextStyle::new(12.0, 500.0).lh(16.0))
                        .color(theme.failed)
                        .truncate()
                        .grow(1.0),
                ),
        );
    }

    if let Some(clip_url) = &app.clipboard_detected_url {
        main_body = main_body.child(
            row()
                .key("clipboard-catch-banner")
                .w_full()
                .h(36.0)
                .px(16.0)
                .gap(10.0)
                .center_y()
                .fill(theme.accent_soft)
                .border_sides([0.0, 0.0, 1.0, 0.0], theme.accent_border)
                .child(icon(&icons::CLIPBOARD, 14.0).color(theme.accent))
                .child(
                    text(format!("Link copied: {clip_url}"))
                        .font(TextStyle::new(12.0, 500.0).lh(15.0))
                        .color(theme.fg)
                        .truncate_middle()
                        .grow(1.0),
                )
                .child(primary_btn(
                    "clipboard-catch-accept",
                    "Download",
                    None,
                    24.0,
                    &theme,
                    |s: &mut VeyanceApp, tx: &mut Tx| s.accept_clipboard_banner(tx),
                ))
                .child(plate_btn(
                    "clipboard-catch-dismiss",
                    "Dismiss",
                    None,
                    24.0,
                    false,
                    &theme,
                    |s: &mut VeyanceApp, _| s.clipboard_detected_url = None,
                )),
        );
    }

    match &app.snapshot.update_state {
        UpdateState::Available {
            version,
            size_bytes,
            release_url,
            ..
        } => {
            let notes_url = release_url.clone();
            main_body = main_body.child(
                row()
                    .key("update-available-banner")
                    .w_full()
                    .h(36.0)
                    .px(16.0)
                    .gap(10.0)
                    .center_y()
                    .fill(theme.plate_bg)
                    .border_sides([0.0, 0.0, 1.0, 0.0], theme.border_subtle)
                    .child(
                        text(format!("Veyance v{version} available"))
                            .font(TextStyle::new(12.0, 500.0).lh(15.0))
                            .color(theme.fg),
                    )
                    .child(
                        text(format_bytes(*size_bytes))
                            .font(TextStyle::new(11.5, 400.0).lh(15.0))
                            .font_features([(*b"tnum", 1)])
                            .color(theme.fg_muted),
                    )
                    .child(el().grow(1.0))
                    .child(plate_btn(
                        "update-banner-notes",
                        "Notes",
                        Some(&icons::EXTERNAL_OPEN),
                        24.0,
                        false,
                        &theme,
                        move |_: &mut VeyanceApp, tx: &mut Tx| {
                            let _ = tx.open_url(&notes_url);
                        },
                    ))
                    .child(plate_btn(
                        "update-banner-download",
                        "Download update",
                        None,
                        24.0,
                        true,
                        &theme,
                        |s: &mut VeyanceApp, _| s.download_update(),
                    ))
                    .child(ghost_icon_btn(
                        "update-banner-dismiss",
                        &icons::CLOSE,
                        "Dismiss",
                        false,
                        false,
                        &theme,
                        |s: &mut VeyanceApp, _| s.dismiss_update(),
                    )),
            );
        }
        UpdateState::Downloading {
            version,
            downloaded_bytes,
            total_bytes,
        } => {
            let frac = if *total_bytes > 0 {
                (*downloaded_bytes as f32 / *total_bytes as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut track = row().w(120.0).h(6.0).fill(theme.well_bg);
            if frac > 0.001 {
                track = track.child(el().grow(frac).h_full().fill(theme.accent));
            }
            if frac < 0.999 {
                track = track.child(el().grow(1.0 - frac).h_full());
            }
            main_body = main_body.child(
                row()
                    .key("update-downloading-banner")
                    .w_full()
                    .h(36.0)
                    .px(16.0)
                    .gap(12.0)
                    .center_y()
                    .fill(theme.plate_bg)
                    .border_sides([0.0, 0.0, 1.0, 0.0], theme.border_subtle)
                    .child(
                        text(format!("Downloading v{version}"))
                            .font(TextStyle::new(12.0, 500.0).lh(15.0))
                            .color(theme.fg),
                    )
                    .child(track)
                    .child(
                        text(format!(
                            "{} / {}",
                            format_bytes(*downloaded_bytes),
                            format_bytes(*total_bytes)
                        ))
                        .font(TextStyle::new(11.5, 500.0).lh(15.0))
                        .font_features([(*b"tnum", 1)])
                        .color(theme.fg_muted),
                    )
                    .child(el().grow(1.0)),
            );
        }
        UpdateState::ReadyToInstall { version, .. } => {
            main_body = main_body.child(
                row()
                    .key("update-ready-banner")
                    .w_full()
                    .h(36.0)
                    .px(16.0)
                    .gap(10.0)
                    .center_y()
                    .fill(theme.plate_bg)
                    .border_sides([0.0, 0.0, 1.0, 0.0], theme.border_subtle)
                    .child(
                        text(format!("Veyance v{version} verified and ready"))
                            .font(TextStyle::new(12.0, 500.0).lh(15.0))
                            .color(theme.fg),
                    )
                    .child(el().grow(1.0))
                    .child(primary_btn(
                        "update-banner-install",
                        "Install and restart",
                        None,
                        24.0,
                        &theme,
                        |s: &mut VeyanceApp, tx: &mut Tx| s.install_update(tx),
                    ))
                    .child(plate_btn(
                        "update-banner-later",
                        "Later",
                        None,
                        24.0,
                        false,
                        &theme,
                        |s: &mut VeyanceApp, _| s.dismiss_update(),
                    )),
            );
        }
        _ => {}
    }

    if app.nav == NavView::Settings {
        main_body = main_body.child(settings::settings_view(app, &theme));
    } else {
        if app.add_form.open {
            main_body = main_body.child(add_bar::add_bar(app, &theme, main_pane_w));
        }
        main_body = main_body.child(list::download_list(app, &theme));
    }

    let mut content_row = row()
        .key("content-split")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(main_body);

    if show_inspector {
        content_row = content_row.child(inspector::inspector(app, &theme));
    }

    let center = col()
        .key("center-pane")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .fill(theme.deck_bg)
        .child(toolbar::toolbar(
            app,
            &theme,
            insets.trailing,
            toolbar_avail_w,
        ))
        .child(content_row);

    let workspace = row()
        .key("workspace-split")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(sidebar::sidebar(app, &theme))
        .child(center);

    let mut body = col()
        .key("veyance-root")
        .w_full()
        .h_full()
        .fill(theme.deck_bg)
        .on_drop_files(|s: &mut VeyanceApp, paths, tx| s.handle_dropped_files(paths, tx))
        .child(workspace)
        .child(status_bar::status_bar(app, &theme));
    if reduced_motion {
        body = body
            .hover_motion_within(Anim::INSTANT, Anim::INSTANT)
            .motion(Spring::NONE);
    }

    let mut overlays = Vec::new();
    capture_dialog::build_capture_dialog(app, &theme, &mut overlays);
    if let Some(toast) = &app.toast {
        let fg = if toast.is_error {
            theme.failed
        } else {
            theme.well_fg
        };
        let border = if toast.is_error {
            theme.failed.alpha(0.55)
        } else {
            theme.accent_border
        };
        let glyph = if toast.is_error {
            &icons::FAILED_ALERT
        } else {
            &icons::ZAP
        };
        overlays.push(
            row()
                .key("veyance-toast")
                .pin(None, None, Some(16.0), Some(40.0))
                .px(12.0)
                .py(8.0)
                .gap(8.0)
                .center_y()
                .radius(4.0)
                .fill(theme.well_bg)
                .border(1.0, border)
                .motion(if reduced_motion {
                    Spring::NONE
                } else {
                    Spring::new(0.18, 0.0)
                })
                .child(icon(glyph, 14.0).color(if toast.is_error {
                    theme.failed
                } else {
                    theme.well_accent
                }))
                .child(
                    text(toast.message.clone())
                        .font(TextStyle::new(12.0, 500.0).lh(16.0))
                        .color(fg),
                ),
        );
    }

    root(body, overlays)
}
