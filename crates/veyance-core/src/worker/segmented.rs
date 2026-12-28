use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header::{CONTENT_RANGE, CONTENT_TYPE, IF_RANGE, RANGE};
use reqwest::{Client, StatusCode};
use tokio::sync::{Notify, watch};

use crate::disk::{CoalescingWriter, PositionalFile};
use crate::limiter::RateLimiter;
use crate::model::{SegmentProgress, SegmentStatus};
use crate::probe::{apply_custom_headers_for_url, parse_content_range};

use super::{
    ActiveTransfer, LiveSegment, MAX_CHUNK_SLICE, WorkerExit, backoff_retry, pick_source_url,
    record_mirror_result, wait_cancelled,
};

const STEAL_MIN_REMAINING: u64 = 2 * 1024 * 1024;
const MAX_SEGMENTS: usize = 64;

#[derive(Clone)]
struct SegmentLease {
    index: usize,
    seg_id: u8,
    start: u64,
    flushed_cursor: Arc<AtomicU64>,
    live_cursor: Arc<AtomicU64>,
    end_inclusive: Arc<AtomicU64>,
    mirror_idx: Arc<AtomicU8>,
}

enum ClaimResult {
    Lease(SegmentLease),
    WaitForRetry,
    AllDone,
}

pub fn build_initial_segments(
    total_bytes: u64,
    max_connections: u8,
    min_segment_bytes: u64,
) -> Vec<SegmentProgress> {
    if total_bytes == 0 {
        return Vec::new();
    }
    let min_seg = min_segment_bytes.max(1);
    let max_by_size = (total_bytes / min_seg).max(1);
    let count = (max_connections.max(1) as u64).min(max_by_size).min(32) as usize;
    let base_len = total_bytes / count as u64;
    let mut segments = Vec::with_capacity(count);
    let mut start = 0u64;

    for idx in 0..count {
        let end = if idx + 1 == count {
            total_bytes - 1
        } else {
            start + base_len - 1
        };
        segments.push(SegmentProgress {
            id: idx as u8,
            start,
            end,
            downloaded: 0,
            status: SegmentStatus::Pending,
            mirror_idx: 0,
        });
        start = end + 1;
    }
    segments
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_segmented(
    origin_url: &str,
    primary_url: &str,
    if_range: Option<String>,
    referer: Option<&str>,
    headers: &[(String, String)],
    expected_total: u64,
    max_connections: u8,
    max_retries: u8,
    can_refresh_redirect: bool,
    file: PositionalFile,
    client: Client,
    global_limiter: Arc<RateLimiter>,
    active: Arc<ActiveTransfer>,
) -> WorkerExit {
    let worker_count = max_connections.clamp(1, 16) as usize;
    let max_segments = (worker_count * 4).min(MAX_SEGMENTS);
    let (local_cancel_tx, _) = watch::channel(false);
    let range_fallback = Arc::new(AtomicBool::new(false));
    let reprobe_requested = Arc::new(AtomicBool::new(false));
    let first_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let work_notify = Arc::new(Notify::new());

    let mut parent_cancel = active.cancel_tx.subscribe();
    let forward_tx = local_cancel_tx.clone();
    let forward_notify = work_notify.clone();
    let cancel_forwarder = tokio::spawn(async move {
        wait_cancelled(&mut parent_cancel).await;
        let _ = forward_tx.send(true);
        forward_notify.notify_waiters();
    });

    let mut handles = Vec::with_capacity(worker_count);
    for _ in 0..worker_count {
        let origin_url = origin_url.to_string();
        let primary_url = primary_url.to_string();
        let if_range = if_range.clone();
        let referer = referer.map(str::to_string);
        let headers = headers.to_vec();
        let file = file.clone();
        let client = client.clone();
        let global_limiter = global_limiter.clone();
        let active = active.clone();
        let local_cancel_tx = local_cancel_tx.clone();
        let local_cancel_rx = local_cancel_tx.subscribe();
        let range_fallback = range_fallback.clone();
        let reprobe_requested = reprobe_requested.clone();
        let first_error = first_error.clone();
        let work_notify = work_notify.clone();

        handles.push(tokio::spawn(async move {
            segment_worker_loop(
                origin_url,
                primary_url,
                if_range,
                referer,
                headers,
                expected_total,
                max_retries,
                max_segments,
                can_refresh_redirect,
                file,
                client,
                global_limiter,
                active,
                local_cancel_tx,
                local_cancel_rx,
                range_fallback,
                reprobe_requested,
                first_error,
                work_notify,
            )
            .await;
        }));
    }

    for handle in handles {
        let _ = handle.await;
    }
    cancel_forwarder.abort();

    if active.is_cancelled() {
        return WorkerExit::Cancelled;
    }
    if reprobe_requested.load(Ordering::Acquire) {
        return WorkerExit::Reprobe;
    }
    if range_fallback.load(Ordering::Acquire) {
        return WorkerExit::RangeFallback;
    }
    if let Ok(mut guard) = first_error.lock()
        && let Some(err) = guard.take()
    {
        return WorkerExit::Failed(err);
    }
    WorkerExit::Done
}

#[allow(clippy::too_many_arguments)]
async fn segment_worker_loop(
    origin_url: String,
    primary_url: String,
    if_range: Option<String>,
    referer: Option<String>,
    headers: Vec<(String, String)>,
    expected_total: u64,
    max_retries: u8,
    max_segments: usize,
    can_refresh_redirect: bool,
    file: PositionalFile,
    client: Client,
    global_limiter: Arc<RateLimiter>,
    active: Arc<ActiveTransfer>,
    local_cancel_tx: watch::Sender<bool>,
    mut local_cancel_rx: watch::Receiver<bool>,
    range_fallback: Arc<AtomicBool>,
    reprobe_requested: Arc<AtomicBool>,
    first_error: Arc<Mutex<Option<String>>>,
    work_notify: Arc<Notify>,
) {
    let mut writer = CoalescingWriter::new(file, 0);

    loop {
        if *local_cancel_rx.borrow() {
            break;
        }

        let lease = match claim_or_steal_segment(&active.segments, max_segments) {
            ClaimResult::Lease(l) => l,
            ClaimResult::WaitForRetry => {
                tokio::select! {
                    _ = work_notify.notified() => continue,
                    _ = tokio::time::sleep(Duration::from_millis(150)) => continue,
                    _ = wait_cancelled(&mut local_cancel_rx) => break,
                }
            }
            ClaimResult::AllDone => break,
        };

        active.active_connections.fetch_add(1, Ordering::Relaxed);
        let seg_result = execute_segment(
            &origin_url,
            &primary_url,
            if_range.as_deref(),
            referer.as_deref(),
            &headers,
            expected_total,
            max_retries,
            can_refresh_redirect,
            &lease,
            &mut writer,
            &client,
            &global_limiter,
            &active,
            &mut local_cancel_rx,
        )
        .await;
        active.active_connections.fetch_sub(1, Ordering::Relaxed);

        match seg_result {
            WorkerExit::Done => {
                set_segment_status(&active.segments, lease.index, SegmentStatus::Completed);
                work_notify.notify_waiters();
            }
            WorkerExit::Cancelled => {
                let end = lease.end_inclusive.load(Ordering::Acquire);
                let cur = lease.flushed_cursor.load(Ordering::Acquire);
                let status = if cur > end {
                    SegmentStatus::Completed
                } else {
                    SegmentStatus::Pending
                };
                set_segment_status(&active.segments, lease.index, status);
                work_notify.notify_waiters();
                break;
            }
            WorkerExit::RangeFallback => {
                range_fallback.store(true, Ordering::Release);
                let _ = local_cancel_tx.send(true);
                work_notify.notify_waiters();
                break;
            }
            WorkerExit::Reprobe => {
                reprobe_requested.store(true, Ordering::Release);
                let _ = local_cancel_tx.send(true);
                work_notify.notify_waiters();
                break;
            }
            WorkerExit::Failed(err) => {
                set_segment_status(&active.segments, lease.index, SegmentStatus::Pending);
                if let Ok(mut guard) = first_error.lock()
                    && guard.is_none()
                {
                    *guard = Some(err);
                }
                let _ = local_cancel_tx.send(true);
                work_notify.notify_waiters();
                break;
            }
        }
    }
}

fn claim_or_steal_segment(
    segments: &Arc<Mutex<Vec<LiveSegment>>>,
    max_segments: usize,
) -> ClaimResult {
    let mut guard = match segments.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };

    for (idx, seg) in guard.iter_mut().enumerate() {
        if seg.status == SegmentStatus::Pending {
            let cur = seg.flushed_cursor.load(Ordering::Acquire);
            let end = seg.end_inclusive.load(Ordering::Acquire);
            if cur > end {
                seg.status = SegmentStatus::Completed;
                continue;
            }
            seg.live_cursor.store(cur, Ordering::Release);
            seg.status = SegmentStatus::Active;
            return ClaimResult::Lease(SegmentLease {
                index: idx,
                seg_id: seg.id,
                start: seg.start,
                flushed_cursor: seg.flushed_cursor.clone(),
                live_cursor: seg.live_cursor.clone(),
                end_inclusive: seg.end_inclusive.clone(),
                mirror_idx: seg.mirror_idx.clone(),
            });
        }
    }

    let has_retrying = guard.iter().any(|s| s.status == SegmentStatus::Retrying);

    if guard.len() < max_segments {
        let mut best_victim: Option<(usize, u64, u64, u64)> = None;
        for (idx, seg) in guard.iter().enumerate() {
            if seg.status != SegmentStatus::Active {
                continue;
            }
            let cur = seg.live_cursor.load(Ordering::Acquire);
            let end = seg.end_inclusive.load(Ordering::Acquire);
            if end < cur {
                continue;
            }
            let remaining = end - cur + 1;
            if remaining >= STEAL_MIN_REMAINING {
                let is_better = best_victim
                    .map(|(_, best_rem, _, _)| remaining > best_rem)
                    .unwrap_or(true);
                if is_better {
                    best_victim = Some((idx, remaining, cur, end));
                }
            }
        }

        if let Some((victim_idx, remaining, cur, old_end)) = best_victim {
            let split_point = cur + (remaining / 2);
            if split_point > cur && split_point <= old_end {
                guard[victim_idx]
                    .end_inclusive
                    .store(split_point - 1, Ordering::Release);

                let new_id = guard.len().min(u8::MAX as usize) as u8;
                let new_seg = LiveSegment {
                    id: new_id,
                    start: split_point,
                    end_inclusive: Arc::new(AtomicU64::new(old_end)),
                    flushed_cursor: Arc::new(AtomicU64::new(split_point)),
                    live_cursor: Arc::new(AtomicU64::new(split_point)),
                    mirror_idx: Arc::new(AtomicU8::new(0)),
                    status: SegmentStatus::Active,
                };
                let lease = SegmentLease {
                    index: guard.len(),
                    seg_id: new_seg.id,
                    start: new_seg.start,
                    flushed_cursor: new_seg.flushed_cursor.clone(),
                    live_cursor: new_seg.live_cursor.clone(),
                    end_inclusive: new_seg.end_inclusive.clone(),
                    mirror_idx: new_seg.mirror_idx.clone(),
                };
                guard.push(new_seg);
                return ClaimResult::Lease(lease);
            }
        }
    }

    if has_retrying {
        ClaimResult::WaitForRetry
    } else {
        ClaimResult::AllDone
    }
}

