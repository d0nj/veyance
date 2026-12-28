pub mod finalize;
pub mod segmented;
pub mod single;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use reqwest::Client;
use tokio::sync::watch;

use crate::disk::PositionalFile;
use crate::filename::{PathRegistry, classify_file, filename_from_url, sanitize_filename};
use crate::limiter::RateLimiter;
use crate::model::{
    DownloadId, DownloadRecord, DownloadStatus, EngineConfig, FileCategory, SegmentProgress,
    SegmentStatus,
};
use crate::probe::{ProbeInfo, probe_url};

pub(crate) const MAX_CHUNK_SLICE: usize = 64 * 1024;

pub struct LiveSegment {
    pub id: u8,
    pub start: u64,
    pub end_inclusive: Arc<AtomicU64>,
    pub flushed_cursor: Arc<AtomicU64>,
    pub live_cursor: Arc<AtomicU64>,
    pub mirror_idx: Arc<AtomicU8>,
    pub status: SegmentStatus,
}

impl LiveSegment {
    pub(crate) fn from_progress(seg: &SegmentProgress) -> Self {
        let initial = seg.start.saturating_add(seg.downloaded);
        Self {
            id: seg.id,
            start: seg.start,
            end_inclusive: Arc::new(AtomicU64::new(seg.end)),
            flushed_cursor: Arc::new(AtomicU64::new(initial)),
            live_cursor: Arc::new(AtomicU64::new(initial)),
            mirror_idx: Arc::new(AtomicU8::new(seg.mirror_idx)),
            status: seg.status,
        }
    }

    fn to_progress(&self, use_live: bool) -> SegmentProgress {
        let end = self.end_inclusive.load(Ordering::Acquire);
        let cursor = if use_live {
            self.live_cursor.load(Ordering::Acquire)
        } else {
            self.flushed_cursor.load(Ordering::Acquire)
        };
        let total = if end >= self.start {
            end.saturating_sub(self.start).saturating_add(1)
        } else {
            0
        };
        let downloaded = cursor.saturating_sub(self.start).min(total);
        let status = if downloaded >= total && total > 0 {
            SegmentStatus::Completed
        } else {
            self.status
        };
        SegmentProgress {
            id: self.id,
            start: self.start,
            end,
            downloaded,
            status,
            mirror_idx: self.mirror_idx.load(Ordering::Relaxed),
        }
    }
}

pub struct ActiveTransfer {
    pub id: DownloadId,
    pub single_flushed_bytes: Arc<AtomicU64>,
    pub single_live_bytes: Arc<AtomicU64>,
    pub active_connections: Arc<AtomicU8>,
    pub segments: Arc<Mutex<Vec<LiveSegment>>>,
    pub download_limiter: Arc<RateLimiter>,
    pub mirrors: Arc<RwLock<Vec<String>>>,
    pub mirror_failures: Arc<Mutex<Vec<u8>>>,
    pub cancel_tx: watch::Sender<bool>,
}

impl ActiveTransfer {
    pub fn new(
        id: DownloadId,
        initial_downloaded: u64,
        initial_segments: &[SegmentProgress],
        speed_limit_bps: Option<u64>,
        mirrors: Vec<String>,
    ) -> Self {
        let (cancel_tx, _) = watch::channel(false);
        let live: Vec<LiveSegment> = initial_segments
            .iter()
            .map(LiveSegment::from_progress)
            .collect();
        let mirror_count = mirrors.len() + 1;
        Self {
            id,
            single_flushed_bytes: Arc::new(AtomicU64::new(initial_downloaded)),
            single_live_bytes: Arc::new(AtomicU64::new(initial_downloaded)),
            active_connections: Arc::new(AtomicU8::new(0)),
            segments: Arc::new(Mutex::new(live)),
            download_limiter: Arc::new(RateLimiter::new(speed_limit_bps)),
            mirrors: Arc::new(RwLock::new(mirrors)),
            mirror_failures: Arc::new(Mutex::new(vec![0u8; mirror_count])),
            cancel_tx,
        }
    }

