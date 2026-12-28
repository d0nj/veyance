use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::watch;

use crate::disk::{compute_hash_file, finalize_part};
use crate::model::{ChecksumState, DownloadId, DownloadStatus};

use super::{ActiveTransfer, TransferUpdate};

#[allow(clippy::too_many_arguments)]
pub(crate) async fn finish_and_verify(
    id: DownloadId,
    part_path: PathBuf,
    final_path: PathBuf,
    total_bytes: u64,
    expected_checksum: Option<String>,
    active: &Arc<ActiveTransfer>,
    cancel_rx: &mut watch::Receiver<bool>,
    updates_tx: &tokio::sync::mpsc::UnboundedSender<TransferUpdate>,
) {
    let mut computed_checksum: Option<String> = None;
    let mut checksum_algorithm: Option<String> = None;
    let mut verified: Option<bool> = None;

    if let Some(expected) = expected_checksum
        && !expected.trim().is_empty()
    {
        let alg = ChecksumState::detect_algorithm(Some(&expected)).to_string();
        checksum_algorithm = Some(alg.clone());

        let _ = updates_tx.send(TransferUpdate::StatusChanged {
            id,
            status: DownloadStatus::Verifying,
        });

        let hash_path = part_path.clone();
        let hash_cancel = cancel_rx.clone();
        let alg_clone = alg.clone();
        match tokio::task::spawn_blocking(move || {
            compute_hash_file(&hash_path, &alg_clone, &hash_cancel)
        })
        .await
        {
            Ok(Ok(None)) => {
                let _ = updates_tx.send(TransferUpdate::Paused {
                    id,
                    downloaded_bytes: total_bytes,
                    segments: active.snapshot_flushed_segments(),
                });
                return;
            }
            Ok(Ok(Some(computed))) => {
                let matched = computed.eq_ignore_ascii_case(expected.trim());
                computed_checksum = Some(computed.clone());
                verified = Some(matched);
                if !matched {
                    let _ = std::fs::remove_file(&part_path);
                    let _ = updates_tx.send(TransferUpdate::Failed {
                        id,
                        error: format!("{alg} mismatch (computed {computed})"),
                        downloaded_bytes: 0,
                        segments: Vec::new(),
                        computed_checksum,
                        checksum_algorithm,
                        verified,
                    });
                    return;
                }
            }
            Ok(Err(e)) => {
                let _ = updates_tx.send(TransferUpdate::Failed {
                    id,
                    error: format!("{alg} verification failed: {e}"),
                    downloaded_bytes: total_bytes,
                    segments: active.snapshot_flushed_segments(),
                    computed_checksum: None,
                    checksum_algorithm,
                    verified: Some(false),
                });
                return;
            }
            Err(e) => {
                let _ = updates_tx.send(TransferUpdate::Failed {
                    id,
                    error: format!("Checksum task failed: {e}"),
                    downloaded_bytes: total_bytes,
                    segments: active.snapshot_flushed_segments(),
                    computed_checksum: None,
                    checksum_algorithm,
                    verified: Some(false),
                });
                return;
            }
        }
    }

    if *cancel_rx.borrow() {
        let _ = updates_tx.send(TransferUpdate::Paused {
            id,
            downloaded_bytes: total_bytes,
            segments: active.snapshot_flushed_segments(),
        });
        return;
    }

    let rename_part = part_path.clone();
    let rename_final = final_path.clone();
    match tokio::task::spawn_blocking(move || finalize_part(&rename_part, &rename_final)).await {
        Ok(Ok(actual_final)) => {
            let _ = updates_tx.send(TransferUpdate::Completed {
                id,
                final_path: actual_final,
                total_bytes,
                computed_checksum,
                checksum_algorithm,
                verified,
            });
        }
        Ok(Err(e)) => {
            let _ = updates_tx.send(TransferUpdate::Failed {
                id,
                error: format!("Failed to finalize file: {e}"),
                downloaded_bytes: total_bytes,
                segments: active.snapshot_flushed_segments(),
                computed_checksum,
                checksum_algorithm,
                verified,
            });
        }
        Err(e) => {
            let _ = updates_tx.send(TransferUpdate::Failed {
                id,
                error: format!("Finalize task failed: {e}"),
                downloaded_bytes: total_bytes,
                segments: active.snapshot_flushed_segments(),
                computed_checksum,
                checksum_algorithm,
                verified,
            });
        }
    }
}
