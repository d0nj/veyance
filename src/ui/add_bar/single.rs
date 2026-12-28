use rune::{Cursor, El, Key, KeyEvent, TextEdit, TextStyle, Tx, el, row, text};
use rune_kit::TextInput;

use crate::icons;
use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;
use crate::ui::add_bar::queue_toggle;
use crate::ui::controls::{plate_btn, primary_btn};

pub(super) fn single_body(
    app: &VeyanceApp,
    theme: &VeyanceTheme,
    mut container: El,
    dir_box: El,
    browse_btn: El,
    pane_w: f32,
) -> El {
    let url_input = TextInput::new(&app.add_form.url)
        .placeholder("https://example.com/archive.zip")
        .width(None)
        .height(30.0)
        .invalid(app.add_form.error.is_some())
        .on_edit(|s: &mut VeyanceApp| &mut s.add_form.url)
        .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key == Key::Enter {
                s.submit_add_url(Some(tx));
                return true;
            }
            false
        })
        .build(&theme.kit)
        .grow(1.0)
        .min_w(0.0)
        .key("add-url-input");

    let paste_btn = plate_btn(
        "add-url-paste",
        "Paste",
        Some(&icons::CLIPBOARD),
        30.0,
        false,
        theme,
        |_: &mut VeyanceApp, tx: &mut Tx| {
            tx.read_clipboard(|s: &mut VeyanceApp, content, _| {
                let pasted = content.text().trim();
                if !pasted.is_empty() {
                    s.add_form.url = TextEdit::new(pasted.to_owned());
                    s.add_form.error = None;
                }
            });
        },
    );

    let options_btn = plate_btn(
        "add-url-options",
        "Options",
        Some(if app.add_form.advanced {
            &icons::CHEVRON_DOWN
        } else {
            &icons::CHEVRON_RIGHT
        }),
        30.0,
        app.add_form.advanced,
        theme,
        |s: &mut VeyanceApp, _| {
            s.add_form.advanced = !s.add_form.advanced;
        },
    );

    let submit_btn = primary_btn(
        "add-url-submit",
        "Download",
        None,
        30.0,
        theme,
        |s: &mut VeyanceApp, tx: &mut Tx| s.submit_add_url(Some(tx)),
    );

    container = container.child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(url_input)
            .child(paste_btn)
            .child(options_btn)
            .child(submit_btn),
    );

    if app.add_form.advanced {
        let conn_stepper = row()
            .center_y()
            .gap(4.0)
            .child(
                text("Connections")
                    .font(TextStyle::new(11.5, 500.0).lh(15.0))
                    .color(theme.fg_muted),
            )
            .child(
                el().key("add-conn-dec")
                    .size(24.0, 24.0)
                    .radius(4.0)
                    .center()
                    .fill(theme.control_bg)
                    .hover_fill(theme.control_hover)
                    .border(1.0, theme.border_subtle)
                    .cursor(Cursor::Pointer)
                    .child(
                        text("-")
                            .font(TextStyle::new(13.0, 600.0).lh(15.0))
                            .color(theme.fg),
                    )
                    .on_press(|s: &mut VeyanceApp| {
                        s.add_form.connections = s.add_form.connections.saturating_sub(1).max(1);
                    }),
            )
            .child(
                text(app.add_form.connections.to_string())
                    .font(TextStyle::new(12.0, 600.0).lh(15.0))
                    .font_features([(*b"tnum", 1)])
                    .color(theme.fg)
                    .w(20.0)
                    .center(),
            )
            .child(
                el().key("add-conn-inc")
                    .size(24.0, 24.0)
                    .radius(4.0)
                    .center()
                    .fill(theme.control_bg)
                    .hover_fill(theme.control_hover)
                    .border(1.0, theme.border_subtle)
                    .cursor(Cursor::Pointer)
                    .child(
                        text("+")
                            .font(TextStyle::new(13.0, 600.0).lh(15.0))
                            .color(theme.fg),
                    )
                    .on_press(|s: &mut VeyanceApp| {
                        s.add_form.connections = (s.add_form.connections + 1).min(16);
                    }),
            );

        let cap_input = TextInput::new(&app.add_form.speed_limit_mb)
            .placeholder("Cap MB/s")
            .width(Some(88.0))
            .height(28.0)
            .on_edit(|s: &mut VeyanceApp| &mut s.add_form.speed_limit_mb)
            .build(&theme.kit)
            .key("add-url-cap");

        let opt_row_1 = row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(dir_box)
            .child(browse_btn)
            .child(queue_toggle(&app.add_form.queue_id, theme))
            .child(conn_stepper)
            .child(cap_input);

        let filename_input = TextInput::new(&app.add_form.filename)
            .placeholder("Filename override")
            .width(None)
            .height(28.0)
            .on_edit(|s: &mut VeyanceApp| &mut s.add_form.filename)
            .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
                if ev.key == Key::Enter {
                    s.submit_add_url(Some(tx));
                    return true;
                }
                false
            })
            .build(&theme.kit)
            .grow(1.0)
            .min_w(0.0)
            .key("add-url-filename");

        let sha_input = TextInput::new(&app.add_form.expected_checksum)
            .placeholder("Expected SHA-256 / SHA-512")
            .width(None)
            .height(28.0)
            .on_edit(|s: &mut VeyanceApp| &mut s.add_form.expected_checksum)
            .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
                if ev.key == Key::Enter {
                    s.submit_add_url(Some(tx));
                    return true;
                }
                false
            })
            .build(&theme.kit)
            .grow(1.0)
            .min_w(0.0)
            .key("add-url-sha");

        let mirrors_input = TextInput::new(&app.add_form.mirrors)
            .placeholder("Mirror URLs (comma-separated)")
            .width(None)
            .height(28.0)
            .on_edit(|s: &mut VeyanceApp| &mut s.add_form.mirrors)
            .build(&theme.kit)
            .grow(1.0)
            .min_w(0.0)
            .key("add-url-mirrors");

        let header_input = TextInput::new(&app.add_form.custom_header)
            .placeholder("Referer or Header: Value")
            .width(None)
            .height(28.0)
            .on_edit(|s: &mut VeyanceApp| &mut s.add_form.custom_header)
            .build(&theme.kit)
            .grow(1.0)
            .min_w(0.0)
            .key("add-url-header");

        container = container.child(opt_row_1);

        if pane_w < 780.0 {
            container = container
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(filename_input)
                        .child(sha_input),
                )
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(mirrors_input)
                        .child(header_input),
                );
        } else {
            container = container.child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(filename_input)
                    .child(sha_input)
                    .child(mirrors_input)
                    .child(header_input),
            );
        }
    }

    container
}