    pub fn cancel(&self) {
        let _ = self.cancel_tx.send(true);
    }

    pub fn is_cancelled(&self) -> bool {
        *self.cancel_tx.borrow()
    }

    pub fn set_speed_limit(&self, bps: Option<u64>) {
        self.download_limiter.set_limit(bps);
    }

    pub fn update_mirrors(&self, new_mirrors: Vec<String>) {
        let new_len = new_mirrors.len() + 1;
        if let Ok(mut guard) = self.mirrors.write() {
            *guard = new_mirrors;
        }
        if let Ok(mut fails) = self.mirror_failures.lock() {
            *fails = vec![0u8; new_len];
        }
    }

    pub fn snapshot_flushed_segments(&self) -> Vec<SegmentProgress> {
        let guard = match self.segments.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        guard.iter().map(|s| s.to_progress(false)).collect()
    }

    pub fn snapshot_live_segments(&self) -> Vec<SegmentProgress> {
        let guard = match self.segments.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        guard.iter().map(|s| s.to_progress(true)).collect()
    }

    pub fn flushed_downloaded_bytes(&self) -> u64 {
        let guard = match self.segments.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if guard.is_empty() {
            self.single_flushed_bytes.load(Ordering::Relaxed)
        } else {
            guard.iter().map(|s| s.to_progress(false).downloaded).sum()
        }
    }

    pub fn live_downloaded_bytes(&self) -> u64 {
        let guard = match self.segments.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if guard.is_empty() {
            self.single_live_bytes.load(Ordering::Relaxed)
        } else {
            guard.iter().map(|s| s.to_progress(true).downloaded).sum()
        }
    }
}

#[derive(Debug)]
pub enum TransferUpdate {
    Probed {
        id: DownloadId,
        info: ProbeInfo,
        filename: String,
        final_path: PathBuf,
        part_path: PathBuf,
    },
    StatusChanged {
        id: DownloadId,
        status: DownloadStatus,
    },
    RangeFallback {
        id: DownloadId,
        total_bytes: Option<u64>,
    },
    Completed {
        id: DownloadId,
        final_path: PathBuf,
        total_bytes: u64,
        computed_checksum: Option<String>,
        checksum_algorithm: Option<String>,
        verified: Option<bool>,
    },
    Paused {
        id: DownloadId,
        downloaded_bytes: u64,
        segments: Vec<SegmentProgress>,
    },
    Failed {
        id: DownloadId,
        error: String,
        downloaded_bytes: u64,
        segments: Vec<SegmentProgress>,
        computed_checksum: Option<String>,
        checksum_algorithm: Option<String>,
        verified: Option<bool>,
    },
}

pub(crate) enum WorkerExit {
    Done,
    Cancelled,
    RangeFallback,
    Reprobe,
    Failed(String),
}

pub use segmented::build_initial_segments;

