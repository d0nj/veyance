use crate::disk::compute_hash_file;
use crate::filename::{
    MAX_BULK_URLS, classify_file, filename_from_url, sanitize_filename, validate_download_url,
};
use crate::model::{
    AddDownloadRequest, ChecksumState, DEFAULT_QUEUE_ID, DownloadId, DownloadRecord,
    DownloadStatus, EngineEvent, SPEED_HISTORY_LEN, UpdateState, now_unix_ms,
};
use crate::updater::{check_latest_release, download_and_verify_update};
use crate::worker::{TransferUpdate, category_for_filename};

use super::http::build_http_client;
use super::{Command, Coordinator, InternalEvent};

impl Coordinator {
    pub(super) async fn handle_command(&mut self, cmd: Command) {
        match cmd {
            Command::AddDownload(req) => {
                if let Err(err) = self.add_single_download(req) {
                    (self.on_event)(EngineEvent::Error(err));
                } else {
                    self.schedule_queued();
                    self.persist_state();
                    self.publish_snapshot();
                }
            }
            Command::AddUrlsBulk {
                urls,
                save_dir,
                queue_id,
            } => {
                let mut added = 0usize;
                for url in urls.into_iter().take(MAX_BULK_URLS) {
                    let req = AddDownloadRequest {
                        url,
                        save_dir: save_dir.clone(),
                        filename_override: None,
                        max_connections: None,
                        expected_checksum: None,
                        start_immediately: true,
                        queue_id: queue_id.clone(),
                        speed_limit_bps: None,
                        mirrors: Vec::new(),
                        referer: None,
                        headers: Vec::new(),
                    };
                    if self.add_single_download(req).is_ok() {
                        added += 1;
                    }
                }
                if added > 0 {
                    (self.on_event)(EngineEvent::Notice(format!("Queued {added} download(s)")));
                    self.schedule_queued();
                    self.persist_state();
                    self.publish_snapshot();
                }
            }
            Command::Pause(id) => {
                self.schedule_suspended.remove(&id);
                self.pending_resume.remove(&id);
                if let Some(entry) = self.active.get(&id) {
                    entry.transfer.cancel();
                } else if let Some(rec) = self.find_record_mut(id)
                    && rec.status == DownloadStatus::Queued
                {
                    rec.status = DownloadStatus::Paused;
                    self.persist_state();
                    self.publish_snapshot();
                }
            }
            Command::Resume(id) => {
                if let Some(rec) = self.find_record_mut(id)
                    && matches!(rec.status, DownloadStatus::Paused | DownloadStatus::Failed)
                {
                    rec.status = DownloadStatus::Queued;
                    rec.error = None;
                    self.schedule_queued();
                    self.persist_state();
                    self.publish_snapshot();
                }
            }
            Command::Retry(id) => {
                if let Some(rec) = self.find_record_mut(id)
                    && matches!(rec.status, DownloadStatus::Failed | DownloadStatus::Paused)
                {
                    rec.status = DownloadStatus::Queued;
                    rec.error = None;
                    self.schedule_queued();
                    self.persist_state();
                    self.publish_snapshot();
                }
            }
            Command::RetryAllFailed => {
                let mut count = 0usize;
                for rec in &mut self.downloads {
                    if rec.status == DownloadStatus::Failed {
                        rec.status = DownloadStatus::Queued;
                        rec.error = None;
                        count += 1;
                    }
                }
                if count > 0 {
                    self.schedule_queued();
                    self.persist_state();
                    self.publish_snapshot();
                }
            }
            Command::Restart(id) => {
                if let Some(entry) = self.active.get(&id) {
                    self.pending_restart.insert(id, ());
                    entry.transfer.cancel();
                } else {
                    self.reset_and_queue(id);
                }
            }
            Command::Remove { id, delete_file } => {
                if let Some(entry) = self.active.get(&id) {
                    self.pending_remove.insert(id, delete_file);
                    entry.transfer.cancel();
                } else {
                    self.remove_record_now(id, delete_file);
                }
            }
            Command::PauseAll => {
                self.schedule_suspended.clear();
                self.pending_resume.clear();
                for entry in self.active.values() {
                    entry.transfer.cancel();
                }
                for rec in &mut self.downloads {
                    if rec.status == DownloadStatus::Queued {
                        rec.status = DownloadStatus::Paused;
                    }
                }
                self.persist_state();
                self.publish_snapshot();
            }
            Command::ResumeAll => {
                for rec in &mut self.downloads {
                    if matches!(rec.status, DownloadStatus::Paused | DownloadStatus::Failed) {
                        rec.status = DownloadStatus::Queued;
                        rec.error = None;
                    }
                }
                self.schedule_queued();
                self.persist_state();
                self.publish_snapshot();
            }
            Command::ClearCompleted => {
                self.downloads
                    .retain(|d| d.status != DownloadStatus::Completed);
                self.persist_state();
                self.publish_snapshot();
            }
            Command::VerifyChecksum { id, expected } => {
                self.handle_verify_checksum(id, expected);
            }
            Command::AddMirror { id, url } => match validate_download_url(&url) {
                Ok(valid) => {
                    let normalized = valid.to_string();
                    let updated_mirrors = if let Some(rec) = self.find_record_mut(id) {
                        if !rec.mirrors.contains(&normalized) && rec.url != normalized {
                            rec.mirrors.push(normalized);
                        }
                        Some(rec.mirrors.clone())
                    } else {
                        None
                    };
                    if let Some(mirrors) = updated_mirrors {
                        if let Some(entry) = self.active.get(&id) {
                            entry.transfer.update_mirrors(mirrors);
                        }
                        self.persist_state();
                        self.publish_snapshot();
                    }
                }
                Err(e) => (self.on_event)(EngineEvent::Error(e)),
            },
            Command::RemoveMirror { id, url } => {
                let updated_mirrors = if let Some(rec) = self.find_record_mut(id) {
                    rec.mirrors.retain(|m| m != &url);
                    Some(rec.mirrors.clone())
                } else {
                    None
                };
                if let Some(mirrors) = updated_mirrors {
                    if let Some(entry) = self.active.get(&id) {
                        entry.transfer.update_mirrors(mirrors);
                    }
                    self.persist_state();
                    self.publish_snapshot();
                }
            }
            Command::RefreshUrl {
                id,
                new_url,
                headers,
            } => match validate_download_url(&new_url) {
                Ok(parsed) => {
                    let was_active = if let Some(entry) = self.active.get(&id) {
                        self.pending_resume.insert(id);
                        entry.transfer.cancel();
                        true
                    } else {
                        false
                    };
                    if let Some(rec) = self.find_record_mut(id) {
                        rec.url = parsed.to_string();
                        rec.host = parsed.host_str().unwrap_or("").to_string();
                        rec.final_url = None;
                        rec.error = None;
                        if let Some(hdrs) = headers {
                            rec.headers = hdrs;
                        }
                        if !was_active && rec.status != DownloadStatus::Completed {
                            rec.status = DownloadStatus::Queued;
                        }
                    }
                    if !was_active {
                        self.schedule_queued();
                    }
                    self.persist_state();
                    self.publish_snapshot();
                    (self.on_event)(EngineEvent::Notice(String::from(
                        "Download link refreshed — resuming",
                    )));
                }
                Err(e) => (self.on_event)(EngineEvent::Error(e)),
            },
            Command::UpdateQueue(queue) => {
                let mut sanitized = queue.sanitized();
                if let Some(existing) = self.queues.iter_mut().find(|q| q.id == sanitized.id) {
                    let schedule_disabled =
                        existing.schedule.enabled && !sanitized.schedule.enabled;
                    if schedule_disabled {
                        sanitized.paused = false;
                    }
                    let became_paused = sanitized.paused && !existing.paused;
                    *existing = sanitized.clone();
                    if became_paused {
                        for rec in &self.downloads {
                            if rec.queue_id == sanitized.id
                                && let Some(entry) = self.active.get(&rec.id)
                            {
                                entry.transfer.cancel();
                            }
                        }
                    }
                } else {
                    self.queues.push(sanitized);
                }
                self.schedule_queued();
                self.persist_state();
                self.publish_snapshot();
            }
            Command::MoveToQueue { id, queue_id } => {
                if self.queues.iter().any(|q| q.id == queue_id)
                    && let Some(rec) = self.find_record_mut(id)
                {
                    rec.queue_id = queue_id;
                    self.schedule_queued();
                    self.persist_state();
                    self.publish_snapshot();
                }
            }
            Command::MovePriority { id, delta } => {
                if let Some(rec) = self.find_record_mut(id) {
                    rec.priority = rec.priority.saturating_add(delta);
                }
                self.persist_state();
                self.publish_snapshot();
            }
            Command::SetDownloadSpeedLimit { id, bps } => {
                let cleaned = bps.filter(|&v| v > 0);
                if let Some(rec) = self.find_record_mut(id) {
                    rec.speed_limit_bps = cleaned;
                }
                if let Some(entry) = self.active.get(&id) {
                    entry.transfer.set_speed_limit(cleaned);
                }
                self.persist_state();
                self.publish_snapshot();
            }
            Command::ExportUrls(path) => {
                let lines: Vec<String> = self.downloads.iter().map(|d| d.url.clone()).collect();
                let body = lines.join("\n");
                match std::fs::write(&path, body) {
                    Ok(()) => (self.on_event)(EngineEvent::Notice(format!(
                        "Exported {} URL(s) to {}",
                        lines.len(),
                        path.display()
                    ))),
                    Err(e) => {
                        (self.on_event)(EngineEvent::Error(format!("Failed to export URLs: {e}")))
                    }
                }
            }
            Command::UpdateConfig(new_cfg) => {
                let sanitized = new_cfg.sanitized();
                let client_changed = sanitized.user_agent != self.config.user_agent
                    || sanitized.proxy.mode != self.config.proxy.mode
                    || sanitized.proxy.url != self.config.proxy.url
                    || sanitized.proxy.username != self.config.proxy.username
                    || sanitized.proxy.password != self.config.proxy.password;
                self.limiter.set_limit(sanitized.global_speed_limit_bps);
                if client_changed {
                    let (new_client, client_err) =
                        build_http_client(&sanitized.user_agent, &sanitized.proxy);
                    self.client = new_client;
                    if let Some(err) = client_err {
                        (self.on_event)(EngineEvent::Error(err));
                    }
                }
                self.config = sanitized;
                self.sync_rpc_server().await;
                self.schedule_queued();
                self.persist_state();
                self.publish_snapshot();
            }
            Command::SetSpeedLimit(bps) => {
                let cleaned = bps.filter(|&v| v > 0);
                self.config.global_speed_limit_bps = cleaned;
                self.limiter.set_limit(cleaned);
                self.persist_state();
                self.publish_snapshot();
            }
            Command::CheckForUpdates { silent } => {
                if matches!(
                    self.update_state,
                    UpdateState::Checking | UpdateState::Downloading { .. }
                ) {
                    return;
                }
                if !silent {
                    self.update_state = UpdateState::Checking;
                    self.publish_snapshot();
                }
                let client = self.client.clone();
                let tx = self.internal_tx.clone();
                tokio::spawn(async move {
                    let state = match check_latest_release(&client).await {
                        Ok(s) => s,
                        Err(message) => UpdateState::Error { message },
                    };
                    let _ = tx.send(InternalEvent::UpdateStateChanged { state, silent });
                });
            }
            Command::DownloadUpdate => {
                let UpdateState::Available {
                    version,
                    release_url,
                    asset_name,
                    download_url,
                    checksums_url,
                    size_bytes,
                    ..
                } = self.update_state.clone()
                else {
                    return;
                };

                self.update_state = UpdateState::Downloading {
                    version: version.clone(),
                    downloaded_bytes: 0,
                    total_bytes: size_bytes,
                };
                self.publish_snapshot();

                let client = self.client.clone();
                let updates_dir = self.updates_dir.clone();
                let tx = self.internal_tx.clone();
                tokio::spawn(async move {
                    let prog_tx = tx.clone();
                    let prog_ver = version.clone();
                    let res = download_and_verify_update(
                        &client,
                        &asset_name,
                        &download_url,
                        &checksums_url,
                        size_bytes,
                        &updates_dir,
                        move |downloaded_bytes, total_bytes| {
                            let _ = prog_tx.send(InternalEvent::UpdateStateChanged {
                                state: UpdateState::Downloading {
                                    version: prog_ver.clone(),
                                    downloaded_bytes,
                                    total_bytes,
                                },
                                silent: false,
                            });
                        },
                    )
                    .await;

                    let final_state = match res {
                        Ok(installer_path) => UpdateState::ReadyToInstall {
                            version,
                            installer_path,
                            release_url,
                        },
                        Err(message) => UpdateState::Error { message },
                    };
                    let _ = tx.send(InternalEvent::UpdateStateChanged {
                        state: final_state,
                        silent: false,
                    });
                });
            }
            Command::DismissUpdate => {
                self.update_state = UpdateState::Idle;
                self.publish_snapshot();
            }
            Command::Shutdown(_) => {}
        }
    }

