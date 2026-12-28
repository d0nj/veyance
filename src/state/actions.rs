use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use rune::{ClipboardContent, FileDialogOptions, TextEdit, Tx};
use veyance_core::{
    AddDownloadRequest, CaptureConfirmation, ChecksumState, DEFAULT_QUEUE_ID, DownloadId,
    DownloadQueue, DownloadRecord, DownloadStatus, EngineConfig, EngineEvent, MAX_BULK_URLS,
    NIGHT_QUEUE_ID, ProxyMode, SPEED_HISTORY_LEN, classify_file, expand_url_pattern,
    extract_urls_from_text, filename_from_url, parse_curl_command, part_path_for,
    validate_download_url,
};

use crate::state::{AddTab, CaptureDialogState, NavView, SettingsForm, VeyanceApp};
use crate::theme::{MotionMode, ThemeMode};

const MAX_IMPORT_BYTES: u64 = 2 * 1024 * 1024;
const MAX_PENDING_CAPTURES: usize = 32;

impl VeyanceApp {
    fn parse_custom_header(raw: &str) -> (Option<String>, Vec<(String, String)>) {
        let mut referer = None;
        let mut headers = Vec::new();
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once(':') {
                let key = k.trim();
                let val = v.trim();
                if !key.is_empty() && !val.is_empty() {
                    if key.eq_ignore_ascii_case("referer") {
                        referer = Some(val.to_owned());
                    } else {
                        headers.push((key.to_owned(), val.to_owned()));
                    }
                    continue;
                }
            }
            if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                referer = Some(trimmed.to_owned());
            }
        }
        (referer, headers)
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

    fn normalize_newlines(s: &str) -> String {
        s.replace("\r\n", "\n").replace('\r', "\n")
    }

    fn is_multiline_or_batch_text(trimmed: &str) -> bool {
        if parse_curl_command(trimmed).is_some() {
            return false;
        }
        trimmed.contains('\n')
            || trimmed.contains('\r')
            || extract_urls_from_text(trimmed).len() > 1
            || expand_url_pattern(trimmed)
                .map(|v| v.len() > 1)
                .unwrap_or(false)
    }

    fn filter_url_list_files(files: &[PathBuf]) -> Vec<PathBuf> {
        files
            .iter()
            .filter(|path| {
                path.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .is_some_and(|e| matches!(e.as_str(), "txt" | "url" | "list"))
            })
            .cloned()
            .collect()
    }

    fn extract_urls_from_file_contents(contents: &str) -> Vec<String> {
        expand_url_pattern(contents).unwrap_or_else(|_| extract_urls_from_text(contents))
    }

    fn enqueue_urls_bulk(&mut self, urls: Vec<String>, save_dir: PathBuf, queue_id: String) {
        if urls.is_empty() {
            return;
        }
        if let Some(engine) = &self.engine {
            engine.add_urls_bulk(urls, Some(save_dir), Some(queue_id));
        } else {
            let snap = Arc::make_mut(&mut self.snapshot);
            let mut first_added = None;
            for url_str in urls {
                if let Ok(parsed) = validate_download_url(&url_str) {
                    let id = self.next_preview_id;
                    self.next_preview_id += 1;
                    if first_added.is_none() {
                        first_added = Some(id);
                    }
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
                            max_connections: self.add_form.connections.clamp(1, 16),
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
            if self.selected_id.is_none()
                && let Some(id) = first_added
            {
                self.selected_id = Some(id);
                self.sync_inspector_inputs();
            }
        }
    }

    pub fn open_import_url_file_dialog(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: String::from("Import URLs from text file"),
            directory: Some(self.add_form.save_dir.clone()),
            ..FileDialogOptions::default()
        }
        .filter("URL lists (*.txt, *.url, *.list)", &["txt", "url", "list"])
        .filter("All files", &["*"]);
        tx.open_file(options, |s: &mut VeyanceApp, result, tx| {
            if let Ok(Some(path)) = result {
                s.import_url_files_to_batch(&[path], tx);
            }
        });
    }

    pub fn import_url_files_to_batch(&mut self, paths: &[PathBuf], tx: &mut Tx) {
        let mut seen = HashSet::new();
        let mut urls = Vec::new();
        let mut loaded_files = Vec::new();
        let mut single_raw: Option<String> = None;
        let mut had_oversized = false;
        let mut had_read_error = false;

        for path in paths {
            let Ok(meta) = std::fs::metadata(path) else {
                had_read_error = true;
                continue;
            };
            if !meta.is_file() {
                had_read_error = true;
                continue;
            }
            if meta.len() > MAX_IMPORT_BYTES {
                had_oversized = true;
                continue;
            }
            let Ok(contents) = std::fs::read_to_string(path) else {
                had_read_error = true;
                continue;
            };
            let extracted = Self::extract_urls_from_file_contents(&contents);
            if extracted.is_empty() {
                continue;
            }
            let mut added_from_file = false;
            for url in extracted {
                if seen.insert(url.clone()) {
                    if urls.len() >= MAX_BULK_URLS {
                        break;
                    }
                    urls.push(url);
                    added_from_file = true;
                }
            }
            if added_from_file {
                loaded_files.push(path.clone());
                if loaded_files.len() == 1 {
                    single_raw = Some(contents);
                } else {
                    single_raw = None;
                }
            }
            if urls.len() >= MAX_BULK_URLS {
                break;
            }
        }

        if urls.is_empty() {
            let msg = if had_oversized && !had_read_error {
                "Selected file exceeds 2 MB import limit"
            } else if had_read_error && loaded_files.is_empty() && paths.len() == 1 {
                "Could not read selected file as UTF-8 text"
            } else {
                "No valid HTTP/HTTPS URLs found in selected file"
            };
            self.show_toast(msg, true, Some(tx));
            return;
        }

        let count = urls.len();
        let editor_text = if loaded_files.len() == 1
            && let Some(raw_contents) = single_raw
        {
            let stripped = raw_contents
                .strip_prefix('\u{feff}')
                .unwrap_or(&raw_contents);
            let raw_clean = Self::normalize_newlines(stripped).trim().to_owned();
            if raw_clean.lines().count() <= 200
                && expand_url_pattern(&raw_clean).is_ok_and(|expanded| expanded.len() == count)
            {
                raw_clean
            } else {
                urls.join("\n")
            }
        } else {
            urls.join("\n")
        };

        if !self.add_form.open || self.nav == NavView::Settings {
            self.open_add_url(AddTab::Batch, None);
        } else {
            self.add_form.tab = AddTab::Batch;
        }
        self.add_form.batch_pattern = TextEdit::new(editor_text);
        self.add_form.error = None;
        tx.focus("add-batch-input", false);

        let link_word = if count == 1 { "link" } else { "links" };
        let toast_msg = if loaded_files.len() == 1 {
            let name = loaded_files[0]
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            format!("Loaded {count} {link_word} from {name}")
        } else {
            format!(
                "Loaded {count} {link_word} from {} files",
                loaded_files.len()
            )
        };
        self.show_toast(toast_msg, false, Some(tx));
    }

    pub fn handle_single_input_paste(&mut self, content: &ClipboardContent, tx: &mut Tx) -> bool {
        let matching = Self::filter_url_list_files(content.files());
        if !matching.is_empty() {
            self.import_url_files_to_batch(&matching, tx);
            return true;
        }
        let trimmed = content.text().trim();
        if trimmed.is_empty() {
            return false;
        }
        if Self::is_multiline_or_batch_text(trimmed) {
            if !self.add_form.open || self.nav == NavView::Settings {
                self.open_add_url(AddTab::Batch, None);
            } else {
                self.add_form.tab = AddTab::Batch;
            }
            self.add_form.batch_pattern = TextEdit::new(Self::normalize_newlines(trimmed));
            self.add_form.error = None;
            tx.focus("add-batch-input", false);
            return true;
        }
        false
    }

    pub fn handle_batch_input_paste(&mut self, content: &ClipboardContent, tx: &mut Tx) -> bool {
        let matching = Self::filter_url_list_files(content.files());
        if !matching.is_empty() {
            self.import_url_files_to_batch(&matching, tx);
            return true;
        }
        false
    }

    pub fn handle_paste_button(
        &mut self,
        from_batch: bool,
        content: &ClipboardContent,
        tx: &mut Tx,
    ) {
        let matching = Self::filter_url_list_files(content.files());
        if !matching.is_empty() {
            self.import_url_files_to_batch(&matching, tx);
            return;
        }
        let trimmed = content.text().trim();
        if trimmed.is_empty() {
            self.show_toast("Clipboard is empty", true, Some(tx));
            return;
        }
        if from_batch {
            if parse_curl_command(trimmed).is_some() {
                if !self.add_form.open || self.nav == NavView::Settings {
                    self.open_add_url(AddTab::Single, None);
                } else {
                    self.add_form.tab = AddTab::Single;
                }
                self.add_form.url = TextEdit::new(trimmed.to_owned());
                self.add_form.error = None;
                tx.focus("add-url-input", false);
                return;
            }
            let normalized = Self::normalize_newlines(trimmed);
            if self.add_form.batch_pattern.text.trim().is_empty() {
                self.add_form.batch_pattern = TextEdit::new(normalized);
            } else {
                let mut merged = self.add_form.batch_pattern.text.trim_end().to_owned();
                merged.push('\n');
                merged.push_str(&normalized);
                self.add_form.batch_pattern = TextEdit::new(merged);
            }
            self.add_form.error = None;
            tx.focus("add-batch-input", false);
        } else if Self::is_multiline_or_batch_text(trimmed) {
            if !self.add_form.open || self.nav == NavView::Settings {
                self.open_add_url(AddTab::Batch, None);
            } else {
                self.add_form.tab = AddTab::Batch;
            }
            self.add_form.batch_pattern = TextEdit::new(Self::normalize_newlines(trimmed));
            self.add_form.error = None;
            tx.focus("add-batch-input", false);
        } else {
            self.add_form.url = TextEdit::new(trimmed.to_owned());
            self.add_form.error = None;
        }
    }

    pub fn submit_add_url(&mut self, tx: Option<&mut Tx>) {
        let raw_input = self.add_form.url.text.trim().to_owned();
        if raw_input.is_empty() {
            self.add_form.error = Some(String::from(
                "Enter an http:// or https:// URL (or paste a cURL command).",
            ));
            return;
        }
        let parsed_curl = parse_curl_command(&raw_input);
        if parsed_curl.is_none() {
            match expand_url_pattern(&raw_input) {
                Ok(urls) if urls.len() > 1 => {
                    let count = urls.len();
                    let save_dir = self.add_form.save_dir.clone();
                    let queue_id = self.add_form.queue_id.clone();
                    self.enqueue_urls_bulk(urls, save_dir, queue_id);
                    self.add_form.url = TextEdit::new("");
                    self.add_form.filename = TextEdit::new("");
                    self.add_form.expected_checksum = TextEdit::new("");
                    self.add_form.mirrors = TextEdit::new("");
                    self.add_form.custom_header = TextEdit::new("");
                    self.add_form.speed_limit_mb = TextEdit::new("");
                    self.add_form.error = None;
                    self.add_form.open = false;
                    self.add_form.advanced = false;
                    self.show_toast(format!("Queued {count} transfers"), false, tx);
                    return;
                }
                Err(err) if err.contains("URL limit") => {
                    self.add_form.error = Some(err);
                    return;
                }
                _ => {}
            }
        }
        let raw_url = parsed_curl
            .as_ref()
            .map(|c| c.url.as_str())
            .unwrap_or(&raw_input);
        let parsed = match validate_download_url(raw_url) {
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
        let (manual_referer, manual_headers) =
            Self::parse_custom_header(&self.add_form.custom_header.text);
        let (curl_referer, mut headers) = match parsed_curl {
            Some(c) => (c.referer, c.headers),
            None => (None, Vec::new()),
        };
        let referer = manual_referer.or(curl_referer);
        headers.extend(manual_headers);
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

        self.enqueue_urls_bulk(urls, save_dir, queue_id);

        self.add_form.batch_pattern = TextEdit::new("");
        self.add_form.error = None;
        self.add_form.open = false;
        self.show_toast(
            format!(
                "Queued {count} {}",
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
                let motion_changed = prev_cfg.motion_mode != snap.config.motion_mode;
                let prev_sel = self.selected_id;
                self.snapshot = snap;
                if config_changed {
                    self.settings_form = SettingsForm::from_config(&self.snapshot.config);
                }
                if motion_changed {
                    self.motion_mode = MotionMode::parse(&self.snapshot.config.motion_mode);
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
            EngineEvent::ConfirmCapture(capture) => self.enqueue_capture_confirmation(*capture, tx),
        }
    }

    pub fn enqueue_capture_confirmation(
        &mut self,
        capture: CaptureConfirmation,
        tx: Option<&mut Tx>,
    ) {
        if self.capture_dialog.is_none() {
            self.capture_dialog = Some(CaptureDialogState::from_capture(
                capture,
                self.snapshot.config.default_dir.clone(),
                self.snapshot.config.default_connections,
            ));
            if let Some(tx) = tx {
                tx.focus("capture-filename-input", false);
            }
        } else if self.pending_captures.len() < MAX_PENDING_CAPTURES {
            self.pending_captures.push_back(capture);
        }
    }

    fn advance_capture_queue(&mut self, tx: Option<&mut Tx>) {
        if let Some(next) = self.pending_captures.pop_front() {
            self.capture_dialog = Some(CaptureDialogState::from_capture(
                next,
                self.snapshot.config.default_dir.clone(),
                self.snapshot.config.default_connections,
            ));
            if let Some(tx) = tx {
                tx.focus("capture-filename-input", false);
            }
        } else {
            self.capture_dialog = None;
        }
    }

    pub fn confirm_capture_download(&mut self, tx: Option<&mut Tx>) {
        let parsed = {
            let Some(dialog) = self.capture_dialog.as_mut() else {
                return;
            };
            let raw_url = dialog.url.text.trim().to_owned();
            match validate_download_url(&raw_url) {
                Ok(u) => u,
                Err(err) => {
                    dialog.error = Some(err);
                    return;
                }
            }
        };
        let Some(dialog) = self.capture_dialog.take() else {
            return;
        };

        let filename_override = {
            let t = dialog.filename.text.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_owned())
            }
        };
        let speed_limit_bps = Self::parse_speed_mb_opt(&dialog.speed_limit_mb.text);
        let save_dir = dialog.save_dir;
        let queue_id = dialog.queue_id;
        let connections = dialog.connections.clamp(1, 16);
        let mirrors = dialog.mirrors;
        let referer = dialog.referer;
        let headers = dialog.headers;
        let expected_checksum = dialog.expected_checksum;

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
                total_bytes: dialog.size_bytes,
                downloaded_bytes: 0,
                speed_bps: 0,
                peak_speed_bps: 0,
                eta_secs: None,
                active_connections: 0,
                max_connections: connections,
                supports_range: true,
                etag: None,
                last_modified: None,
                content_type: dialog.mime_type,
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

        let mut tx = tx;
        self.advance_capture_queue(tx.as_deref_mut());
        self.show_toast("Transfer queued", false, tx);
    }

    pub fn discard_capture_download(&mut self, tx: Option<&mut Tx>) {
        let mut tx = tx;
        self.advance_capture_queue(tx.as_deref_mut());
        self.show_toast("Discarded captured download", false, tx);
    }

    pub fn discard_all_captures(&mut self, tx: Option<&mut Tx>) {
        self.capture_dialog = None;
        self.pending_captures.clear();
        self.show_toast("Discarded all captured downloads", false, tx);
    }

    pub fn open_capture_in_browser(&mut self, tx: &mut Tx) {
        if let Some(dialog) = &self.capture_dialog {
            let raw_url = dialog.url.text.trim();
            if let Ok(valid) = validate_download_url(raw_url) {
                let _ = tx.open_url(valid.as_str());
            }
        }
        self.advance_capture_queue(Some(tx));
    }

    pub fn handle_dropped_files(&mut self, paths: &[PathBuf], tx: &mut Tx) {
        let mut seen = HashSet::new();
        let mut urls = Vec::new();
        for path in Self::filter_url_list_files(paths) {
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if !meta.is_file() || meta.len() > MAX_IMPORT_BYTES {
                continue;
            }
            if let Ok(contents) = std::fs::read_to_string(&path) {
                for url in Self::extract_urls_from_file_contents(&contents) {
                    if seen.insert(url.clone()) {
                        urls.push(url);
                        if urls.len() >= MAX_BULK_URLS {
                            break;
                        }
                    }
                }
            }
            if urls.len() >= MAX_BULK_URLS {
                break;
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
        let default_dir = self.snapshot.config.default_dir.clone();
        self.enqueue_urls_bulk(urls, default_dir, String::from(DEFAULT_QUEUE_ID));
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

    pub fn set_launch_at_login(&mut self, enabled: bool, tx: Option<&mut Tx>) {
        #[cfg(windows)]
        if self.engine.is_some()
            && let Err(err) = veyance_win_install::set_launch_at_login(enabled)
        {
            self.show_toast(format!("Failed to update startup setting: {err}"), true, tx);
            return;
        }
        let mut cfg = self.snapshot.config.clone();
        cfg.launch_at_login = enabled;
        self.update_config(cfg);
        self.show_toast(
            if enabled {
                "Veyance will open on startup"
            } else {
                "Removed Veyance from startup"
            },
            false,
            tx,
        );
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode, tx: &mut Tx) {
        self.theme_mode = mode;
        tx.set_color_scheme(mode.color_scheme());
        let mut cfg = self.snapshot.config.clone();
        cfg.theme_mode = String::from(mode.as_str());
        self.update_config(cfg);
    }

    pub fn set_motion_mode(&mut self, mode: MotionMode) {
        self.motion_mode = mode;
        let mut cfg = self.snapshot.config.clone();
        cfg.motion_mode = String::from(mode.as_str());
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
