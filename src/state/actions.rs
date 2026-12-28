use std::path::PathBuf;
use std::sync::Arc;

use rune::{TextEdit, Tx};
use veyance_core::{
    AddDownloadRequest, ChecksumState, DEFAULT_QUEUE_ID, DownloadId, DownloadQueue, DownloadRecord,
    DownloadStatus, EngineConfig, EngineEvent, NIGHT_QUEUE_ID, ProxyMode, SPEED_HISTORY_LEN,
    classify_file, expand_url_pattern, extract_urls_from_text, filename_from_url, part_path_for,
    validate_download_url,
};

use crate::state::{SettingsForm, VeyanceApp};
use crate::theme::ThemeMode;

impl VeyanceApp {
    fn parse_custom_header(raw: &str) -> (Option<String>, Vec<(String, String)>) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return (None, Vec::new());
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if !key.is_empty() && !val.is_empty() {
                if key.eq_ignore_ascii_case("referer") {
                    return (Some(val.to_owned()), Vec::new());
                }
                return (None, vec![(key.to_owned(), val.to_owned())]);
            }
        }
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            return (Some(trimmed.to_owned()), Vec::new());
        }
        (None, Vec::new())
    }

    fn parse_speed_mb_opt(raw: &str) -> Option<u64> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "0" {
            return None;
        }
        trimmed
            .parse::<f64>()
            .ok()
            .filter(|&v| v > 0.0 && v.is_finite())
            .map(|mb| (mb * 1024.0 * 1024.0).round() as u64)
    }

    pub fn submit_add_url(&mut self, tx: Option<&mut Tx>) {
        let raw_url = self.add_form.url.text.trim().to_owned();
        if raw_url.is_empty() {
            self.add_form.error = Some(String::from(
                "Enter an http:// or https:// download URL to start.",
            ));
            return;
        }
        let parsed = match validate_download_url(&raw_url) {
            Ok(u) => u,
            Err(err) => {
                self.add_form.error = Some(err);
                return;
            }
        };

        let filename_override = {
            let t = self.add_form.filename.text.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_owned())
            }
        };
        let expected_checksum = {
            let t = self.add_form.expected_checksum.text.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_owned())
            }
        };
        let mirrors: Vec<String> = self
            .add_form
            .mirrors
            .text
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(str::trim)
            .filter(|s| !s.is_empty() && validate_download_url(s).is_ok())
            .map(str::to_owned)
            .collect();
        let (referer, headers) = Self::parse_custom_header(&self.add_form.custom_header.text);
        let speed_limit_bps = Self::parse_speed_mb_opt(&self.add_form.speed_limit_mb.text);
        let save_dir = self.add_form.save_dir.clone();
        let queue_id = self.add_form.queue_id.clone();
        let connections = self.add_form.connections.clamp(1, 16);

        if let Some(engine) = &self.engine {
            let mut req = AddDownloadRequest::new(parsed.as_str().to_owned());
            req.save_dir = Some(save_dir);
            req.filename_override = filename_override;
            req.max_connections = Some(connections);
            req.expected_checksum = expected_checksum;
            req.queue_id = Some(queue_id);
            req.speed_limit_bps = speed_limit_bps;
            req.mirrors = mirrors;
            req.referer = referer;
            req.headers = headers;
            engine.add_download(req);
        } else {
            let id = self.next_preview_id;
            self.next_preview_id += 1;
            let filename = filename_override
                .or_else(|| filename_from_url(&parsed))
                .unwrap_or_else(|| String::from("download"));
            let host = parsed.host_str().unwrap_or("localhost").to_owned();
            let final_path = save_dir.join(&filename);
            let part_path = part_path_for(&final_path);
            let alg = ChecksumState::detect_algorithm(expected_checksum.as_deref()).to_owned();
            let rec = DownloadRecord {
                id,
                url: parsed.as_str().to_owned(),
                final_url: None,
                host,
                category: classify_file(&filename),
                filename,
                save_dir,
                part_path,
                final_path,
                status: DownloadStatus::Queued,
                total_bytes: None,
                downloaded_bytes: 0,
                speed_bps: 0,
                peak_speed_bps: 0,
                eta_secs: None,
                active_connections: 0,
                max_connections: connections,
                supports_range: true,
                etag: None,
                last_modified: None,
                content_type: None,
                segments: Vec::new(),
                speed_history_kib: [0; SPEED_HISTORY_LEN],
                speed_history_len: 0,
                error: None,
                checksum: ChecksumState {
                    algorithm: alg,
                    expected: expected_checksum,
                    computed: None,
                    verified: None,
                },
                created_at_ms: 0,
                completed_at_ms: None,
                queue_id,
                priority: 0,
                speed_limit_bps,
                mirrors,
                referer,
                headers,
            };
            let snap = Arc::make_mut(&mut self.snapshot);
            snap.downloads.insert(0, rec);
            self.selected_id = Some(id);
            self.sync_inspector_inputs();
        }

        self.add_form.url = TextEdit::new("");
        self.add_form.filename = TextEdit::new("");
        self.add_form.expected_checksum = TextEdit::new("");
        self.add_form.mirrors = TextEdit::new("");
        self.add_form.custom_header = TextEdit::new("");
        self.add_form.speed_limit_mb = TextEdit::new("");
        self.add_form.error = None;
        self.add_form.open = false;
        self.add_form.advanced = false;
        self.show_toast("Transfer queued", false, tx);
    }

    pub fn submit_batch_pattern(&mut self, tx: Option<&mut Tx>) {
        let raw = self.add_form.batch_pattern.text.clone();
        let urls = match expand_url_pattern(&raw) {
            Ok(u) if !u.is_empty() => u,
            Ok(_) => {
                self.add_form.error = Some(String::from("No valid HTTP/HTTPS URLs found."));
                return;
            }
            Err(err) => {
                self.add_form.error = Some(err);
                return;
            }
        };
        let count = urls.len();
        let save_dir = self.add_form.save_dir.clone();
        let queue_id = self.add_form.queue_id.clone();

        if let Some(engine) = &self.engine {
            engine.add_urls_bulk(urls, Some(save_dir), Some(queue_id));
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            for url_str in urls {
                if let Ok(parsed) = validate_download_url(&url_str) {
                    let id = self.next_preview_id;
                    self.next_preview_id += 1;
                    let filename =
                        filename_from_url(&parsed).unwrap_or_else(|| format!("batch-{id}"));
                    let final_path = save_dir.join(&filename);
                    snap.downloads.insert(
                        0,
                        DownloadRecord {
                            id,
                            url: url_str,
                            final_url: None,
                            host: parsed.host_str().unwrap_or("localhost").to_owned(),
                            category: classify_file(&filename),
                            filename,
                            save_dir: save_dir.clone(),
                            part_path: part_path_for(&final_path),
                            final_path,
                            status: DownloadStatus::Queued,
                            total_bytes: None,
                            downloaded_bytes: 0,
                            speed_bps: 0,
                            peak_speed_bps: 0,
                            eta_secs: None,
                            active_connections: 0,
                            max_connections: self.add_form.connections,
                            supports_range: true,
                            etag: None,
                            last_modified: None,
                            content_type: None,
                            segments: Vec::new(),
                            speed_history_kib: [0; SPEED_HISTORY_LEN],
                            speed_history_len: 0,
                            error: None,
                            checksum: ChecksumState::default(),
                            created_at_ms: 0,
                            completed_at_ms: None,
                            queue_id: queue_id.clone(),
                            priority: 0,
                            speed_limit_bps: None,
                            mirrors: Vec::new(),
                            referer: None,
                            headers: Vec::new(),
                        },
                    );
                }
            }
        }

        self.add_form.batch_pattern = TextEdit::new("");
        self.add_form.error = None;
        self.add_form.open = false;
        self.show_toast(
            format!(
                "Queued {count} {} from batch pattern",
                if count == 1 { "transfer" } else { "transfers" }
            ),
            false,
            tx,
        );
    }

    pub fn apply_engine_event(&mut self, ev: EngineEvent, tx: Option<&mut Tx>) {
        match ev {
            EngineEvent::Snapshot(snap) => {
                let prev_cfg = &self.snapshot.config;
                let config_changed = prev_cfg.user_agent != snap.config.user_agent
                    || prev_cfg.global_speed_limit_bps != snap.config.global_speed_limit_bps
                    || prev_cfg.proxy.url != snap.config.proxy.url
                    || prev_cfg.proxy.username != snap.config.proxy.username;
                let prev_sel = self.selected_id;
                self.snapshot = snap;
                if config_changed {
                    self.settings_form = SettingsForm::from_config(&self.snapshot.config);
                }
                if let Some(sel) = self.selected_id {
                    if !self.snapshot.downloads.iter().any(|r| r.id == sel) {
                        self.selected_id = self.snapshot.downloads.first().map(|r| r.id);
                    }
                } else {
                    self.selected_id = self.snapshot.downloads.first().map(|r| r.id);
                }
                if self.selected_id != prev_sel {
                    self.sync_inspector_inputs();
                }
            }
            EngineEvent::Notice(msg) => self.show_toast(msg, false, tx),
            EngineEvent::Error(err) => self.show_toast(err, true, tx),
        }
    }

    pub fn handle_dropped_files(&mut self, paths: &[PathBuf], tx: &mut Tx) {
        const MAX_DROP_BYTES: u64 = 512 * 1024;
        let mut urls = Vec::new();
        for path in paths {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            if !matches!(ext.as_deref(), Some("txt" | "url" | "list")) {
                continue;
            }
            let Ok(meta) = std::fs::metadata(path) else {
                continue;
            };
            if meta.len() > MAX_DROP_BYTES {
                continue;
            }
            if let Ok(contents) = std::fs::read_to_string(path) {
                urls.extend(extract_urls_from_text(&contents));
            }
        }
        if urls.is_empty() {
            self.show_toast(
                "Drop .txt or .url files containing http:// or https:// links",
                true,
                Some(tx),
            );
            return;
        }
        let count = urls.len();
        if let Some(engine) = &self.engine {
            engine.add_urls_bulk(
                urls,
                Some(self.snapshot.config.default_dir.clone()),
                Some(String::from(DEFAULT_QUEUE_ID)),
            );
        }
        self.show_toast(
            format!(
                "Added {count} {} from dropped file",
                if count == 1 { "link" } else { "links" }
            ),
            false,
            Some(tx),
        );
    }

    pub fn pause_or_resume(&mut self, id: DownloadId) {
        let Some(status) = self
            .snapshot
            .downloads
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.status)
        else {
            return;
        };
        if let Some(engine) = &self.engine {
            match status {
                DownloadStatus::Downloading | DownloadStatus::Probing | DownloadStatus::Queued => {
                    engine.pause(id)
                }
                DownloadStatus::Paused => engine.resume(id),
                DownloadStatus::Failed => engine.retry(id),
                _ => {}
            }
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            if let Some(rec) = snap.downloads.iter_mut().find(|r| r.id == id) {
                match rec.status {
                    DownloadStatus::Downloading
                    | DownloadStatus::Probing
                    | DownloadStatus::Queued => {
                        rec.status = DownloadStatus::Paused;
                        rec.speed_bps = 0;
                        rec.eta_secs = None;
                        rec.active_connections = 0;
                    }
                    DownloadStatus::Paused | DownloadStatus::Failed => {
                        rec.status = DownloadStatus::Downloading;
                        rec.error = None;
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn retry_download(&mut self, id: DownloadId) {
        if let Some(engine) = &self.engine {
            engine.retry(id);
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            if let Some(rec) = snap.downloads.iter_mut().find(|r| r.id == id) {
                rec.status = DownloadStatus::Downloading;
                rec.error = None;
            }
        }
    }

    pub fn retry_all_failed(&mut self, tx: Option<&mut Tx>) {
        if let Some(engine) = &self.engine {
            engine.retry_all_failed();
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            for rec in &mut snap.downloads {
                if rec.status == DownloadStatus::Failed {
                    rec.status = DownloadStatus::Queued;
                    rec.error = None;
                }
            }
        }
        self.show_toast("Retrying all failed transfers", false, tx);
    }

    pub fn restart_download(&mut self, id: DownloadId, tx: Option<&mut Tx>) {
        if let Some(engine) = &self.engine {
            engine.restart(id);
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            if let Some(rec) = snap.downloads.iter_mut().find(|r| r.id == id) {
                rec.downloaded_bytes = 0;
                rec.status = DownloadStatus::Queued;
                rec.error = None;
                rec.segments.clear();
            }
        }
        self.show_toast("Restarted transfer from 0%", false, tx);
    }

    pub fn remove_download(&mut self, id: DownloadId, delete_file: bool, tx: Option<&mut Tx>) {
        self.confirm_delete = None;
        if let Some(engine) = &self.engine {
            engine.remove(id, delete_file);
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            snap.downloads.retain(|r| r.id != id);
            if self.selected_id == Some(id) {
                self.selected_id = snap.downloads.first().map(|r| r.id);
                self.sync_inspector_inputs();
            }
        }
        self.show_toast(
            if delete_file {
                "Removed transfer and deleted file"
            } else {
                "Removed transfer from list"
            },
            false,
            tx,
        );
    }

    pub fn pause_all(&mut self, tx: Option<&mut Tx>) {
        if let Some(engine) = &self.engine {
            engine.pause_all();
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            for rec in &mut snap.downloads {
                if rec.is_active() || rec.status == DownloadStatus::Queued {
                    rec.status = DownloadStatus::Paused;
                    rec.speed_bps = 0;
                    rec.active_connections = 0;
                }
            }
        }
        self.show_toast("Paused all active transfers", false, tx);
    }

    pub fn resume_all(&mut self, tx: Option<&mut Tx>) {
        if let Some(engine) = &self.engine {
            engine.resume_all();
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            for rec in &mut snap.downloads {
                if rec.status == DownloadStatus::Paused {
                    rec.status = DownloadStatus::Downloading;
                }
            }
        }
        self.show_toast("Resumed paused transfers", false, tx);
    }

    pub fn clear_completed(&mut self, tx: Option<&mut Tx>) {
        if let Some(engine) = &self.engine {
            engine.clear_completed();
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            snap.downloads
                .retain(|r| r.status != DownloadStatus::Completed);
        }
        self.show_toast("Cleared completed downloads", false, tx);
    }

    pub fn verify_selected_checksum(&mut self, tx: Option<&mut Tx>) {
        let Some(id) = self.selected_id else {
            return;
        };
        let expected = {
            let trimmed = self.inspector_sha_input.text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        };
        if let Some(engine) = &self.engine {
            engine.verify_checksum(id, expected);
            self.show_toast("Verifying file checksum...", false, tx);
        } else {
            let alg = ChecksumState::detect_algorithm(expected.as_deref()).to_owned();
            let snap = Arc::make_mut(&mut self.snapshot);
            if let Some(rec) = snap.downloads.iter_mut().find(|r| r.id == id) {
                let computed = rec.checksum.computed.clone().unwrap_or_else(|| {
                    String::from("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
                });
                rec.checksum.algorithm = alg;
                rec.checksum.verified = Some(
                    expected
                        .as_deref()
                        .map(|e| e.eq_ignore_ascii_case(&computed))
                        .unwrap_or(true),
                );
                rec.checksum.expected = expected;
                rec.checksum.computed = Some(computed);
            }
            self.show_toast("Checksum verified", false, tx);
        }
    }

    pub fn add_mirror_for_selected(&mut self, tx: Option<&mut Tx>) {
        let Some(id) = self.selected_id else {
            return;
        };
        let url = self.inspector_mirror_input.text.trim().to_owned();
        if let Err(err) = validate_download_url(&url) {
            self.show_toast(err, true, tx);
            return;
        }
        if let Some(engine) = &self.engine {
            engine.add_mirror(id, url);
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            if let Some(rec) = snap.downloads.iter_mut().find(|r| r.id == id)
                && !rec.mirrors.contains(&url)
            {
                rec.mirrors.push(url);
            }
        }
        self.inspector_mirror_input = TextEdit::new("");
        self.show_toast("Attached mirror source", false, tx);
    }

    pub fn remove_mirror_for_selected(&mut self, url: String, tx: Option<&mut Tx>) {
        let Some(id) = self.selected_id else {
            return;
        };
        if let Some(engine) = &self.engine {
            engine.remove_mirror(id, url);
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            if let Some(rec) = snap.downloads.iter_mut().find(|r| r.id == id) {
                rec.mirrors.retain(|m| m != &url);
            }
        }
        self.show_toast("Removed mirror", false, tx);
    }

    pub fn refresh_url_for_selected(&mut self, tx: Option<&mut Tx>) {
        let Some(id) = self.selected_id else {
            return;
        };
        let new_url = self.inspector_refresh_url_input.text.trim().to_owned();
        if let Err(err) = validate_download_url(&new_url) {
            self.show_toast(err, true, tx);
            return;
        }
        if let Some(engine) = &self.engine {
            engine.refresh_url(id, new_url, None);
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            if let Some(rec) = snap.downloads.iter_mut().find(|r| r.id == id) {
                rec.url = new_url;
                rec.status = DownloadStatus::Downloading;
                rec.error = None;
            }
        }
        self.inspector_refresh_url_input = TextEdit::new("");
        self.show_toast("Refreshed URL and resumed transfer", false, tx);
    }

    pub fn move_selected_to_queue(&mut self, queue_id: &str, tx: Option<&mut Tx>) {
        let Some(id) = self.selected_id else {
            return;
        };
        if let Some(engine) = &self.engine {
            engine.move_to_queue(id, queue_id.to_owned());
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            if let Some(rec) = snap.downloads.iter_mut().find(|r| r.id == id) {
                rec.queue_id = queue_id.to_owned();
            }
        }
        let label = if queue_id == NIGHT_QUEUE_ID {
            "Night Queue"
        } else {
            "Main Queue"
        };
        self.show_toast(format!("Moved to {label}"), false, tx);
    }

    pub fn move_selected_priority(&mut self, delta: i32) {
        let Some(id) = self.selected_id else {
            return;
        };
        if let Some(engine) = &self.engine {
            engine.move_priority(id, delta);
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            if let Some(rec) = snap.downloads.iter_mut().find(|r| r.id == id) {
                rec.priority = rec.priority.saturating_add(delta);
            }
        }
    }

    pub fn set_selected_speed_limit(&mut self, bps: Option<u64>, tx: Option<&mut Tx>) {
        let Some(id) = self.selected_id else {
            return;
        };
        if let Some(engine) = &self.engine {
            engine.set_download_speed_limit(id, bps);
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            if let Some(rec) = snap.downloads.iter_mut().find(|r| r.id == id) {
                rec.speed_limit_bps = bps;
            }
        }
        self.show_toast(
            match bps {
                Some(v) => format!("Transfer cap set to {}", crate::format::format_speed(v)),
                None => String::from("Transfer speed cap removed"),
            },
            false,
            tx,
        );
    }

    pub fn update_queue(&mut self, queue: DownloadQueue) {
        let sanitized = queue.sanitized();
        let snap = Arc::make_mut(&mut self.snapshot);
        if let Some(existing) = snap.queues.iter_mut().find(|q| q.id == sanitized.id) {
            *existing = sanitized.clone();
        }
        if let Some(engine) = &self.engine {
            engine.update_queue(sanitized);
        }
    }

    pub fn update_config(&mut self, cfg: EngineConfig) {
        let sanitized = cfg.sanitized();
        let snap = Arc::make_mut(&mut self.snapshot);
        snap.config = sanitized.clone();
        self.settings_form = SettingsForm::from_config(&sanitized);
        if let Some(engine) = &self.engine {
            engine.update_config(sanitized);
        }
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode, tx: &mut Tx) {
        self.theme_mode = mode;
        tx.set_color_scheme(mode.color_scheme());
        let mut cfg = self.snapshot.config.clone();
        cfg.theme_mode = String::from(mode.as_str());
        self.update_config(cfg);
    }

    pub fn set_speed_limit_bps(&mut self, bps: Option<u64>) {
        let snap = Arc::make_mut(&mut self.snapshot);
        snap.config.global_speed_limit_bps = bps;
        self.settings_form = SettingsForm::from_config(&snap.config);
        if let Some(engine) = &self.engine {
            engine.set_speed_limit(bps);
        }
    }

    pub fn cycle_speed_limit(&mut self) {
        const MIB: u64 = 1024 * 1024;
        let next = match self.snapshot.config.global_speed_limit_bps {
            None => Some(5 * MIB),
            Some(v) if v <= 5 * MIB => Some(25 * MIB),
            Some(v) if v <= 25 * MIB => Some(100 * MIB),
            Some(_) => None,
        };
        self.set_speed_limit_bps(next);
    }

    pub fn apply_speed_limit_input(&mut self, tx: Option<&mut Tx>) {
        let raw = self.settings_form.speed_limit_mb.text.trim();
        if raw.is_empty() || raw == "0" {
            self.set_speed_limit_bps(None);
            self.show_toast("Speed limit set to Unlimited", false, tx);
            return;
        }
        match raw.parse::<f64>() {
            Ok(mb) if mb > 0.0 && mb.is_finite() => {
                let bps = (mb * 1024.0 * 1024.0).round() as u64;
                self.set_speed_limit_bps(Some(bps));
                self.show_toast(format!("Speed cap set to {mb:.1} MB/s"), false, tx);
            }
            _ => {
                self.show_toast("Enter a positive number in MB/s or leave blank", true, tx);
            }
        }
    }

    pub fn apply_user_agent_input(&mut self, tx: Option<&mut Tx>) {
        let mut cfg = self.snapshot.config.clone();
        cfg.user_agent = self.settings_form.user_agent.text.trim().to_owned();
        self.update_config(cfg);
        self.show_toast("Updated HTTP User-Agent", false, tx);
    }

    pub fn apply_proxy_settings(&mut self, mode: ProxyMode, tx: Option<&mut Tx>) {
        let mut cfg = self.snapshot.config.clone();
        cfg.proxy.mode = mode;
        cfg.proxy.url = self.settings_form.proxy_url.text.trim().to_owned();
        let u = self.settings_form.proxy_user.text.trim();
        cfg.proxy.username = if u.is_empty() {
            None
        } else {
            Some(u.to_owned())
        };
        let p = self.settings_form.proxy_pass.text.trim();
        cfg.proxy.password = if p.is_empty() {
            None
        } else {
            Some(p.to_owned())
        };
        self.update_config(cfg);
        self.show_toast("Updated network proxy configuration", false, tx);
    }

    pub fn accept_clipboard_banner(&mut self, tx: &mut Tx) {
        if let Some(url) = self.clipboard_detected_url.take() {
            self.add_form.url = TextEdit::new(url);
            self.submit_add_url(Some(tx));
        }
    }

    pub fn check_clipboard_text(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed == self.last_clipboard_seen {
            return;
        }
        self.last_clipboard_seen = trimmed.to_owned();
        if !self.snapshot.config.clipboard_monitor {
            return;
        }
        if validate_download_url(trimmed).is_ok()
            && !self.snapshot.downloads.iter().any(|r| r.url == trimmed)
        {
            self.clipboard_detected_url = Some(trimmed.to_owned());
        }
    }

    pub fn check_for_updates(&mut self, tx: Option<&mut Tx>) {
        if let Some(engine) = &self.engine {
            engine.check_for_updates();
        } else {
            self.show_toast("Preview mode: update check disabled", false, tx);
        }
    }

    pub fn download_update(&mut self) {
        if let Some(engine) = &self.engine {
            engine.download_update();
        }
    }

    pub fn install_update(&mut self, tx: &mut Tx) {
        if let Some(engine) = &self.engine {
            match engine.install_update_and_shutdown() {
                Ok(()) => tx.quit(),
                Err(err) => self.show_toast(err, true, Some(tx)),
            }
        }
    }

    pub fn dismiss_update(&mut self) {
        if let Some(engine) = &self.engine {
            engine.dismiss_update();
        }
    }
}