    fn add_single_download(&mut self, req: AddDownloadRequest) -> Result<DownloadId, String> {
        let parsed = validate_download_url(&req.url)?;
        let host = parsed.host_str().unwrap_or("").to_string();
        let base_save_dir = req
            .save_dir
            .unwrap_or_else(|| self.config.default_dir.clone());

        let raw_name = req
            .filename_override
            .filter(|s| !s.trim().is_empty())
            .or_else(|| filename_from_url(&parsed))
            .unwrap_or_else(|| String::from("download.bin"));
        let sanitized = sanitize_filename(&raw_name);
        let category = classify_file(&sanitized);
        let save_dir = if self.config.organize_by_category {
            base_save_dir.join(category.folder_name())
        } else {
            base_save_dir
        };

        let (final_path, part_path) = self.path_registry.reserve_unique(&save_dir, &sanitized);
        let final_filename = final_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
            .unwrap_or(sanitized);

        let id = self.next_id;
        self.next_id += 1;

        let max_connections = req
            .max_connections
            .unwrap_or(self.config.default_connections)
            .clamp(1, 16);

        let expected_checksum = req
            .expected_checksum
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        let algorithm = ChecksumState::detect_algorithm(expected_checksum.as_deref()).to_string();

        let queue_id = req
            .queue_id
            .filter(|qid| self.queues.iter().any(|q| &q.id == qid))
            .unwrap_or_else(|| String::from(DEFAULT_QUEUE_ID));

        let mut mirrors = Vec::new();
        for m in req.mirrors {
            if let Ok(u) = validate_download_url(&m) {
                let s = u.to_string();
                if s != parsed.as_str() && !mirrors.contains(&s) {
                    mirrors.push(s);
                }
            }
        }

        let record = DownloadRecord {
            id,
            url: parsed.to_string(),
            final_url: None,
            host,
            filename: final_filename.clone(),
            save_dir,
            part_path,
            final_path,
            category: classify_file(&final_filename),
            status: if req.start_immediately {
                DownloadStatus::Queued
            } else {
                DownloadStatus::Paused
            },
            total_bytes: None,
            downloaded_bytes: 0,
            speed_bps: 0,
            peak_speed_bps: 0,
            eta_secs: None,
            active_connections: 0,
            max_connections,
            supports_range: false,
            etag: None,
            last_modified: None,
            content_type: None,
            segments: Vec::new(),
            speed_history_kib: [0; SPEED_HISTORY_LEN],
            speed_history_len: 0,
            error: None,
            checksum: ChecksumState {
                algorithm,
                expected: expected_checksum,
                computed: None,
                verified: None,
            },
            created_at_ms: now_unix_ms(),
            completed_at_ms: None,
            queue_id,
            priority: 0,
            speed_limit_bps: req.speed_limit_bps.filter(|&v| v > 0),
            mirrors,
            referer: req.referer.filter(|s| !s.trim().is_empty()),
            headers: req.headers,
        };

        self.downloads.insert(0, record);
        Ok(id)
    }

