use rune::{Cursor, El, Key, KeyEvent, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::TextInput;
use veyance_core::{
    DEFAULT_QUEUE_ID, DownloadId, DownloadRecord, NIGHT_QUEUE_ID, redact_header_value,
};

use crate::format::{format_bytes, format_percent};
use crate::icons;
use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;
use crate::ui::controls::{danger_btn, ghost_icon_btn, plate_btn, spec_chip};

fn detail_row(label: &'static str, value: String, theme: &VeyanceTheme) -> El {
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            text(label)
                .font(TextStyle::new(11.5, 500.0).lh(15.0))
                .color(theme.fg_faint)
                .w(72.0),
        )
        .child(
            text(value)
                .font(TextStyle::new(11.5, 400.0).lh(15.0))
                .font_features([(*b"tnum", 1)])
                .color(theme.fg_muted)
                .truncate_middle()
                .grow(1.0),
        )
}

pub(super) fn refresh_link_card(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    col()
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(4.0)
        .fill(theme.deck_bg)
        .child(
            text("Refresh expired link")
                .font(TextStyle::new(12.0, 600.0).lh(15.0))
                .color(theme.fg),
        )
        .child(
            text("Replace the URL and continue from existing partial data.")
                .font(TextStyle::new(11.5, 400.0).lh(15.0))
                .color(theme.fg_muted)
                .wrap(),
        )
        .child(
            TextInput::new(&app.inspector_refresh_url_input)
                .placeholder("https://example.com/fresh-link")
                .width(None)
                .height(28.0)
                .on_edit(|s: &mut VeyanceApp| &mut s.inspector_refresh_url_input)
                .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
                    if ev.key == Key::Enter {
                        s.refresh_url_for_selected(Some(tx));
                        return true;
                    }
                    false
                })
                .build(&theme.kit)
                .key("insp-refresh-url-input"),
        )
        .child(plate_btn(
            "insp-refresh-url-btn",
            "Refresh and resume",
            Some(&icons::REFRESH),
            26.0,
            false,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.refresh_url_for_selected(Some(tx)),
        ))
}

pub(super) fn shaping_section(rec: &DownloadRecord, theme: &VeyanceTheme) -> El {
    const MIB: u64 = 1024 * 1024;
    let cap_btn = |key: &'static str, label: &'static str, bps: Option<u64>| {
        let active = rec.speed_limit_bps == bps;
        row()
            .key(key)
            .grow(1.0)
            .h(24.0)
            .radius(4.0)
            .center()
            .fill(if active {
                theme.accent_soft
            } else {
                theme.control_bg
            })
            .hover_fill(if active {
                theme.accent_soft
            } else {
                theme.control_hover
            })
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut VeyanceApp, tx: &mut Tx| {
                s.set_selected_speed_limit(bps, Some(tx));
            })
            .child(
                text(label)
                    .font(TextStyle::new(11.0, 500.0).lh(14.0))
                    .font_features([(*b"tnum", 1)])
                    .color(if active { theme.accent } else { theme.fg_muted }),
            )
    };

    let is_night = rec.queue_id == NIGHT_QUEUE_ID;
    col()
        .w_full()
        .gap(8.0)
        .child(
            text("Queue")
                .font(TextStyle::new(12.0, 600.0).lh(16.0))
                .color(theme.fg),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(plate_btn(
                    "insp-queue-main",
                    "Main",
                    None,
                    26.0,
                    !is_night,
                    theme,
                    |s: &mut VeyanceApp, tx: &mut Tx| {
                        s.move_selected_to_queue(DEFAULT_QUEUE_ID, Some(tx));
                    },
                ))
                .child(plate_btn(
                    "insp-queue-night",
                    "Night",
                    None,
                    26.0,
                    is_night,
                    theme,
                    |s: &mut VeyanceApp, tx: &mut Tx| {
                        s.move_selected_to_queue(NIGHT_QUEUE_ID, Some(tx));
                    },
                ))
                .child(el().grow(1.0))
                .child(ghost_icon_btn(
                    "insp-prio-up",
                    &icons::ARROW_UP,
                    "Raise queue priority",
                    false,
                    false,
                    theme,
                    |s: &mut VeyanceApp, _| s.move_selected_priority(1),
                ))
                .child(ghost_icon_btn(
                    "insp-prio-down",
                    &icons::ARROW_DOWN,
                    "Lower queue priority",
                    false,
                    false,
                    theme,
                    |s: &mut VeyanceApp, _| s.move_selected_priority(-1),
                )),
        )
        .child(
            row()
                .w_full()
                .gap(4.0)
                .child(cap_btn("insp-cap-off", "No cap", None))
                .child(cap_btn("insp-cap-5", "5M", Some(5 * MIB)))
                .child(cap_btn("insp-cap-25", "25M", Some(25 * MIB)))
                .child(cap_btn("insp-cap-50", "50M", Some(50 * MIB))),
        )
}

