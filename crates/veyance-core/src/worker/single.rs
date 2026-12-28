use std::sync::Arc;
use std::sync::atomic::Ordering;

use futures_util::StreamExt;
use reqwest::header::CONTENT_LENGTH;
use reqwest::{Client, StatusCode};

use crate::disk::{CoalescingWriter, PositionalFile};
use crate::limiter::RateLimiter;
use crate::probe::apply_custom_headers_for_url;

use super::{
    ActiveTransfer, MAX_CHUNK_SLICE, TransferUpdate, WorkerExit, backoff_retry, wait_cancelled,
};

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_single_stream(
    origin_url: &str,
    url: &str,
    referer: Option<&str>,
    headers: &[(String, String)],
    known_total: Option<u64>,
    max_retries: u8,
    file: PositionalFile,
    client: Client,
    global_limiter: Arc<RateLimiter>,
    active: Arc<ActiveTransfer>,
    updates_tx: &tokio::sync::mpsc::UnboundedSender<TransferUpdate>,
) -> WorkerExit {
    let mut cancel_rx = active.cancel_tx.subscribe();
    let mut attempts = 0u8;

    loop {
        if *cancel_rx.borrow() {
            return WorkerExit::Cancelled;
        }

        active.single_flushed_bytes.store(0, Ordering::Relaxed);
        active.single_live_bytes.store(0, Ordering::Relaxed);
        let trunc_file = file.clone();
        let _ = tokio::task::spawn_blocking(move || trunc_file.set_len(0)).await;
        let mut writer = CoalescingWriter::new(file.clone(), 0);

        active.active_connections.store(1, Ordering::Relaxed);

        let req = apply_custom_headers_for_url(client.get(url), origin_url, url, referer, headers);
        let resp_res = tokio::select! {
            res = req.send() => res,
            _ = wait_cancelled(&mut cancel_rx) => {
                active.active_connections.store(0, Ordering::Relaxed);
                return WorkerExit::Cancelled;
            }
        };

        let resp = match resp_res {
            Ok(r) => r,
            Err(e) => {
                active.active_connections.store(0, Ordering::Relaxed);
                if !backoff_retry(&mut attempts, max_retries, &mut cancel_rx).await {
                    if *cancel_rx.borrow() {
                        return WorkerExit::Cancelled;
                    }
                    return WorkerExit::Failed(format!("Network error: {e}"));
                }
                continue;
            }
        };

        let status = resp.status();
        if !status.is_success() {
            active.active_connections.store(0, Ordering::Relaxed);
            let retryable = status.is_server_error()
                || status == StatusCode::TOO_MANY_REQUESTS
                || status == StatusCode::REQUEST_TIMEOUT;
            if retryable && backoff_retry(&mut attempts, max_retries, &mut cancel_rx).await {
                continue;
            }
            if *cancel_rx.borrow() {
                return WorkerExit::Cancelled;
            }
            return WorkerExit::Failed(format!("HTTP {status}"));
        }

        let resp_content_len = resp
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
            .or(known_total);

        if resp_content_len.is_some() && resp_content_len != known_total {
            let _ = updates_tx.send(TransferUpdate::RangeFallback {
                id: active.id,
                total_bytes: resp_content_len,
            });
        }

        let mut stream = resp.bytes_stream();
        let mut stream_err: Option<String> = None;

        loop {
            let next_chunk = tokio::select! {
                item = stream.next() => item,
                _ = wait_cancelled(&mut cancel_rx) => {
                    let _ = writer.flush().await;
                    let flushed = writer.flushed_position();
                    active.single_flushed_bytes.store(flushed, Ordering::Relaxed);
                    active.single_live_bytes.store(flushed, Ordering::Relaxed);
                    active.active_connections.store(0, Ordering::Relaxed);
                    return WorkerExit::Cancelled;
                }
            };

            let Some(chunk_res) = next_chunk else {
                break;
            };

            match chunk_res {
                Ok(chunk) => {
                    let mut slice: &[u8] = &chunk;
                    while !slice.is_empty() {
                        let slice_cap = global_limiter
                            .chunk_slice_bytes(MAX_CHUNK_SLICE)
                            .min(active.download_limiter.chunk_slice_bytes(MAX_CHUNK_SLICE));
                        let take = slice.len().min(slice_cap);
                        let piece = &slice[..take];

                        if !global_limiter.acquire(take as u64, &mut cancel_rx).await
                            || !active
                                .download_limiter
                                .acquire(take as u64, &mut cancel_rx)
                                .await
                        {
                            let _ = writer.flush().await;
                            let flushed = writer.flushed_position();
                            active
                                .single_flushed_bytes
                                .store(flushed, Ordering::Relaxed);
                            active.single_live_bytes.store(flushed, Ordering::Relaxed);
                            active.active_connections.store(0, Ordering::Relaxed);
                            return WorkerExit::Cancelled;
                        }

                        if let Err(e) = writer.write(piece).await {
                            let flushed = writer.flushed_position();
                            active
                                .single_flushed_bytes
                                .store(flushed, Ordering::Relaxed);
                            active.single_live_bytes.store(flushed, Ordering::Relaxed);
                            active.active_connections.store(0, Ordering::Relaxed);
                            return WorkerExit::Failed(format!("Disk write error: {e}"));
                        }

                        active
                            .single_flushed_bytes
                            .store(writer.flushed_position(), Ordering::Relaxed);
                        active
                            .single_live_bytes
                            .store(writer.live_position(), Ordering::Relaxed);
                        slice = &slice[take..];
                    }
                }
                Err(e) => {
                    stream_err = Some(format!("Stream read error: {e}"));
                    break;
                }
            }
        }

        if let Err(e) = writer.flush().await {
            let flushed = writer.flushed_position();
            active
                .single_flushed_bytes
                .store(flushed, Ordering::Relaxed);
            active.single_live_bytes.store(flushed, Ordering::Relaxed);
            active.active_connections.store(0, Ordering::Relaxed);
            return WorkerExit::Failed(format!("Disk flush error: {e}"));
        }
        let flushed = writer.flushed_position();
        active
            .single_flushed_bytes
            .store(flushed, Ordering::Relaxed);
        active.single_live_bytes.store(flushed, Ordering::Relaxed);
        active.active_connections.store(0, Ordering::Relaxed);

        if let Some(err) = stream_err {
            if !backoff_retry(&mut attempts, max_retries, &mut cancel_rx).await {
                if *cancel_rx.borrow() {
                    return WorkerExit::Cancelled;
                }
                return WorkerExit::Failed(err);
            }
            continue;
        }

        if let Some(expected_len) = resp_content_len
            && flushed != expected_len
        {
            if !backoff_retry(&mut attempts, max_retries, &mut cancel_rx).await {
                if *cancel_rx.borrow() {
                    return WorkerExit::Cancelled;
                }
                return WorkerExit::Failed(format!(
                    "Truncated download: expected {expected_len} bytes, got {flushed}"
                ));
            }
            continue;
        }

        return WorkerExit::Done;
    }
}