    fn handle_verify_checksum(&mut self, id: DownloadId, expected: Option<String>) {
        let normalized = expected
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let Some(rec) = self.find_record_mut(id) else {
            return;
        };

        if let Some(ref exp) = normalized {
            rec.checksum.expected = Some(exp.clone());
            rec.checksum.algorithm = ChecksumState::detect_algorithm(Some(exp)).to_string();
        }

        if rec.status != DownloadStatus::Completed {
            self.persist_state();
            self.publish_snapshot();
            return;
        }

        let path = rec.final_path.clone();
        let expected_for_check = rec.checksum.expected.clone();
        let algorithm = ChecksumState::detect_algorithm(expected_for_check.as_deref()).to_string();
        let alg_for_task = algorithm.clone();
        let tx = self.internal_tx.clone();
        let cancel_rx = self.shutdown_tx.subscribe();
        tokio::spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                compute_hash_file(&path, &alg_for_task, &cancel_rx)
            })
            .await
            .map_err(|e| format!("Verify task failed: {e}"))
            .and_then(|r| {
                r.map_err(|e| format!("Failed to read file: {e}"))
                    .and_then(|opt| opt.ok_or_else(|| String::from("Cancelled")))
            });
            let _ = tx.send(InternalEvent::VerifyDone {
                id,
                algorithm,
                expected: expected_for_check,
                result,
            });
        });
    }

    pub(super) fn handle_internal(&mut self, ev: InternalEvent) {
        match ev {
            InternalEvent::Transfer(update) => self.handle_transfer_update(update),
            InternalEvent::VerifyDone {
                id,
                algorithm,
                expected,
                result,
            } => {
                if let Some(rec) = self.find_record_mut(id) {
                    match result {
                        Ok(computed) => {
                            let verified = expected
                                .as_deref()
                                .map(|e| computed.eq_ignore_ascii_case(e));
                            rec.checksum.algorithm = algorithm;
                            rec.checksum.computed = Some(computed);
                            rec.checksum.verified = verified;
                        }
                        Err(err) => {
                            (self.on_event)(EngineEvent::Error(err));
                        }
                    }
                    self.persist_state();
                    self.publish_snapshot();
                }
            }
            InternalEvent::UpdateStateChanged { state, silent } => {
                if silent {
                    if let UpdateState::Available { ref version, .. } = state {
                        let msg = format!("Veyance v{version} is available");
                        self.update_state = state;
                        self.publish_snapshot();
                        (self.on_event)(EngineEvent::Notice(msg));
                    }
                    return;
                }

                match &state {
                    UpdateState::Error { message } => {
                        (self.on_event)(EngineEvent::Error(message.clone()));
                    }
                    UpdateState::ReadyToInstall { version, .. } => {
                        (self.on_event)(EngineEvent::Notice(format!(
                            "Veyance v{version} verified and ready to install"
                        )));
                    }
                    _ => {}
                }
                self.update_state = state;
                self.publish_snapshot();
            }
        }
    }

    fn handle_transfer_update(&mut self, update: TransferUpdate) {
        match update {
            TransferUpdate::Probed {
                id,
                info,
                filename,
                final_path,
                part_path,
            } => {
                if let Some(rec) = self.find_record_mut(id) {
                    rec.final_url = Some(info.final_url);
                    rec.total_bytes = info.total_bytes;
                    rec.supports_range = info.supports_range;
                    rec.etag = info.etag;
                    rec.last_modified = info.last_modified;
                    rec.content_type = info.content_type;
                    rec.filename = filename.clone();
                    rec.category = category_for_filename(&filename);
                    rec.final_path = final_path;
                    rec.part_path = part_path;
                }
                self.persist_state();
                self.publish_snapshot();
            }
            TransferUpdate::StatusChanged { id, status } => {
                if let Some(rec) = self.find_record_mut(id) {
                    rec.status = status;
                }
                self.publish_snapshot();
            }
            TransferUpdate::RangeFallback { id, total_bytes } => {
                if let Some(rec) = self.find_record_mut(id) {
                    rec.supports_range = false;
                    if total_bytes.is_some() {
                        rec.total_bytes = total_bytes;
                    }
                    rec.downloaded_bytes = 0;
                    rec.segments.clear();
                }
                if let Some(entry) = self.active.get_mut(&id) {
                    let now = std::time::Instant::now();
                    entry.samples.clear();
                    entry.samples.push_back((now, 0));
                    entry.ema_speed_bps = 0.0;
                    entry.displayed_eta_secs = None;
                    entry.has_displayed_speed = false;
                    entry.last_display_update = now;
                }
                self.publish_snapshot();
            }
            TransferUpdate::Completed {
                id,
                final_path,
                total_bytes,
                computed_checksum,
                checksum_algorithm,
                verified,
            } => {
                self.active.remove(&id);
                let mut completed_queue_id: Option<String> = None;
                if let Some(rec) = self.downloads.iter_mut().find(|d| d.id == id) {
                    self.path_registry
                        .release_pair(&rec.final_path, &rec.part_path);
                    completed_queue_id = Some(rec.queue_id.clone());
                    rec.status = DownloadStatus::Completed;
                    rec.final_path = final_path.clone();
                    if let Some(name) = final_path.file_name().and_then(|n| n.to_str()) {
                        rec.filename = name.to_string();
                        rec.category = category_for_filename(name);
                    }
                    rec.total_bytes = Some(total_bytes);
                    rec.downloaded_bytes = total_bytes;
                    rec.speed_bps = 0;
                    rec.eta_secs = Some(0);
                    rec.active_connections = 0;
                    rec.error = None;
                    rec.completed_at_ms = Some(now_unix_ms());
                    if let Some(alg) = checksum_algorithm {
                        rec.checksum.algorithm = alg;
                    }
                    if computed_checksum.is_some() {
                        rec.checksum.computed = computed_checksum;
                        rec.checksum.verified = verified;
                    }
                }
                if let Some(delete_file) = self.pending_remove.remove(&id) {
                    self.remove_record_now(id, delete_file);
                    return;
                }
                if self.pending_restart.remove(&id).is_some() {
                    self.reset_and_queue(id);
                    return;
                }
                self.schedule_queued();
                if let Some(qid) = completed_queue_id {
                    self.check_queue_completion(&qid);
                }
                self.persist_state();
                self.publish_snapshot();
            }
            TransferUpdate::Paused {
                id,
                downloaded_bytes,
                segments,
            } => {
                self.active.remove(&id);
                let auto_requeue =
                    self.schedule_suspended.remove(&id) || self.pending_resume.remove(&id);
                if let Some(rec) = self.find_record_mut(id) {
                    rec.status = if auto_requeue {
                        DownloadStatus::Queued
                    } else {
                        DownloadStatus::Paused
                    };
                    rec.downloaded_bytes = downloaded_bytes;
                    rec.segments = segments;
                    rec.speed_bps = 0;
                    rec.eta_secs = None;
                    rec.active_connections = 0;
                }
                if let Some(delete_file) = self.pending_remove.remove(&id) {
                    self.remove_record_now(id, delete_file);
                    return;
                }
                if self.pending_restart.remove(&id).is_some() {
                    self.reset_and_queue(id);
                    return;
                }
                self.schedule_queued();
                self.persist_state();
                self.publish_snapshot();
            }
            TransferUpdate::Failed {
                id,
                error,
                downloaded_bytes,
                segments,
                computed_checksum,
                checksum_algorithm,
                verified,
            } => {
                self.active.remove(&id);
                if let Some(rec) = self.find_record_mut(id) {
                    rec.status = DownloadStatus::Failed;
                    rec.error = Some(error);
                    rec.downloaded_bytes = downloaded_bytes;
                    rec.segments = segments;
                    rec.speed_bps = 0;
                    rec.eta_secs = None;
                    rec.active_connections = 0;
                    if let Some(alg) = checksum_algorithm {
                        rec.checksum.algorithm = alg;
                    }
                    if computed_checksum.is_some() {
                        rec.checksum.computed = computed_checksum;
                        rec.checksum.verified = verified;
                    }
                }
                if let Some(delete_file) = self.pending_remove.remove(&id) {
                    self.remove_record_now(id, delete_file);
                    return;
                }
                if self.pending_restart.remove(&id).is_some() {
                    self.reset_and_queue(id);
                    return;
                }
                self.schedule_queued();
                self.persist_state();
                self.publish_snapshot();
            }
        }
    }

    fn reset_and_queue(&mut self, id: DownloadId) {
        if let Some(rec) = self.downloads.iter_mut().find(|d| d.id == id) {
            let _ = std::fs::remove_file(&rec.part_path);
            rec.final_url = None;
            rec.etag = None;
            rec.last_modified = None;
            rec.total_bytes = None;
            rec.supports_range = false;
            rec.downloaded_bytes = 0;
            rec.speed_bps = 0;
            rec.peak_speed_bps = 0;
            rec.speed_history_len = 0;
            rec.eta_secs = None;
            rec.active_connections = 0;
            rec.segments.clear();
            rec.error = None;
            rec.completed_at_ms = None;
            rec.checksum.computed = None;
            rec.checksum.verified = None;
            rec.status = DownloadStatus::Queued;
            self.path_registry
                .reserve_pair(&rec.final_path, &rec.part_path);
        }
        self.schedule_queued();
        self.persist_state();
        self.publish_snapshot();
    }

    fn remove_record_now(&mut self, id: DownloadId, delete_file: bool) {
        if let Some(pos) = self.downloads.iter().position(|d| d.id == id) {
            let rec = self.downloads.remove(pos);
            self.path_registry
                .release_pair(&rec.final_path, &rec.part_path);
            let _ = std::fs::remove_file(&rec.part_path);
            if delete_file {
                let _ = std::fs::remove_file(&rec.final_path);
            }
        }
        self.schedule_queued();
        self.persist_state();
        self.publish_snapshot();
    }
}
