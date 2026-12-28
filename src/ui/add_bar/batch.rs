use rune::{ClipboardContent, El, TextEdit, TextStyle, Tx, icon, row, text};
use rune_kit::TextArea;
use veyance_core::{expand_url_pattern, filename_from_url, validate_download_url};

use crate::icons;
use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;
use crate::ui::add_bar::queue_toggle;
use crate::ui::controls::{plate_btn, primary_btn, spec_chip};

pub(super) fn batch_body(
    app: &VeyanceApp,
    theme: &VeyanceTheme,
    mut container: El,
    dir_box: El,
    browse_btn: El,
) -> El {
    let preview = expand_url_pattern(&app.add_form.batch_pattern.text);
    let batch_count = preview.as_ref().map(Vec::len).unwrap_or(0);
    let has_text = !app.add_form.batch_pattern.text.trim().is_empty();

    let pattern_input = TextArea::new(&app.add_form.batch_pattern)
        .placeholder(
            "One URL per line, or wildcard e.g. https://cdn.example.com/pkg-[01-12].tar.zst",
        )
        .width(None)
        .rows(4)
        .max_height(132.0)
        .scroll_bar(true)
        .return_inserts_newline(true)
        .invalid(app.add_form.error.is_some())
        .on_edit(|s: &mut VeyanceApp| &mut s.add_form.batch_pattern)
        .on_input_paste(|s: &mut VeyanceApp, clip: &ClipboardContent, tx: &mut Tx| {
            s.handle_batch_input_paste(clip, tx)
        })
        .on_submit(|s: &mut VeyanceApp, tx: &mut Tx| s.submit_batch_pattern(Some(tx)))
        .build(&theme.kit)
        .key("add-batch-input");

    container = container.child(pattern_input);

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
                .grow(1.0)
                .min_w(0.0)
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
                        .grow(1.0)
                        .min_w(0.0),
                )
        }
        Err(msg) if has_text => row()
            .grow(1.0)
            .min_w(0.0)
            .center_y()
            .gap(6.0)
            .child(icon(&icons::FAILED_ALERT, 13.0).color(theme.failed))
            .child(
                text(msg)
                    .font(TextStyle::new(11.5, 500.0).lh(15.0))
                    .color(theme.failed)
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            ),
        _ => row().grow(1.0).min_w(0.0).center_y().child(
            text("One URL per line, [01-24] ranges, or import .txt. Ctrl+Enter to queue.")
                .font(TextStyle::new(11.5, 400.0).lh(15.0))
                .color(theme.fg_faint)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        ),
    };

    let queue_all_label = if batch_count > 0 {
        format!("Queue {batch_count}")
    } else {
        String::from("Queue")
    };

    let mut action_row = row().w_full().center_y().gap(8.0).child(preview_el);
    if has_text {
        action_row = action_row.child(plate_btn(
            "add-batch-clear",
            "Clear",
            None,
            28.0,
            false,
            theme,
            |s: &mut VeyanceApp, _| {
                s.add_form.batch_pattern = TextEdit::new("");
                s.add_form.error = None;
            },
        ));
    }
    action_row = action_row
        .child(plate_btn(
            "add-batch-paste",
            "Paste",
            Some(&icons::CLIPBOARD),
            28.0,
            false,
            theme,
            |_: &mut VeyanceApp, tx: &mut Tx| {
                tx.read_clipboard(|s: &mut VeyanceApp, content, tx| {
                    s.handle_paste_button(true, content, tx);
                });
            },
        ))
        .child(primary_btn(
            "add-batch-submit",
            queue_all_label,
            None,
            28.0,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.submit_batch_pattern(Some(tx)),
        ));

    let batch_row_2 = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(dir_box)
        .child(browse_btn)
        .child(queue_toggle(&app.add_form.queue_id, theme));

    container.child(action_row).child(batch_row_2)
}
