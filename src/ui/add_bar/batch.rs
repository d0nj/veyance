use rune::{El, Key, KeyEvent, TextStyle, Tx, icon, row, text};
use rune_kit::TextInput;
use veyance_core::{expand_url_pattern, filename_from_url, validate_download_url};

use crate::icons;
use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;
use crate::ui::add_bar::queue_toggle;
use crate::ui::controls::{primary_btn, spec_chip};

pub(super) fn batch_body(
    app: &VeyanceApp,
    theme: &VeyanceTheme,
    mut container: El,
    dir_box: El,
    browse_btn: El,
) -> El {
    let preview = expand_url_pattern(&app.add_form.batch_pattern.text);
    let batch_count = preview.as_ref().map(Vec::len).unwrap_or(0);

    let pattern_input = TextInput::new(&app.add_form.batch_pattern)
        .placeholder("https://cdn.example.com/pkg-[01-12].tar.zst")
        .width(None)
        .height(30.0)
        .on_edit(|s: &mut VeyanceApp| &mut s.add_form.batch_pattern)
        .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key == Key::Enter {
                s.submit_batch_pattern(Some(tx));
                return true;
            }
            false
        })
        .build(&theme.kit)
        .grow(1.0)
        .min_w(0.0)
        .key("add-batch-input");

    let queue_all_label = if batch_count > 0 {
        format!("Queue {batch_count}")
    } else {
        String::from("Queue")
    };

    let queue_all_btn = primary_btn(
        "add-batch-submit",
        queue_all_label,
        None,
        30.0,
        theme,
        |s: &mut VeyanceApp, tx: &mut Tx| s.submit_batch_pattern(Some(tx)),
    );

    container = container.child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(pattern_input)
            .child(queue_all_btn),
    );

    let preview_el = match preview {
        Ok(urls) if !urls.is_empty() => {
            let first_name = validate_download_url(&urls[0])
                .ok()
                .and_then(|u| filename_from_url(&u))
                .unwrap_or_else(|| urls[0].clone());
            let last_name = urls
                .last()
                .and_then(|s| validate_download_url(s).ok())
                .and_then(|u| filename_from_url(&u))
                .unwrap_or_default();
            let summary = if urls.len() == 1 {
                first_name
            } else {
                format!("{first_name} … {last_name}")
            };
            row()
                .center_y()
                .gap(8.0)
                .child(spec_chip(
                    if urls.len() == 1 {
                        String::from("1 link")
                    } else {
                        format!("{} links", urls.len())
                    },
                    theme.completed,
                    theme.completed_soft,
                ))
                .child(
                    text(summary)
                        .font(TextStyle::new(11.5, 500.0).lh(15.0))
                        .color(theme.fg_muted)
                        .truncate_middle()
                        .grow(1.0),
                )
        }
        Err(msg) if !app.add_form.batch_pattern.text.trim().is_empty() => row()
            .center_y()
            .gap(6.0)
            .child(icon(&icons::FAILED_ALERT, 13.0).color(theme.failed))
            .child(
                text(msg)
                    .font(TextStyle::new(11.5, 500.0).lh(15.0))
                    .color(theme.failed),
            ),
        _ => row().center_y().child(
            text("Supports numeric ranges [01-24], step [0-100:10], or space/newline URL lists.")
                .font(TextStyle::new(11.5, 400.0).lh(15.0))
                .color(theme.fg_faint),
        ),
    };

    let batch_row_2 = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(dir_box)
        .child(browse_btn)
        .child(queue_toggle(&app.add_form.queue_id, theme));

    container.child(preview_el).child(batch_row_2)
}