pub(super) fn mirrors_section(app: &VeyanceApp, rec: &DownloadRecord, theme: &VeyanceTheme) -> El {
    let mut section = col().w_full().gap(6.0).child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(
                text("Mirrors & headers")
                    .font(TextStyle::new(12.0, 600.0).lh(16.0))
                    .color(theme.fg),
            )
            .child(
                text(format!("{} attached", rec.mirrors.len()))
                    .font(TextStyle::new(11.0, 500.0).lh(14.0))
                    .font_features([(*b"tnum", 1)])
                    .color(theme.fg_faint),
            ),
    );

    for (idx, m_url) in rec.mirrors.iter().enumerate() {
        let rm_url = m_url.clone();
        section = section.child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .px(8.0)
                .py(4.0)
                .radius(4.0)
                .fill(theme.deck_bg)
                .child(spec_chip(
                    format!("M{}", idx + 1),
                    theme.steel,
                    theme.steel_soft,
                ))
                .child(
                    text(m_url.clone())
                        .font(TextStyle::new(11.0, 400.0).lh(14.0))
                        .color(theme.fg_muted)
                        .truncate_middle()
                        .grow(1.0),
                )
                .child(
                    el().key(format!("insp-rm-mirror-{idx}"))
                        .size(20.0, 20.0)
                        .radius(3.0)
                        .center()
                        .hover_fill(theme.failed_soft)
                        .cursor(Cursor::Pointer)
                        .help("Remove mirror")
                        .on_press(move |s: &mut VeyanceApp, tx: &mut Tx| {
                            s.remove_mirror_for_selected(rm_url.clone(), Some(tx));
                        })
                        .child(icon(&icons::CLOSE, 12.0).color(theme.fg_muted)),
                ),
        );
    }

    section = section.child(
        row()
            .w_full()
            .center_y()
            .gap(6.0)
            .child(
                TextInput::new(&app.inspector_mirror_input)
                    .placeholder("Add mirror URL...")
                    .width(None)
                    .height(26.0)
                    .on_edit(|s: &mut VeyanceApp| &mut s.inspector_mirror_input)
                    .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
                        if ev.key == Key::Enter {
                            s.add_mirror_for_selected(Some(tx));
                            return true;
                        }
                        false
                    })
                    .build(&theme.kit)
                    .grow(1.0)
                    .min_w(0.0)
                    .key("insp-mirror-input"),
            )
            .child(plate_btn(
                "insp-mirror-add",
                "Add",
                None,
                26.0,
                false,
                theme,
                |s: &mut VeyanceApp, tx: &mut Tx| s.add_mirror_for_selected(Some(tx)),
            )),
    );

    for (h_name, h_val) in &rec.headers {
        section = section.child(
            text(format!("{h_name}: {}", redact_header_value(h_name, h_val)))
                .font(TextStyle::new(11.0, 400.0).lh(14.0))
                .color(theme.fg_faint)
                .truncate_middle(),
        );
    }

    section
}

pub(super) fn details_section(rec: &DownloadRecord, theme: &VeyanceTheme) -> El {
    let size_text = match rec.total_bytes {
        Some(total) => format!(
            "{} / {} ({})",
            format_bytes(rec.downloaded_bytes),
            format_bytes(total),
            format_percent(rec.progress()),
        ),
        None => format_bytes(rec.downloaded_bytes),
    };

    col()
        .w_full()
        .gap(6.0)
        .child(
            text("Details")
                .font(TextStyle::new(12.0, 600.0).lh(16.0))
                .color(theme.fg),
        )
        .child(detail_row("Host", rec.host.clone(), theme))
        .child(detail_row("URL", rec.url.clone(), theme))
        .child(detail_row(
            "Path",
            rec.final_path.to_string_lossy().into_owned(),
            theme,
        ))
        .child(detail_row("Size", size_text, theme))
        .child(detail_row(
            "Range",
            if rec.supports_range {
                String::from("Supported (HTTP 206)")
            } else {
                String::from("Single stream")
            },
            theme,
        ))
        .child(detail_row(
            "ETag",
            rec.etag.clone().unwrap_or_else(|| String::from("--")),
            theme,
        ))
}