fn set_segment_status(
    segments: &Arc<Mutex<Vec<LiveSegment>>>,
    index: usize,
    status: SegmentStatus,
) {
    let mut guard = match segments.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if let Some(seg) = guard.get_mut(index) {
        seg.status = status;
    }
}

#[allow(clippy::too_many_arguments)]
async fn execute_segment(
    origin_url: &str,
    primary_url: &str,
    if_range: Option<&str>,
    referer: Option<&str>,
    headers: &[(String, String)],
    expected_total: u64,
    max_retries: u8,
    can_refresh_redirect: bool,
    lease: &SegmentLease,
    writer: &mut CoalescingWriter,
    client: &Client,
    global_limiter: &Arc<RateLimiter>,
    active: &Arc<ActiveTransfer>,
    cancel_rx: &mut watch::Receiver<bool>,
) -> WorkerExit {
    let mut attempts = 0u8;
    let mut failover_step = 0usize;

    loop {
        if *cancel_rx.borrow() {
            return WorkerExit::Cancelled;
        }

        let cur = lease.flushed_cursor.load(Ordering::Acquire);
        let end = lease.end_inclusive.load(Ordering::Acquire);
        if cur > end {
            return WorkerExit::Done;
        }

        lease.live_cursor.store(cur, Ordering::Release);
        writer.reset_offset(cur);
        let request_start_pos = cur;

        let (mirror_idx, req_url) =
            pick_source_url(primary_url, active, lease.seg_id, failover_step);
        lease.mirror_idx.store(mirror_idx, Ordering::Relaxed);

        let mut req = apply_custom_headers_for_url(
            client
                .get(&req_url)
                .header(RANGE, format!("bytes={cur}-{end}")),
            origin_url,
            &req_url,
            referer,
            headers,
        );
        if mirror_idx == 0
            && let Some(ir) = if_range
        {
            req = req.header(IF_RANGE, ir);
        }

        let resp_res = tokio::select! {
            res = req.send() => res,
            _ = wait_cancelled(cancel_rx) => return WorkerExit::Cancelled,
        };

        let resp = match resp_res {
            Ok(r) => r,
            Err(e) => {
                record_mirror_result(active, mirror_idx, false);
                failover_step = failover_step.wrapping_add(1);
                if !retry_or_fail(
                    &mut attempts,
                    max_retries,
                    &active.segments,
                    lease.index,
                    cancel_rx,
                )
                .await
                {
                    if *cancel_rx.borrow() {
                        return WorkerExit::Cancelled;
                    }
                    return WorkerExit::Failed(format!("Network error: {e}"));
                }
                continue;
            }
        };

        let status = resp.status();
        if status == StatusCode::OK {
            if mirror_idx > 0 {
                record_mirror_result(active, mirror_idx, false);
                failover_step = failover_step.wrapping_add(1);
                if retry_or_fail(
                    &mut attempts,
                    max_retries,
                    &active.segments,
                    lease.index,
                    cancel_rx,
                )
                .await
                {
                    continue;
                }
            }
            return WorkerExit::RangeFallback;
        }

        if status != StatusCode::PARTIAL_CONTENT {
            if can_refresh_redirect
                && mirror_idx == 0
                && matches!(
                    status,
                    StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::GONE
                )
            {
                return WorkerExit::Reprobe;
            }

            record_mirror_result(active, mirror_idx, false);
            failover_step = failover_step.wrapping_add(1);

            let retryable = status.is_server_error()
                || status == StatusCode::TOO_MANY_REQUESTS
                || status == StatusCode::REQUEST_TIMEOUT
                || mirror_idx > 0;
            if retryable
                && retry_or_fail(
                    &mut attempts,
                    max_retries,
                    &active.segments,
                    lease.index,
                    cancel_rx,
                )
                .await
            {
                continue;
            }
            if *cancel_rx.borrow() {
                return WorkerExit::Cancelled;
            }
            return WorkerExit::Failed(format!("HTTP {status}"));
        }

        if let Some(ct) = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            && ct.to_ascii_lowercase().contains("multipart/byteranges")
        {
            if mirror_idx > 0 {
                record_mirror_result(active, mirror_idx, false);
                failover_step = failover_step.wrapping_add(1);
                if retry_or_fail(
                    &mut attempts,
                    max_retries,
                    &active.segments,
                    lease.index,
                    cancel_rx,
                )
                .await
                {
                    continue;
                }
            }
            return WorkerExit::RangeFallback;
        }

        if let Some(cr_header) = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
        {
            let Some((cr_start, cr_end, cr_total)) = parse_content_range(cr_header) else {
                if mirror_idx > 0 {
                    record_mirror_result(active, mirror_idx, false);
                    failover_step = failover_step.wrapping_add(1);
                    if retry_or_fail(
                        &mut attempts,
                        max_retries,
                        &active.segments,
                        lease.index,
                        cancel_rx,
                    )
                    .await
                    {
                        continue;
                    }
                }
                return WorkerExit::RangeFallback;
            };
            if cr_start != cur || cr_end < cur {
                if mirror_idx > 0 {
                    record_mirror_result(active, mirror_idx, false);
                    failover_step = failover_step.wrapping_add(1);
                    if retry_or_fail(
                        &mut attempts,
                        max_retries,
                        &active.segments,
                        lease.index,
                        cancel_rx,
                    )
                    .await
                    {
                        continue;
                    }
                }
                return WorkerExit::RangeFallback;
            }
            if let Some(t) = cr_total
                && t != expected_total
            {
                if mirror_idx > 0 {
                    record_mirror_result(active, mirror_idx, false);
                    failover_step = failover_step.wrapping_add(1);
                    if retry_or_fail(
                        &mut attempts,
                        max_retries,
                        &active.segments,
                        lease.index,
                        cancel_rx,
                    )
                    .await
                    {
                        continue;
                    }
                }
                return WorkerExit::Reprobe;
            }
        } else {
            if mirror_idx > 0 {
                record_mirror_result(active, mirror_idx, false);
                failover_step = failover_step.wrapping_add(1);
                if retry_or_fail(
                    &mut attempts,
                    max_retries,
                    &active.segments,
                    lease.index,
                    cancel_rx,
                )
                .await
                {
                    continue;
                }
            }
            return WorkerExit::RangeFallback;
        }

        record_mirror_result(active, mirror_idx, true);
        set_segment_status(&active.segments, lease.index, SegmentStatus::Active);
        let mut stream = resp.bytes_stream();
        let mut stream_err: Option<String> = None;

        loop {
            let cur_pos = writer.live_position();
            let dyn_end = lease.end_inclusive.load(Ordering::Acquire);
            if cur_pos > dyn_end {
                break;
            }

            let next_chunk = tokio::select! {
                item = stream.next() => item,
                _ = wait_cancelled(cancel_rx) => {
                    let _ = writer.flush().await;
                    let flushed = writer.flushed_position();
                    lease.flushed_cursor.store(flushed, Ordering::Release);
                    lease.live_cursor.store(flushed, Ordering::Release);
                    return WorkerExit::Cancelled;
                }
            };

            let Some(chunk_res) = next_chunk else {
                break;
            };

            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    stream_err = Some(format!("Stream read error: {e}"));
                    break;
                }
            };

            let mut slice: &[u8] = &chunk;
            let mut hit_boundary = false;

            while !slice.is_empty() {
                let pos = writer.live_position();
                let current_end = lease.end_inclusive.load(Ordering::Acquire);
                if pos > current_end {
                    hit_boundary = true;
                    break;
                }
                let slice_cap = global_limiter
                    .chunk_slice_bytes(MAX_CHUNK_SLICE)
                    .min(active.download_limiter.chunk_slice_bytes(MAX_CHUNK_SLICE));
                let allowed = (current_end - pos + 1).min(slice_cap as u64) as usize;
                let take = slice.len().min(allowed);
                let piece = &slice[..take];

                if !global_limiter.acquire(take as u64, cancel_rx).await
                    || !active
                        .download_limiter
                        .acquire(take as u64, cancel_rx)
                        .await
                {
                    let _ = writer.flush().await;
                    let flushed = writer.flushed_position();
                    lease.flushed_cursor.store(flushed, Ordering::Release);
                    lease.live_cursor.store(flushed, Ordering::Release);
                    return WorkerExit::Cancelled;
                }

                if let Err(e) = writer.write(piece).await {
                    let flushed = writer.flushed_position();
                    lease.flushed_cursor.store(flushed, Ordering::Release);
                    lease.live_cursor.store(flushed, Ordering::Release);
                    return WorkerExit::Failed(format!("Disk write error: {e}"));
                }

                lease
                    .flushed_cursor
                    .store(writer.flushed_position(), Ordering::Release);
                lease
                    .live_cursor
                    .store(writer.live_position(), Ordering::Release);

                slice = &slice[take..];
                if writer.live_position() > current_end {
                    hit_boundary = true;
                    break;
                }
            }

            if hit_boundary {
                break;
            }
        }

        if let Err(e) = writer.flush().await {
            let flushed = writer.flushed_position();
            lease.flushed_cursor.store(flushed, Ordering::Release);
            lease.live_cursor.store(flushed, Ordering::Release);
            return WorkerExit::Failed(format!("Disk flush error: {e}"));
        }

        let final_pos = writer.flushed_position();
        lease.flushed_cursor.store(final_pos, Ordering::Release);
        lease.live_cursor.store(final_pos, Ordering::Release);

        if final_pos > request_start_pos {
            attempts = 0;
        }

        let final_end = lease.end_inclusive.load(Ordering::Acquire);
        if final_pos > final_end {
            return WorkerExit::Done;
        }

        record_mirror_result(active, mirror_idx, false);
        failover_step = failover_step.wrapping_add(1);

        if let Some(err) = stream_err {
            if !retry_or_fail(
                &mut attempts,
                max_retries,
                &active.segments,
                lease.index,
                cancel_rx,
            )
            .await
            {
                if *cancel_rx.borrow() {
                    return WorkerExit::Cancelled;
                }
                return WorkerExit::Failed(err);
            }
        } else if !retry_or_fail(
            &mut attempts,
            max_retries,
            &active.segments,
            lease.index,
            cancel_rx,
        )
        .await
        {
            if *cancel_rx.borrow() {
                return WorkerExit::Cancelled;
            }
            return WorkerExit::Failed(format!(
                "Server closed stream early at byte {final_pos} (expected end {final_end}, start {})",
                lease.start
            ));
        }
    }
}

async fn retry_or_fail(
    attempts: &mut u8,
    max_retries: u8,
    segments: &Arc<Mutex<Vec<LiveSegment>>>,
    seg_index: usize,
    cancel_rx: &mut watch::Receiver<bool>,
) -> bool {
    if *attempts >= max_retries {
        return false;
    }
    set_segment_status(segments, seg_index, SegmentStatus::Retrying);
    backoff_retry(attempts, max_retries, cancel_rx).await
}