#[allow(clippy::too_many_arguments)]
pub async fn run_transfer(
    record: DownloadRecord,
    config: EngineConfig,
    client: Client,
    global_limiter: Arc<RateLimiter>,
    path_registry: PathRegistry,
    active: Arc<ActiveTransfer>,
    updates_tx: tokio::sync::mpsc::UnboundedSender<TransferUpdate>,
) {
    let mut cancel_rx = active.cancel_tx.subscribe();
    let id = record.id;

    let mut target_url = record
        .final_url
        .clone()
        .unwrap_or_else(|| record.url.clone());
    let mut total_bytes = record.total_bytes;
    let mut supports_range = record.supports_range;
    let mut etag = record.etag.clone();
    let mut last_modified = record.last_modified.clone();
    let mut part_path = record.part_path.clone();
    let mut final_path = record.final_path.clone();
    let mut current_filename = record.filename.clone();
    let mut existing_segments = record.segments.clone();
    let expected_checksum = record.checksum.expected.clone();
    let referer = record.referer.clone();
    let headers = record.headers.clone();

    let mut has_reprobed = false;
    let mut force_probe =
        !is_valid_resume_state(supports_range, total_bytes, &existing_segments, &part_path);

    loop {
        if force_probe {
            let _ = updates_tx.send(TransferUpdate::StatusChanged {
                id,
                status: DownloadStatus::Probing,
            });

            let probe_res = probe_url(
                &client,
                &record.url,
                referer.as_deref(),
                &headers,
                &mut cancel_rx,
            )
            .await;

            if *cancel_rx.borrow() {
                let _ = updates_tx.send(TransferUpdate::Paused {
                    id,
                    downloaded_bytes: active.flushed_downloaded_bytes(),
                    segments: active.snapshot_flushed_segments(),
                });
                return;
            }

            let info = match probe_res {
                Ok(info) => info,
                Err(err) => {
                    let _ = updates_tx.send(TransferUpdate::Failed {
                        id,
                        error: err,
                        downloaded_bytes: active.flushed_downloaded_bytes(),
                        segments: active.snapshot_flushed_segments(),
                        computed_checksum: None,
                        checksum_algorithm: None,
                        verified: None,
                    });
                    return;
                }
            };

            let can_keep_existing_after_reprobe = has_reprobed
                && info.supports_range
                && info.total_bytes == total_bytes
                && is_valid_resume_state(true, info.total_bytes, &existing_segments, &part_path);

            target_url = info.final_url.clone();
            total_bytes = info.total_bytes;
            supports_range = info.supports_range;
            etag = info.etag.clone();
            last_modified = info.last_modified.clone();

            let resolved_name = if let Some(ref suggested) = info.suggested_filename {
                sanitize_filename(suggested)
            } else if current_filename == "download.bin" {
                url::Url::parse(&info.final_url)
                    .ok()
                    .and_then(|u| filename_from_url(&u))
                    .map(|s| sanitize_filename(&s))
                    .unwrap_or_else(|| current_filename.clone())
            } else {
                current_filename.clone()
            };

            if !can_keep_existing_after_reprobe && resolved_name != current_filename {
                let target_dir = if config.organize_by_category {
                    let old_cat_folder = classify_file(&current_filename).folder_name();
                    let new_cat_folder = classify_file(&resolved_name).folder_name();
                    let base_dir = if record.save_dir.file_name().and_then(|n| n.to_str())
                        == Some(old_cat_folder)
                    {
                        record
                            .save_dir
                            .parent()
                            .map(PathBuf::from)
                            .unwrap_or_else(|| record.save_dir.clone())
                    } else {
                        record.save_dir.clone()
                    };
                    base_dir.join(new_cat_folder)
                } else {
                    record.save_dir.clone()
                };
                path_registry.release_pair(&final_path, &part_path);
                let (new_final, new_part) =
                    path_registry.reserve_unique(&target_dir, &resolved_name);
                if part_path.exists() && part_path != new_part {
                    let _ = std::fs::remove_file(&part_path);
                }
                final_path = new_final;
                part_path = new_part;
                current_filename = final_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
                    .unwrap_or(resolved_name);
            }

            if !can_keep_existing_after_reprobe {
                existing_segments.clear();
                active.single_flushed_bytes.store(0, Ordering::Relaxed);
                active.single_live_bytes.store(0, Ordering::Relaxed);
                if let Ok(mut guard) = active.segments.lock() {
                    guard.clear();
                }
            }

            let _ = updates_tx.send(TransferUpdate::Probed {
                id,
                info,
                filename: current_filename.clone(),
                final_path: final_path.clone(),
                part_path: part_path.clone(),
            });
        }

        if *cancel_rx.borrow() {
            let _ = updates_tx.send(TransferUpdate::Paused {
                id,
                downloaded_bytes: active.flushed_downloaded_bytes(),
                segments: active.snapshot_flushed_segments(),
            });
            return;
        }

        let _ = updates_tx.send(TransferUpdate::StatusChanged {
            id,
            status: DownloadStatus::Downloading,
        });

        let open_path = part_path.clone();
        let prealloc_size = if supports_range { total_bytes } else { None };
        let file = match tokio::task::spawn_blocking(move || {
            PositionalFile::open_or_create(&open_path, prealloc_size)
        })
        .await
        {
            Ok(Ok(f)) => f,
            Ok(Err(e)) => {
                let _ = updates_tx.send(TransferUpdate::Failed {
                    id,
                    error: format!("Failed to open part file: {e}"),
                    downloaded_bytes: active.flushed_downloaded_bytes(),
                    segments: active.snapshot_flushed_segments(),
                    computed_checksum: None,
                    checksum_algorithm: None,
                    verified: None,
                });
                return;
            }
            Err(e) => {
                let _ = updates_tx.send(TransferUpdate::Failed {
                    id,
                    error: format!("Disk task error: {e}"),
                    downloaded_bytes: active.flushed_downloaded_bytes(),
                    segments: active.snapshot_flushed_segments(),
                    computed_checksum: None,
                    checksum_algorithm: None,
                    verified: None,
                });
                return;
            }
        };

        if total_bytes == Some(0) {
            let sync_file = file.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = sync_file.set_len(0);
                sync_file.sync_all()
            })
            .await;
            drop(file);
            finalize::finish_and_verify(
                id,
                part_path,
                final_path,
                0,
                expected_checksum,
                &active,
                &mut cancel_rx,
                &updates_tx,
            )
            .await;
            return;
        }

        let use_segmented = supports_range && total_bytes.is_some_and(|t| t > 0);
        let mut fallback_to_single = !use_segmented;

        if use_segmented {
            let total = total_bytes.unwrap_or(0);
            let initial_segs = if !existing_segments.is_empty() {
                existing_segments.clone()
            } else {
                build_initial_segments(total, record.max_connections, config.min_segment_bytes)
            };

            {
                let mut guard = match active.segments.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                *guard = initial_segs
                    .iter()
                    .map(LiveSegment::from_progress)
                    .collect();
            }

            let if_range = etag.clone().or_else(|| last_modified.clone());
            let can_refresh_redirect = !has_reprobed && target_url != record.url;

            let outcome = segmented::run_segmented(
                &record.url,
                &target_url,
                if_range,
                referer.as_deref(),
                &headers,
                total,
                record.max_connections,
                config.max_retries,
                can_refresh_redirect,
                file.clone(),
                client.clone(),
                global_limiter.clone(),
                active.clone(),
            )
            .await;

            match outcome {
                WorkerExit::Done => {
                    let downloaded = active.flushed_downloaded_bytes();
                    let segs = active.snapshot_flushed_segments();
                    let all_done = segs.iter().all(SegmentProgress::is_complete);
                    if downloaded != total || !all_done {
                        let _ = updates_tx.send(TransferUpdate::Failed {
                            id,
                            error: format!(
                                "Incomplete transfer: expected {total} bytes, got {downloaded}"
                            ),
                            downloaded_bytes: downloaded,
                            segments: segs,
                            computed_checksum: None,
                            checksum_algorithm: None,
                            verified: None,
                        });
                        return;
                    }
                }
                WorkerExit::Cancelled => {
                    let _ = updates_tx.send(TransferUpdate::Paused {
                        id,
                        downloaded_bytes: active.flushed_downloaded_bytes(),
                        segments: active.snapshot_flushed_segments(),
                    });
                    return;
                }
                WorkerExit::Reprobe => {
                    if !has_reprobed {
                        has_reprobed = true;
                        existing_segments = active.snapshot_flushed_segments();
                        force_probe = true;
                        drop(file);
                        continue;
                    }
                    let _ = updates_tx.send(TransferUpdate::Failed {
                        id,
                        error: String::from("Remote file changed or link expired during transfer"),
                        downloaded_bytes: active.flushed_downloaded_bytes(),
                        segments: active.snapshot_flushed_segments(),
                        computed_checksum: None,
                        checksum_algorithm: None,
                        verified: None,
                    });
                    return;
                }
                WorkerExit::RangeFallback => {
                    if !has_reprobed {
                        has_reprobed = true;
                        existing_segments.clear();
                        total_bytes = None;
                        etag = None;
                        last_modified = None;
                        supports_range = false;
                        active.single_flushed_bytes.store(0, Ordering::Relaxed);
                        active.single_live_bytes.store(0, Ordering::Relaxed);
                        if let Ok(mut guard) = active.segments.lock() {
                            guard.clear();
                        }
                        let trunc_file = file.clone();
                        let _ = tokio::task::spawn_blocking(move || trunc_file.set_len(0)).await;
                        let _ = updates_tx.send(TransferUpdate::RangeFallback {
                            id,
                            total_bytes: None,
                        });
                        drop(file);
                        force_probe = true;
                        continue;
                    }
                    fallback_to_single = true;
                    total_bytes = None;
                    active.single_flushed_bytes.store(0, Ordering::Relaxed);
                    active.single_live_bytes.store(0, Ordering::Relaxed);
                    if let Ok(mut guard) = active.segments.lock() {
                        guard.clear();
                    }
                    let trunc_file = file.clone();
                    let _ = tokio::task::spawn_blocking(move || trunc_file.set_len(0)).await;
                    let _ = updates_tx.send(TransferUpdate::RangeFallback {
                        id,
                        total_bytes: None,
                    });
                }
                WorkerExit::Failed(err) => {
                    let _ = updates_tx.send(TransferUpdate::Failed {
                        id,
                        error: err,
                        downloaded_bytes: active.flushed_downloaded_bytes(),
                        segments: active.snapshot_flushed_segments(),
                        computed_checksum: None,
                        checksum_algorithm: None,
                        verified: None,
                    });
                    return;
                }
            }
        }

        if fallback_to_single {
            active.single_flushed_bytes.store(0, Ordering::Relaxed);
            active.single_live_bytes.store(0, Ordering::Relaxed);
            if let Ok(mut guard) = active.segments.lock() {
                guard.clear();
            }
            let trunc_file = file.clone();
            let _ = tokio::task::spawn_blocking(move || trunc_file.set_len(0)).await;

            let outcome = single::run_single_stream(
                &record.url,
                &target_url,
                referer.as_deref(),
                &headers,
                total_bytes,
                config.max_retries,
                file.clone(),
                client.clone(),
                global_limiter.clone(),
                active.clone(),
                &updates_tx,
            )
            .await;

            match outcome {
                WorkerExit::Done => {}
                WorkerExit::Cancelled => {
                    let _ = updates_tx.send(TransferUpdate::Paused {
                        id,
                        downloaded_bytes: active.flushed_downloaded_bytes(),
                        segments: Vec::new(),
                    });
                    return;
                }
                WorkerExit::RangeFallback | WorkerExit::Reprobe | WorkerExit::Failed(_) => {
                    let err = match outcome {
                        WorkerExit::Failed(e) => e,
                        _ => String::from("Unexpected stream failure"),
                    };
                    let _ = updates_tx.send(TransferUpdate::Failed {
                        id,
                        error: err,
                        downloaded_bytes: active.flushed_downloaded_bytes(),
                        segments: Vec::new(),
                        computed_checksum: None,
                        checksum_algorithm: None,
                        verified: None,
                    });
                    return;
                }
            }
        }

        let final_bytes = active.flushed_downloaded_bytes();
        let sync_file = file.clone();
        if let Err(e) = tokio::task::spawn_blocking(move || sync_file.sync_all())
            .await
            .map_err(std::io::Error::other)
            .and_then(|r| r)
        {
            let _ = updates_tx.send(TransferUpdate::Failed {
                id,
                error: format!("Failed to flush file to disk: {e}"),
                downloaded_bytes: final_bytes,
                segments: active.snapshot_flushed_segments(),
                computed_checksum: None,
                checksum_algorithm: None,
                verified: None,
            });
            return;
        }
        drop(file);

        finalize::finish_and_verify(
            id,
            part_path,
            final_path,
            final_bytes,
            expected_checksum,
            &active,
            &mut cancel_rx,
            &updates_tx,
        )
        .await;
        return;
    }
}