pub(super) fn integrity_section(
    app: &VeyanceApp,
    rec: &DownloadRecord,
    theme: &VeyanceTheme,
) -> El {
    let mut section = col().w_full().gap(8.0).child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(
                text(format!("Checksum ({})", rec.checksum.algorithm))
                    .font(TextStyle::new(12.0, 600.0).lh(16.0))
                    .color(theme.fg),
            )
            .child(match rec.checksum.verified {
                Some(true) => row()
                    .center_y()
                    .gap(4.0)
                    .child(icon(&icons::SHIELD_CHECK, 12.0).color(theme.completed))
                    .child(
                        text("Verified")
                            .font(TextStyle::new(11.0, 500.0).lh(14.0))
                            .color(theme.completed),
                    ),
                Some(false) => text("Mismatch")
                    .font(TextStyle::new(11.0, 500.0).lh(14.0))
                    .color(theme.failed),
                None => text("Unchecked")
                    .font(TextStyle::new(11.0, 500.0).lh(14.0))
                    .color(theme.fg_faint),
            }),
    );

    if let Some(computed) = &rec.checksum.computed {
        let hash_copy = computed.clone();
        section = section.child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .px(8.0)
                .py(6.0)
                .radius(4.0)
                .fill(theme.deck_bg)
                .child(
                    text(computed.clone())
                        .font(TextStyle::new(11.0, 400.0).lh(14.0))
                        .color(theme.fg_muted)
                        .truncate_middle()
                        .grow(1.0),
                )
                .child(ghost_icon_btn(
                    "insp-copy-sha",
                    &icons::COPY,
                    "Copy computed hash",
                    false,
                    false,
                    theme,
                    move |s: &mut VeyanceApp, tx: &mut Tx| {
                        tx.copy(hash_copy.clone());
                        s.show_toast("Copied hash to clipboard", false, Some(tx));
                    },
                )),
        );
    }

    section
        .child(
            TextInput::new(&app.inspector_sha_input)
                .placeholder("Expected SHA-256 or SHA-512 hex...")
                .width(None)
                .height(28.0)
                .on_edit(|s: &mut VeyanceApp| &mut s.inspector_sha_input)
                .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
                    if ev.key == Key::Enter {
                        s.verify_selected_checksum(Some(tx));
                        return true;
                    }
                    false
                })
                .build(&theme.kit)
                .key("insp-sha-input"),
        )
        .child(plate_btn(
            "insp-verify-sha",
            "Verify checksum",
            Some(&icons::SHIELD_CHECK),
            26.0,
            false,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.verify_selected_checksum(Some(tx)),
        ))
}

pub(super) fn manage_section(app: &VeyanceApp, id: DownloadId, theme: &VeyanceTheme) -> El {
    let confirm_disk = app.confirm_delete == Some((id, true));
    col()
        .w_full()
        .gap(8.0)
        .child(
            text("Manage")
                .font(TextStyle::new(12.0, 600.0).lh(16.0))
                .color(theme.fg),
        )
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(plate_btn(
                    "insp-restart",
                    "Restart 0%",
                    Some(&icons::REFRESH),
                    26.0,
                    false,
                    theme,
                    move |s: &mut VeyanceApp, tx: &mut Tx| s.restart_download(id, Some(tx)),
                ))
                .child(plate_btn(
                    "insp-remove",
                    "Remove",
                    None,
                    26.0,
                    false,
                    theme,
                    move |s: &mut VeyanceApp, tx: &mut Tx| s.remove_download(id, false, Some(tx)),
                )),
        )
        .child(if confirm_disk {
            row()
                .w_full()
                .gap(6.0)
                .child(danger_btn(
                    "insp-delete-disk-confirm",
                    "Confirm delete file",
                    26.0,
                    theme,
                    move |s: &mut VeyanceApp, tx: &mut Tx| s.remove_download(id, true, Some(tx)),
                ))
                .child(plate_btn(
                    "insp-delete-disk-cancel",
                    "Cancel",
                    None,
                    26.0,
                    false,
                    theme,
                    |s: &mut VeyanceApp, _| s.confirm_delete = None,
                ))
        } else {
            plate_btn(
                "insp-delete-disk",
                "Delete file from disk",
                Some(&icons::TRASH),
                26.0,
                false,
                theme,
                move |s: &mut VeyanceApp, _| s.confirm_delete = Some((id, true)),
            )
        })
}
