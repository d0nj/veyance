use rune::{PopupAnchor, PopupItem, PopupMenu, Tx};
use veyance_core::{DEFAULT_QUEUE_ID, DownloadId, DownloadStatus, NIGHT_QUEUE_ID};

use crate::state::{AddTab, VeyanceApp};

const MIB: u64 = 1024 * 1024;

pub fn open_download_context_menu(
    app: &mut VeyanceApp,
    id: DownloadId,
    anchor: impl Into<PopupAnchor>,
    tx: &mut Tx,
) {
    app.select_download(id);
    let Some(rec) = app.snapshot.downloads.iter().find(|d| d.id == id).cloned() else {
        return;
    };

    let mut menu = PopupMenu::new();

    match rec.status {
        DownloadStatus::Downloading | DownloadStatus::Probing | DownloadStatus::Queued => {
            menu = menu.item(PopupItem::new("pause", "Pause").shortcut_hint("Space"));
        }
        DownloadStatus::Paused => {
            menu = menu.item(PopupItem::new("resume", "Resume").shortcut_hint("Space"));
        }
        DownloadStatus::Failed => {
            menu = menu.item(PopupItem::new("retry", "Retry download"));
        }
        DownloadStatus::Completed => {
            menu = menu.item(PopupItem::new("open-file", "Open file"));
        }
        DownloadStatus::Verifying => {
            menu = menu.item(PopupItem::new("verifying", "Verifying checksum...").enabled(false));
        }
    }

    let folder_label = if rec.status == DownloadStatus::Completed {
        "Reveal in Explorer"
    } else {
        "Open download folder"
    };
    menu = menu
        .item(PopupItem::new("open-folder", folder_label))
        .item(PopupItem::new("inspect", "Inspect details").shortcut_hint("Ctrl+I"))
        .separator()
        .item(PopupItem::new("copy-url", "Copy URL"));

    if matches!(rec.status, DownloadStatus::Failed | DownloadStatus::Paused) {
        menu = menu.item(PopupItem::new("refresh-link", "Refresh expired link..."));
    }
    if rec.status == DownloadStatus::Completed {
        menu = menu.item(PopupItem::new("verify-checksum", "Verify checksum"));
    }

    let queue_sub = PopupMenu::new()
        .item(PopupItem::new("queue-main", "Main Queue").checked(rec.queue_id == DEFAULT_QUEUE_ID))
        .item(PopupItem::new("queue-night", "Night Queue").checked(rec.queue_id == NIGHT_QUEUE_ID));

    let cap_sub = PopupMenu::new()
        .item(PopupItem::new("cap-none", "Unlimited").checked(rec.speed_limit_bps.is_none()))
        .item(PopupItem::new("cap-5", "5 MB/s").checked(rec.speed_limit_bps == Some(5 * MIB)))
        .item(PopupItem::new("cap-25", "25 MB/s").checked(rec.speed_limit_bps == Some(25 * MIB)))
        .item(PopupItem::new("cap-50", "50 MB/s").checked(rec.speed_limit_bps == Some(50 * MIB)));

    let priority_sub = PopupMenu::new()
        .item(PopupItem::new("prio-up", "Move up"))
        .item(PopupItem::new("prio-down", "Move down"));

    menu = menu
        .separator()
        .submenu("Move to queue", queue_sub)
        .submenu("Speed limit", cap_sub)
        .submenu("Priority", priority_sub)
        .separator()
        .item(PopupItem::new("restart", "Restart from 0%"))
        .item(PopupItem::new("remove", "Remove from list").shortcut_hint("Del"))
        .item(PopupItem::new("delete-disk", "Delete file from disk...").destructive(true));

    let url = rec.url.clone();
    let final_path = rec.final_path.clone();
    let save_dir = rec.save_dir.clone();
    let is_done = rec.status == DownloadStatus::Completed;

    tx.popup_menu(menu, anchor, move |s: &mut VeyanceApp, picked, tx| {
        let Some(action) = picked else {
            return;
        };
        match action {
            "pause" | "resume" => s.pause_or_resume(id),
            "retry" => s.retry_download(id),
            "open-file" => {
                let _ = tx.open_path(&final_path);
            }
            "open-folder" => {
                if is_done {
                    let _ = tx.reveal_path(&final_path);
                } else {
                    let _ = tx.open_path(&save_dir);
                }
            }
            "inspect" => {
                s.select_download(id);
                s.inspector_open = true;
            }
            "copy-url" => {
                tx.copy(url.clone());
                s.show_toast("Copied download URL", false, Some(tx));
            }
            "refresh-link" => {
                s.select_download(id);
                s.inspector_open = true;
                tx.focus("insp-refresh-url-input", false);
            }
            "verify-checksum" => {
                s.select_download(id);
                s.verify_selected_checksum(Some(tx));
            }
            "queue-main" => {
                s.select_download(id);
                s.move_selected_to_queue(DEFAULT_QUEUE_ID, Some(tx));
            }
            "queue-night" => {
                s.select_download(id);
                s.move_selected_to_queue(NIGHT_QUEUE_ID, Some(tx));
            }
            "cap-none" => {
                s.select_download(id);
                s.set_selected_speed_limit(None, Some(tx));
            }
            "cap-5" => {
                s.select_download(id);
                s.set_selected_speed_limit(Some(5 * MIB), Some(tx));
            }
            "cap-25" => {
                s.select_download(id);
                s.set_selected_speed_limit(Some(25 * MIB), Some(tx));
            }
            "cap-50" => {
                s.select_download(id);
                s.set_selected_speed_limit(Some(50 * MIB), Some(tx));
            }
            "prio-up" => {
                s.select_download(id);
                s.move_selected_priority(1);
            }
            "prio-down" => {
                s.select_download(id);
                s.move_selected_priority(-1);
            }
            "restart" => s.restart_download(id, Some(tx)),
            "remove" => s.remove_download(id, false, Some(tx)),
            "delete-disk" => {
                s.select_download(id);
                s.confirm_delete = Some((id, true));
            }
            _ => {}
        }
    });
}