fn is_valid_resume_state(
    supports_range: bool,
    total_bytes: Option<u64>,
    segments: &[SegmentProgress],
    part_path: &PathBuf,
) -> bool {
    if !supports_range || segments.is_empty() {
        return false;
    }
    let Some(total) = total_bytes else {
        return false;
    };
    if total == 0 {
        return false;
    }
    let Ok(meta) = std::fs::metadata(part_path) else {
        return false;
    };
    if meta.len() != total {
        return false;
    }
    segments
        .iter()
        .all(|s| s.start <= s.end && s.end < total && s.downloaded <= s.len())
}

pub(crate) fn pick_source_url(
    primary_url: &str,
    active: &ActiveTransfer,
    seg_id: u8,
    failover_step: usize,
) -> (u8, String) {
    let mirrors = match active.mirrors.read() {
        Ok(g) => g.clone(),
        Err(p) => p.into_inner().clone(),
    };
    if mirrors.is_empty() {
        return (0, primary_url.to_string());
    }

    let total_sources = mirrors.len() + 1;
    let fails = match active.mirror_failures.lock() {
        Ok(g) => g.clone(),
        Err(p) => p.into_inner().clone(),
    };

    let preferred_start = ((seg_id as usize) + failover_step) % total_sources;
    for offset in 0..total_sources {
        let idx = (preferred_start + offset) % total_sources;
        if fails.get(idx).copied().unwrap_or(0) < 3 {
            let url = if idx == 0 {
                primary_url.to_string()
            } else {
                mirrors[idx - 1].clone()
            };
            return (idx as u8, url);
        }
    }

    let idx = preferred_start;
    let url = if idx == 0 {
        primary_url.to_string()
    } else {
        mirrors[idx - 1].clone()
    };
    (idx as u8, url)
}

