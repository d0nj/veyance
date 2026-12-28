use rune::{Key, KeyEvent, Tx};
use veyance_core::DownloadId;

use crate::state::{AddTab, NavView, TransferFilter, VeyanceApp};
use crate::ui::context_menu::open_download_context_menu;

impl VeyanceApp {
    pub fn handle_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.key == Key::Escape {
            if self.capture_dialog.is_some() {
                self.discard_capture_download(Some(tx));
                return true;
            }
            if self.confirm_delete.is_some() {
                self.confirm_delete = None;
                return true;
            }
            if self.add_form.open {
                self.close_add_url();
                return true;
            }
            if self.inspector_open {
                self.inspector_open = false;
                return true;
            }
            return false;
        }
        if self.capture_dialog.is_none() {
            if ev.is_command('n') {
                self.open_add_url(AddTab::Single, Some(tx));
                return true;
            }
            if ev.is_command('f') {
                if self.nav == NavView::Settings {
                    self.nav = NavView::Transfers(TransferFilter::All);
                }
                tx.focus("toolbar-search", false);
                return true;
            }
            if ev.is_command('i') {
                self.inspector_open = !self.inspector_open;
                return true;
            }
            if ev.is_command('b') {
                self.sidebar_collapsed = !self.sidebar_collapsed;
                return true;
            }
        }

        let editing = self.search.focused
            || self.add_form.url.focused
            || self.add_form.batch_pattern.focused
            || self.add_form.filename.focused
            || self.add_form.expected_checksum.focused
            || self.add_form.mirrors.focused
            || self.add_form.custom_header.focused
            || self.add_form.speed_limit_mb.focused
            || self.settings_form.user_agent.focused
            || self.settings_form.speed_limit_mb.focused
            || self.settings_form.proxy_url.focused
            || self.settings_form.proxy_user.focused
            || self.settings_form.proxy_pass.focused
            || self.inspector_sha_input.focused
            || self.inspector_mirror_input.focused
            || self.inspector_refresh_url_input.focused
            || self
                .capture_dialog
                .as_ref()
                .is_some_and(|d| d.url.focused || d.filename.focused || d.speed_limit_mb.focused);
        if editing || self.capture_dialog.is_some() || self.nav == NavView::Settings {
            return false;
        }

        match &ev.key {
            Key::Text(t) if t == " " => {
                if let Some(id) = self.selected_id {
                    self.pause_or_resume(id);
                    return true;
                }
            }
            Key::Up => {
                let ids: Vec<DownloadId> = self
                    .filtered_indices()
                    .into_iter()
                    .map(|i| self.snapshot.downloads[i].id)
                    .collect();
                if let Some(cur) = self.selected_id
                    && let Some(pos) = ids.iter().position(|&id| id == cur)
                    && pos > 0
                {
                    let next = ids[pos - 1];
                    self.select_download(next);
                    tx.scroll_into_view(format!("dl-{next}"));
                    return true;
                }
            }
            Key::Down => {
                let ids: Vec<DownloadId> = self
                    .filtered_indices()
                    .into_iter()
                    .map(|i| self.snapshot.downloads[i].id)
                    .collect();
                if let Some(cur) = self.selected_id
                    && let Some(pos) = ids.iter().position(|&id| id == cur)
                    && pos + 1 < ids.len()
                {
                    let next = ids[pos + 1];
                    self.select_download(next);
                    tx.scroll_into_view(format!("dl-{next}"));
                    return true;
                } else if let Some(&first) = ids.first() {
                    self.select_download(first);
                    tx.scroll_into_view(format!("dl-{first}"));
                    return true;
                }
            }
            Key::ContextMenu => {
                if let Some(id) = self.selected_id {
                    open_download_context_menu(self, id, format!("dl-{id}"), tx);
                    return true;
                }
            }
            Key::Delete => {
                if let Some(id) = self.selected_id {
                    self.confirm_delete = Some((id, false));
                    return true;
                }
            }
            _ => {}
        }
        false
    }
}