pub fn open_workspace_context_menu(app: &VeyanceApp, anchor: impl Into<PopupAnchor>, tx: &mut Tx) {
    let counts = app.counts();
    let has_active = app.snapshot.active_count > 0;
    let has_paused = app
        .snapshot
        .downloads
        .iter()
        .any(|d| d.status == DownloadStatus::Paused);
    let has_failed = counts.failed > 0;
    let has_completed = counts.completed > 0;

    let menu = PopupMenu::new()
        .item(PopupItem::new("add-url", "Add URL...").shortcut_hint("Ctrl+N"))
        .item(PopupItem::new("add-batch", "Batch / multi-line URLs..."))
        .item(PopupItem::new("import-txt", "Import URLs from .txt..."))
        .separator()
        .item(PopupItem::new("pause-all", "Pause all").enabled(has_active))
        .item(PopupItem::new("resume-all", "Resume all").enabled(has_paused))
        .item(PopupItem::new("retry-failed", "Retry failed").enabled(has_failed))
        .separator()
        .item(PopupItem::new("clear-completed", "Clear completed").enabled(has_completed));

    tx.popup_menu(menu, anchor, |s: &mut VeyanceApp, picked, tx| {
        let Some(action) = picked else {
            return;
        };
        match action {
            "add-url" => s.open_add_url(AddTab::Single, Some(tx)),
            "add-batch" => s.open_add_url(AddTab::Batch, Some(tx)),
            "import-txt" => s.open_import_url_file_dialog(tx),
            "pause-all" => s.pause_all(Some(tx)),
            "resume-all" => s.resume_all(Some(tx)),
            "retry-failed" => s.retry_all_failed(Some(tx)),
            "clear-completed" => s.clear_completed(Some(tx)),
            _ => {}
        }
    });
}