pub(crate) fn record_mirror_result(active: &ActiveTransfer, idx: u8, success: bool) {
    if let Ok(mut fails) = active.mirror_failures.lock() {
        let pos = idx as usize;
        if pos >= fails.len() {
            fails.resize(pos + 1, 0);
        }
        if success {
            fails[pos] = 0;
        } else {
            fails[pos] = fails[pos].saturating_add(1);
        }
    }
}

pub(crate) async fn backoff_retry(
    attempts: &mut u8,
    max_retries: u8,
    cancel_rx: &mut watch::Receiver<bool>,
) -> bool {
    if *attempts >= max_retries {
        return false;
    }
    let shift = (*attempts).min(4);
    let delay_ms = 300u64 << shift;
    *attempts = attempts.saturating_add(1);

    tokio::select! {
        _ = tokio::time::sleep(Duration::from_millis(delay_ms)) => !*cancel_rx.borrow(),
        _ = wait_cancelled(cancel_rx) => false,
    }
}

pub(crate) async fn wait_cancelled(rx: &mut watch::Receiver<bool>) {
    if *rx.borrow() {
        return;
    }
    while rx.changed().await.is_ok() {
        if *rx.borrow() {
            return;
        }
    }
}

pub fn category_for_filename(filename: &str) -> FileCategory {
    classify_file(filename)
}
