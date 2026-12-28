use rune::{
    Color, Cursor, El, FileDialogOptions, Key, KeyEvent, Spring, TextStyle, Tx, col, el, icon, row,
    text,
};
use rune_kit::TextInput;
use rune_kit::headless::Dialog;
use veyance_core::{
    DEFAULT_QUEUE_ID, NIGHT_QUEUE_ID, classify_file, filename_from_url, validate_download_url,
};

use crate::format::format_bytes;
use crate::icons;
use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;
use crate::ui::controls::{ghost_icon_btn, machined_segment, plate_btn, primary_btn, spec_chip};
use crate::ui::toolbar::category_icon;

fn field_label(label: &'static str, theme: &VeyanceTheme) -> El {
    text(label)
        .font(TextStyle::new(11.5, 500.0).lh(15.0))
        .color(theme.fg_muted)
}

pub fn build_capture_dialog(app: &VeyanceApp, theme: &VeyanceTheme, overlays: &mut Vec<El>) {
    let Some(dialog) = &app.capture_dialog else {
        return;
    };

    let parsed_url = validate_download_url(dialog.url.text.trim()).ok();
    let host = parsed_url
        .as_ref()
        .and_then(|u| u.host_str())
        .unwrap_or("unknown host")
        .to_owned();
    let display_name = {
        let f = dialog.filename.text.trim();
        if !f.is_empty() {
            f.to_owned()
        } else {
            parsed_url
                .as_ref()
                .and_then(filename_from_url)
                .unwrap_or_else(|| String::from("download"))
        }
    };
    let cat_icon = category_icon(classify_file(&display_name));
    let has_cookies = dialog
        .headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("cookie"));
    let has_referer = dialog
        .referer
        .as_ref()
        .is_some_and(|r| !r.trim().is_empty());
    let total_pending = 1 + app.pending_captures.len();

    let mut header = row()
        .key("capture-header")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], theme.border_subtle)
        .child(icon(cat_icon, 16.0).color(theme.accent))
        .child(
            text("Confirm captured download")
                .font(TextStyle::new(14.0, 600.0).lh(18.0))
                .color(theme.fg),
        );
    if total_pending > 1 {
        header = header.child(spec_chip(
            format!("1 of {total_pending}"),
            theme.accent,
            theme.accent_soft,
        ));
    }
    header = header.child(el().grow(1.0)).child(ghost_icon_btn(
        "capture-close",
        &icons::CLOSE,
        "Discard (Escape)",
        false,
        false,
        theme,
        |s: &mut VeyanceApp, tx: &mut Tx| s.discard_capture_download(Some(tx)),
    ));

    let size_label = dialog
        .size_bytes
        .map(format_bytes)
        .unwrap_or_else(|| String::from("Size unknown"));

    let mut source_left = row()
        .grow(1.0)
        .min_w(0.0)
        .center_y()
        .gap(8.0)
        .child(
            text(host)
                .font(TextStyle::new(12.0, 500.0).lh(15.0))
                .color(theme.fg_muted)
                .truncate()
                .min_w(0.0),
        )
        .child(
            text(size_label)
                .font(TextStyle::new(12.0, 600.0).lh(15.0))
                .font_features([(*b"tnum", 1)])
                .color(theme.fg),
        );
    if let Some(mime) = &dialog.mime_type {
        source_left = source_left.child(
            text(mime.clone())
                .font(TextStyle::new(11.5, 400.0).lh(15.0))
                .color(theme.fg_faint)
                .truncate()
                .min_w(0.0),
        );
    }

    let mut source_strip = row()
        .key("capture-source-strip")
        .w_full()
        .center_y()
        .gap(8.0)
        .px(12.0)
        .py(8.0)
        .radius(4.0)
        .fill(theme.well_bg)
        .child(source_left);
    if has_cookies || has_referer {
        let mut chips = row().center_y().gap(6.0);
        if has_cookies {
            chips = chips.child(spec_chip("Cookies", theme.steel, theme.steel_soft));
        }
        if has_referer {
            chips = chips.child(spec_chip("Referer", theme.queued, theme.queued_soft));
        }
        source_strip = source_strip.child(chips);
    }

    let filename_input = TextInput::new(&dialog.filename)
        .placeholder("Filename")
        .width(None)
        .height(30.0)
        .on_edit_opt(|s: &mut VeyanceApp| s.capture_dialog.as_mut().map(|d| &mut d.filename))
        .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key == Key::Enter {
                s.confirm_capture_download(Some(tx));
                return true;
            }
            false
        })
        .build(&theme.kit)
        .w_full()
        .min_w(0.0)
        .key("capture-filename-input");

    let url_input = TextInput::new(&dialog.url)
        .placeholder("https://example.com/file.bin")
        .width(None)
        .height(30.0)
        .invalid(dialog.error.is_some())
        .on_edit_opt(|s: &mut VeyanceApp| s.capture_dialog.as_mut().map(|d| &mut d.url))
        .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key == Key::Enter {
                s.confirm_capture_download(Some(tx));
                return true;
            }
            false
        })
        .build(&theme.kit)
        .w_full()
        .min_w(0.0)
        .key("capture-url-input");

    let dir_str = dialog.save_dir.to_string_lossy().into_owned();
    let dir_box = row()
        .grow(1.0)
        .min_w(0.0)
        .h(28.0)
        .px(8.0)
        .radius(4.0)
        .center_y()
        .gap(6.0)
        .fill(theme.deck_bg)
        .border(1.0, theme.border_subtle)
        .child(icon(&icons::FOLDER, 14.0).color(theme.fg_muted))
        .child(
            text(dir_str)
                .font(TextStyle::new(12.0, 400.0).lh(15.0))
                .color(theme.fg_muted)
                .truncate_middle()
                .grow(1.0),
        );

    let browse_btn = plate_btn(
        "capture-browse",
        "Browse",
        None,
        28.0,
        false,
        theme,
        |s: &mut VeyanceApp, tx: &mut Tx| {
            let initial_dir = s
                .capture_dialog
                .as_ref()
                .map(|d| d.save_dir.clone())
                .unwrap_or_else(|| s.snapshot.config.default_dir.clone());
            let options = FileDialogOptions {
                title: String::from("Choose Download Folder"),
                directory: Some(initial_dir),
                ..FileDialogOptions::default()
            };
            tx.open_folder(options, |s: &mut VeyanceApp, res, _| {
                if let Ok(Some(path)) = res
                    && let Some(d) = s.capture_dialog.as_mut()
                {
                    d.save_dir = path;
                }
            });
        },
    );

    let queue_toggle = machined_segment(
        "capture-queue",
        &[
            ("Main Queue", Some(&icons::QUEUE_LAYERS)),
            ("Night Queue", Some(&icons::MOON)),
        ],
        Some(if dialog.queue_id == NIGHT_QUEUE_ID {
            1
        } else {
            0
        }),
        theme,
        |s: &mut VeyanceApp, idx, _| {
            if let Some(d) = s.capture_dialog.as_mut() {
                d.queue_id = if idx == 1 {
                    String::from(NIGHT_QUEUE_ID)
                } else {
                    String::from(DEFAULT_QUEUE_ID)
                };
            }
        },
    );

    let mut dec_btn = el()
        .key("capture-conn-dec")
        .size(24.0, 24.0)
        .radius(4.0)
        .center()
        .fill(theme.control_bg)
        .hover_fill(theme.control_hover)
        .border(1.0, theme.border_subtle)
        .cursor(Cursor::Pointer)
        .child(icon(&icons::MINUS, 11.0).color(theme.fg))
        .on_press(|s: &mut VeyanceApp| {
            if let Some(d) = s.capture_dialog.as_mut() {
                d.connections = d.connections.saturating_sub(1).max(1);
            }
        });
    let mut inc_btn = el()
        .key("capture-conn-inc")
        .size(24.0, 24.0)
        .radius(4.0)
        .center()
        .fill(theme.control_bg)
        .hover_fill(theme.control_hover)
        .border(1.0, theme.border_subtle)
        .cursor(Cursor::Pointer)
        .child(icon(&icons::PLUS, 11.0).color(theme.fg))
        .on_press(|s: &mut VeyanceApp| {
            if let Some(d) = s.capture_dialog.as_mut() {
                d.connections = (d.connections + 1).min(16);
            }
        });
    if !theme.reduced_motion {
        dec_btn = dec_btn.press_scale(0.96);
        inc_btn = inc_btn.press_scale(0.96);
    }

    let conn_stepper = row()
        .center_y()
        .gap(4.0)
        .child(
            text("Conn")
                .font(TextStyle::new(11.5, 500.0).lh(15.0))
                .color(theme.fg_muted),
        )
        .child(dec_btn)
        .child(
            el().w(22.0).h(24.0).center().child(
                text(dialog.connections.to_string())
                    .font(TextStyle::new(12.0, 600.0).lh(15.0))
                    .font_features([(*b"tnum", 1)])
                    .color(theme.fg),
            ),
        )
        .child(inc_btn);

    let speed_cap = TextInput::new(&dialog.speed_limit_mb)
        .placeholder("Cap MB/s")
        .width(Some(84.0))
        .height(28.0)
        .on_edit_opt(|s: &mut VeyanceApp| s.capture_dialog.as_mut().map(|d| &mut d.speed_limit_mb))
        .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key == Key::Enter {
                s.confirm_capture_download(Some(tx));
                return true;
            }
            false
        })
        .build(&theme.kit)
        .key("capture-speed-cap");

    let options_row = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(10.0)
        .child(queue_toggle)
        .child(conn_stepper)
        .child(speed_cap);

    let mut body = col()
        .key("capture-body")
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(12.0)
        .child(source_strip)
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("Filename", theme))
                .child(filename_input),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("URL", theme))
                .child(url_input),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("Save to", theme))
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(dir_box)
                        .child(browse_btn),
                ),
        )
        .child(options_row);

    if let Some(err) = &dialog.error {
        body = body.child(
            row()
                .key("capture-error")
                .w_full()
                .center_y()
                .gap(6.0)
                .child(icon(&icons::FAILED_ALERT, 14.0).color(theme.failed))
                .child(
                    text(err.clone())
                        .font(TextStyle::new(12.0, 500.0).lh(16.0))
                        .color(theme.failed)
                        .wrap()
                        .grow(1.0),
                ),
        );
    }

    let mut footer = row()
        .key("capture-footer")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(8.0)
        .center_y()
        .fill(theme.deck_bg)
        .border_sides([1.0, 0.0, 0.0, 0.0], theme.border_subtle)
        .child(plate_btn(
            "capture-open-browser",
            "Open in browser",
            Some(&icons::EXTERNAL_OPEN),
            30.0,
            false,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.open_capture_in_browser(tx),
        ));
    if total_pending > 1 {
        footer = footer.child(plate_btn(
            "capture-discard-all",
            "Discard all",
            None,
            30.0,
            false,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.discard_all_captures(Some(tx)),
        ));
    }
    footer = footer
        .child(el().grow(1.0))
        .child(plate_btn(
            "capture-discard",
            "Discard",
            None,
            30.0,
            false,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.discard_capture_download(Some(tx)),
        ))
        .child(primary_btn(
            "capture-confirm",
            "Download",
            Some(&icons::ACTIVE_ARROW),
            30.0,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.confirm_capture_download(Some(tx)),
        ));

    let panel = col()
        .w(540.0)
        .max_w(560.0)
        .radius(6.0)
        .fill(theme.plate_bg)
        .border(1.0, theme.border)
        .clip_rounded(6.0)
        .child(Dialog::focus_shield())
        .child(header)
        .child(body)
        .child(footer);

    Dialog::new("capture-confirm")
        .open(true)
        .modal(true)
        .click_outside(false)
        .label("Confirm captured download")
        .scrim(
            el().fill(Color::BLACK.alpha(0.56))
                .motion(if theme.reduced_motion {
                    Spring::NONE
                } else {
                    Spring::new(0.16, 0.0)
                }),
        )
        .layer_box(col().padding(24.0).center())
        .content(panel.motion(if theme.reduced_motion {
            Spring::NONE
        } else {
            Spring::new(0.18, 0.0)
        }))
        .on_close_tx(|s: &mut VeyanceApp, tx| s.discard_capture_download(Some(tx)))
        .build(overlays);
}
