use rune::{Color, Cursor, El, PointerPress, TextStyle, Tx, col, icon, row, text};
use veyance_core::{DownloadRecord, DownloadStatus, NIGHT_QUEUE_ID};

use crate::format::{format_bytes, format_eta, format_speed};
use crate::icons;
use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;
use crate::ui::context_menu::open_download_context_menu;
use crate::ui::controls::{
    danger_btn, ghost_icon_btn, plate_btn, segment_lane_tape, spec_chip, status_tag,
};
use crate::ui::list::ROW_HEIGHT;
use crate::ui::toolbar::category_icon;

pub(super) fn download_row(
    rec: &DownloadRecord,
    selected: bool,
    confirm_delete: Option<bool>,
    theme: &VeyanceTheme,
) -> El {
    let id = rec.id;
    let bg = if selected {
        theme.row_selected
    } else {
        Color::TRANSPARENT
    };

    let mut chips = row().center_y().gap(6.0);
    if !rec.mirrors.is_empty() {
        let m_count = rec.mirrors.len();
        chips = chips.child(spec_chip(
            if m_count == 1 {
                String::from("1 mirror")
            } else {
                format!("{m_count} mirrors")
            },
            theme.steel,
            theme.steel_soft,
        ));
    }
    if rec.queue_id == NIGHT_QUEUE_ID {
        chips = chips.child(spec_chip("Night Queue", theme.paused, theme.paused_soft));
    }
    if let Some(cap) = rec.speed_limit_bps {
        chips = chips.child(spec_chip(
            format!("Cap {}", format_speed(cap)),
            theme.paused,
            theme.paused_soft,
        ));
    }

    let mut quick_actions = row().center_y().gap(4.0);

    if let Some(disk_only) = confirm_delete {
        quick_actions = quick_actions.child(plate_btn(
            format!("dl-{id}-cancel-del"),
            "Cancel",
            None,
            24.0,
            false,
            theme,
            |s: &mut VeyanceApp, _| s.confirm_delete = None,
        ));
        if !disk_only {
            quick_actions = quick_actions.child(plate_btn(
                format!("dl-{id}-confirm-remove"),
                "Remove",
                None,
                24.0,
                false,
                theme,
                move |s: &mut VeyanceApp, tx: &mut Tx| s.remove_download(id, false, Some(tx)),
            ));
        }
        quick_actions = quick_actions.child(danger_btn(
            format!("dl-{id}-confirm-delete-file"),
            "Delete file",
            24.0,
            theme,
            move |s: &mut VeyanceApp, tx: &mut Tx| s.remove_download(id, true, Some(tx)),
        ));
    } else {
        match rec.status {
            DownloadStatus::Downloading | DownloadStatus::Probing | DownloadStatus::Queued => {
                quick_actions = quick_actions.child(ghost_icon_btn(
                    format!("dl-{id}-pause"),
                    &icons::PAUSE,
                    "Pause",
                    false,
                    false,
                    theme,
                    move |s: &mut VeyanceApp, _| s.pause_or_resume(id),
                ));
            }
            DownloadStatus::Paused => {
                quick_actions = quick_actions.child(ghost_icon_btn(
                    format!("dl-{id}-resume"),
                    &icons::PLAY,
                    "Resume",
                    false,
                    false,
                    theme,
                    move |s: &mut VeyanceApp, _| s.pause_or_resume(id),
                ));
            }
            DownloadStatus::Failed => {
                quick_actions = quick_actions.child(ghost_icon_btn(
                    format!("dl-{id}-retry"),
                    &icons::REFRESH,
                    "Retry",
                    false,
                    false,
                    theme,
                    move |s: &mut VeyanceApp, _| s.retry_download(id),
                ));
            }
            DownloadStatus::Completed => {
                let open_path = rec.final_path.clone();
                quick_actions = quick_actions.child(ghost_icon_btn(
                    format!("dl-{id}-open"),
                    &icons::EXTERNAL_OPEN,
                    "Open file",
                    false,
                    false,
                    theme,
                    move |_: &mut VeyanceApp, tx: &mut Tx| {
                        let _ = tx.open_path(&open_path);
                    },
                ));
            }
            DownloadStatus::Verifying => {}
        }

        let is_done = rec.status == DownloadStatus::Completed;
        let folder_path = if is_done {
            rec.final_path.clone()
        } else {
            rec.save_dir.clone()
        };
        quick_actions = quick_actions
            .child(ghost_icon_btn(
                format!("dl-{id}-folder"),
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
                format!("dl-{id}-trash"),
                &icons::TRASH,
                "Remove",
                false,
                false,
                theme,
                move |s: &mut VeyanceApp, _| {
                    s.confirm_delete = Some((id, false));
                },
            ));
    }

    let mut top_line = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(icon(category_icon(rec.category), 16.0).color(theme.fg_muted))
        .child(
            text(rec.filename.clone())
                .font(TextStyle::new(13.0, 500.0).lh(18.0))
                .color(theme.fg)
                .truncate_middle()
                .grow(1.0),
        )
        .child(chips);

    if !matches!(
        rec.status,
        DownloadStatus::Downloading | DownloadStatus::Probing
    ) {
        top_line = top_line.child(status_tag(rec.status, theme));
    }
    top_line = top_line.child(quick_actions);

    let size_part = match rec.total_bytes {
        Some(total) => format!(
            "{} / {}",
            format_bytes(rec.downloaded_bytes),
            format_bytes(total),
        ),
        None => format_bytes(rec.downloaded_bytes),
    };

    let left_telemetry = if rec.status == DownloadStatus::Failed {
        let err_msg = rec.error.as_deref().unwrap_or("Download failed");
        row().center_y().grow(1.0).min_w(0.0).child(
            text(err_msg.to_owned())
                .font(TextStyle::new(11.5, 500.0).lh(15.0))
                .color(theme.failed)
                .truncate()
                .grow(1.0),
        )
    } else {
        row()
            .center_y()
            .gap(12.0)
            .grow(1.0)
            .min_w(0.0)
            .child(
                text(size_part)
                    .font(TextStyle::new(11.5, 500.0).lh(15.0))
                    .font_features([(*b"tnum", 1)])
                    .color(theme.fg_muted),
            )
            .child(
                text(rec.host.clone())
                    .font(TextStyle::new(11.5, 400.0).lh(15.0))
                    .color(theme.fg_faint)
                    .truncate()
                    .grow(1.0),
            )
    };

    let right_telemetry = match rec.status {
        DownloadStatus::Downloading => row()
            .center_y()
            .gap(12.0)
            .child(
                text(format_speed(rec.speed_bps))
                    .font(TextStyle::new(11.5, 600.0).lh(15.0))
                    .font_features([(*b"tnum", 1)])
                    .color(theme.active),
            )
            .child(
                text(format!("{} conn", rec.active_connections))
                    .font(TextStyle::new(11.5, 500.0).lh(15.0))
                    .font_features([(*b"tnum", 1)])
                    .color(theme.fg_muted),
            )
            .child(
                text(format_eta(rec.eta_secs))
                    .font(TextStyle::new(11.5, 500.0).lh(15.0))
                    .font_features([(*b"tnum", 1)])
                    .color(theme.fg_faint),
            ),
        DownloadStatus::Completed => {
            if rec.checksum.verified == Some(true) {
                row()
                    .center_y()
                    .gap(4.0)
                    .child(icon(&icons::SHIELD_CHECK, 12.0).color(theme.completed))
                    .child(
                        text(format!("Verified {}", rec.checksum.algorithm))
                            .font(TextStyle::new(11.5, 500.0).lh(15.0))
                            .color(theme.completed),
                    )
            } else {
                row().child(
                    text(format!("Peak {}", format_speed(rec.peak_speed_bps)))
                        .font(TextStyle::new(11.5, 500.0).lh(15.0))
                        .font_features([(*b"tnum", 1)])
                        .color(theme.fg_faint),
                )
            }
        }
        DownloadStatus::Paused => {
            if rec.supports_range {
                row().child(
                    text("Resumable")
                        .font(TextStyle::new(11.5, 500.0).lh(15.0))
                        .color(theme.paused),
                )
            } else {
                row()
            }
        }
        DownloadStatus::Queued => row().child(
            text(if rec.queue_id == NIGHT_QUEUE_ID {
                "Night Queue"
            } else {
                "Waiting"
            })
            .font(TextStyle::new(11.5, 400.0).lh(15.0))
            .color(theme.fg_faint),
        ),
        DownloadStatus::Probing => row().child(
            text("Connecting...")
                .font(TextStyle::new(11.5, 500.0).lh(15.0))
                .color(theme.active),
        ),
        DownloadStatus::Verifying => row().child(
            text(format!("Computing {}...", rec.checksum.algorithm))
                .font(TextStyle::new(11.5, 500.0).lh(15.0))
                .color(theme.active),
        ),
        DownloadStatus::Failed => row().child(
            text("Refresh link in inspector")
                .font(TextStyle::new(11.5, 500.0).lh(15.0))
                .color(theme.failed),
        ),
    };

    let bottom_line = row()
        .w_full()
        .center_y()
        .gap(12.0)
        .child(left_telemetry)
        .child(right_telemetry);

    col()
        .key(format!("dl-{id}"))
        .w_full()
        .h(ROW_HEIGHT)
        .px(16.0)
        .py(12.0)
        .gap(8.0)
        .fill(bg)
        .hover_fill(if selected {
            theme.row_selected
        } else {
            theme.row_hover
        })
        .border_sides([0.0, 0.0, 1.0, 0.0], theme.border_subtle)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut VeyanceApp| {
            s.select_download(id);
        })
        .on_secondary_press(
            move |s: &mut VeyanceApp, press: PointerPress, tx: &mut Tx| {
                open_download_context_menu(s, id, press, tx);
            },
        )
        .child(top_line)
        .child(segment_lane_tape(rec, theme))
        .child(bottom_line)
}
