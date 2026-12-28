mod details;
mod telemetry;

use rune::{Align, El, ScrollSpec, TextStyle, Tx, col, el, row, text};
use rune_kit::scroll_bar;
use veyance_core::DownloadStatus;

use crate::format::category_label;
use crate::icons;
use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;
use crate::ui::controls::{ghost_icon_btn, plate_btn, primary_btn, status_tag};

pub fn inspector(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    let Some(rec) = app.selected_record() else {
        return col()
            .key("inspector-empty")
            .w(316.0)
            .h_full()
            .fill(theme.plate_bg)
            .border_sides([0.0, 0.0, 0.0, 1.0], theme.border)
            .center()
            .padding(24.0)
            .child(
                text("Select a download to view segments, mirrors, and checksums.")
                    .font(TextStyle::new(12.5, 400.0).lh(18.0))
                    .color(theme.fg_faint)
                    .align(Align::Center)
                    .wrap(),
            );
    };

    let id = rec.id;

    let header = col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .items_start()
                .gap(8.0)
                .child(
                    text(rec.filename.clone())
                        .font(TextStyle::new(13.5, 600.0).lh(18.0))
                        .color(theme.fg)
                        .max_lines(2)
                        .elide_middle()
                        .grow(1.0),
                )
                .child(ghost_icon_btn(
                    "inspector-close",
                    &icons::CLOSE,
                    "Close inspector (Ctrl+I)",
                    false,
                    false,
                    theme,
                    |s: &mut VeyanceApp, _| s.inspector_open = false,
                )),
        )
        .child(
            row()
                .center_y()
                .gap(8.0)
                .child(status_tag(rec.status, theme))
                .child(
                    text(category_label(rec.category))
                        .font(TextStyle::new(11.5, 500.0).lh(15.0))
                        .color(theme.fg_faint),
                ),
        );

    let primary_action = match rec.status {
        DownloadStatus::Downloading | DownloadStatus::Probing | DownloadStatus::Queued => {
            plate_btn(
                "insp-pause",
                "Pause",
                Some(&icons::PAUSE),
                28.0,
                false,
                theme,
                move |s: &mut VeyanceApp, _| s.pause_or_resume(id),
            )
        }
        DownloadStatus::Paused => primary_btn(
            "insp-resume",
            "Resume",
            Some(&icons::PLAY),
            28.0,
            theme,
            move |s: &mut VeyanceApp, _| s.pause_or_resume(id),
        ),
        DownloadStatus::Failed => primary_btn(
            "insp-retry",
            "Retry",
            Some(&icons::REFRESH),
            28.0,
            theme,
            move |s: &mut VeyanceApp, _| s.retry_download(id),
        ),
        DownloadStatus::Completed => {
            let open_path = rec.final_path.clone();
            primary_btn(
                "insp-open",
                "Open file",
                Some(&icons::EXTERNAL_OPEN),
                28.0,
                theme,
                move |_: &mut VeyanceApp, tx: &mut Tx| {
                    let _ = tx.open_path(&open_path);
                },
            )
        }
        DownloadStatus::Verifying => plate_btn(
            "insp-verifying",
            "Verifying",
            None,
            28.0,
            true,
            theme,
            |_: &mut VeyanceApp, _| {},
        ),
    };

    let is_done = rec.status == DownloadStatus::Completed;
    let folder_path = if is_done {
        rec.final_path.clone()
    } else {
        rec.save_dir.clone()
    };
    let copy_url = rec.url.clone();

    let action_row = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(primary_action)
        .child(ghost_icon_btn(
            "insp-folder",
            &icons::FOLDER,
            if is_done {
                "Reveal in Explorer"
            } else {
                "Open download folder"
            },
            false,
            false,
            theme,
            move |_: &mut VeyanceApp, tx: &mut Tx| {
                if is_done {
                    let _ = tx.reveal_path(&folder_path);
                } else {
                    let _ = tx.open_path(&folder_path);
                }
            },
        ))
        .child(ghost_icon_btn(
            "insp-copy-url",
            &icons::COPY,
            "Copy source URL",
            false,
            false,
            theme,
            move |s: &mut VeyanceApp, tx: &mut Tx| {
                tx.copy(copy_url.clone());
                s.show_toast("Copied URL to clipboard", false, Some(tx));
            },
        ));

    let mut content = col()
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .child(header)
        .child(action_row);

    if matches!(rec.status, DownloadStatus::Failed | DownloadStatus::Paused) {
        content = content.child(details::refresh_link_card(app, theme));
    }

    if !rec.speed_samples().is_empty() || rec.is_active() {
        content = content.child(telemetry::throughput_well(rec, theme));
    }

    if !rec.segments.is_empty() {
        content = content
            .child(el().w_full().h(1.0).fill(theme.border_subtle))
            .child(telemetry::segments_section(rec, theme));
    }

    content = content
        .child(el().w_full().h(1.0).fill(theme.border_subtle))
        .child(details::shaping_section(rec, theme))
        .child(el().w_full().h(1.0).fill(theme.border_subtle))
        .child(details::mirrors_section(app, rec, theme))
        .child(el().w_full().h(1.0).fill(theme.border_subtle))
        .child(details::details_section(rec, theme))
        .child(el().w_full().h(1.0).fill(theme.border_subtle))
        .child(details::integrity_section(app, rec, theme))
        .child(el().w_full().h(1.0).fill(theme.border_subtle))
        .child(details::manage_section(app, id, theme));

    let viewport = col()
        .key("inspector-scroll")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(content);

    col()
        .key("inspector")
        .w(316.0)
        .h_full()
        .fill(theme.plate_bg)
        .border_sides([0.0, 0.0, 0.0, 1.0], theme.border)
        .child(
            scroll_bar(
                &theme.kit,
                "inspector-scroll",
                "inspector-scrollbar",
                viewport,
            )
            .w_full()
            .grow(1.0)
            .min_h(0.0),
        )
}
