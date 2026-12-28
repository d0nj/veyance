use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use tokio::sync::mpsc;

use crate::metrics::read_process_memory;
use crate::model::{
    DownloadId, DownloadQueue, DownloadRecord, DownloadStatus, EngineConfig, EngineEvent,
    EngineSnapshot, UpdateState,
};
use crate::schedule::{execute_post_queue_action, is_within_schedule, local_hour_minute};
use crate::store::PersistedState;
use crate::worker::{ActiveTransfer, run_transfer};

use super::{ActiveEntry, Coordinator, InternalEvent};

impl Coordinator {
    pub(super) fn evaluate_schedules(&mut self) {
        let (hour, minute) = local_hour_minute();
        let mut should_schedule = false;

        for queue in &self.queues {
            if !queue.schedule.enabled || queue.paused {
                continue;
            }
            let in_window = is_within_schedule(&queue.schedule, hour, minute);
            if in_window {
                should_schedule = true;
            } else {
                for rec in &self.downloads {
                    if rec.queue_id == queue.id
                        && let Some(entry) = self.active.get(&rec.id)
                    {
                        self.schedule_suspended.insert(rec.id);
                        entry.transfer.cancel();
                    }
                }
            }
        }

        if should_schedule {
            let before = self.active.len();
            self.schedule_queued();
            if self.active.len() != before {
                self.persist_state();
                self.publish_snapshot();
            }
        }
    }

    pub(super) fn check_queue_completion(&mut self, queue_id: &str) {
        if !self.queues_that_ran.contains(queue_id) {
            return;
        }
        let has_remaining = self.downloads.iter().any(|d| {
            d.queue_id == queue_id && (d.is_active() || d.status == DownloadStatus::Queued)
        });
        if !has_remaining {
            self.queues_that_ran.remove(queue_id);
            if let Some(queue) = self.queues.iter().find(|q| q.id == queue_id)
                && let Some(msg) = execute_post_queue_action(queue.post_action, &queue.name)
            {
                (self.on_event)(EngineEvent::Notice(msg));
            }
        }
    }

    pub(super) fn schedule_queued(&mut self) {
        let global_max = self.config.max_concurrent as usize;
        let (hour, minute) = local_hour_minute();

        while self.active.len() < global_max {
            let mut active_per_queue: HashMap<&str, usize> = HashMap::new();
            for rec in &self.downloads {
                if self.active.contains_key(&rec.id) {
                    *active_per_queue.entry(rec.queue_id.as_str()).or_insert(0) += 1;
                }
            }

            let mut best_candidate: Option<(DownloadId, i32, u64)> = None;
            for rec in &self.downloads {
                if rec.status != DownloadStatus::Queued || self.active.contains_key(&rec.id) {
                    continue;
                }
                let Some(queue) = self.queues.iter().find(|q| q.id == rec.queue_id) else {
                    continue;
                };
                if queue.paused {
                    continue;
                }
                if queue.schedule.enabled && !is_within_schedule(&queue.schedule, hour, minute) {
                    continue;
                }
                let q_active = active_per_queue
                    .get(queue.id.as_str())
                    .copied()
                    .unwrap_or(0);
                if q_active >= queue.max_concurrent as usize {
                    continue;
                }

                let is_better = match best_candidate {
                    None => true,
                    Some((_, best_prio, best_created)) => {
                        rec.priority > best_prio
                            || (rec.priority == best_prio && rec.created_at_ms < best_created)
                    }
                };
                if is_better {
                    best_candidate = Some((rec.id, rec.priority, rec.created_at_ms));
                }
            }

            let Some((id, _, _)) = best_candidate else {
                break;
            };

            let Some(rec) = self.find_record_mut(id) else {
                break;
            };
            let qid = rec.queue_id.clone();
            rec.status = DownloadStatus::Probing;
            rec.error = None;
            let record_clone = rec.clone();

            self.queues_that_ran.insert(qid);

            let active_transfer = Arc::new(ActiveTransfer::new(
                id,
                record_clone.downloaded_bytes,
                &record_clone.segments,
                record_clone.speed_limit_bps,
                record_clone.mirrors.clone(),
            ));

            let (tx, mut rx) = mpsc::unbounded_channel();
            let forward_tx = self.internal_tx.clone();
            tokio::spawn(async move {
                while let Some(u) = rx.recv().await {
                    if forward_tx.send(InternalEvent::Transfer(u)).is_err() {
                        break;
                    }
                }
            });

            let config = self.config.clone();
            let client = self.client.clone();
            let limiter = self.limiter.clone();
            let registry = self.path_registry.clone();
            let transfer_for_task = active_transfer.clone();
            let initial_bytes = record_clone.downloaded_bytes;

            let join = tokio::spawn(async move {
                run_transfer(
                    record_clone,
                    config,
                    client,
                    limiter,
                    registry,
                    transfer_for_task,
                    tx,
                )
                .await;
            });

            self.active.insert(
                id,
                ActiveEntry {
                    transfer: active_transfer,
                    last_bytes: initial_bytes,
                    last_sample: Instant::now(),
                    ema_speed_bps: 0.0,
                    join,
                },
            );
        }
    }

    pub(super) fn on_telemetry_tick(&mut self) {
        let now = Instant::now();
        for (id, entry) in &mut self.active {
            let current_bytes = entry.transfer.live_downloaded_bytes();
            let elapsed = now
                .saturating_duration_since(entry.last_sample)
                .as_secs_f64();
            let delta = current_bytes.saturating_sub(entry.last_bytes);
            entry.last_bytes = current_bytes;
            entry.last_sample = now;

            let instant_bps = if elapsed > 0.001 {
                delta as f64 / elapsed
            } else {
                0.0
            };

            if entry.ema_speed_bps == 0.0 {
                entry.ema_speed_bps = instant_bps;
            } else {
                entry.ema_speed_bps = entry.ema_speed_bps * 0.65 + instant_bps * 0.35;
            }
            let speed_bps = entry.ema_speed_bps.round() as u64;
            let conns = entry.transfer.active_connections.load(Ordering::Relaxed);
            let segs = entry.transfer.snapshot_live_segments();

            if let Some(rec) = self.downloads.iter_mut().find(|d| d.id == *id) {
                rec.downloaded_bytes = current_bytes;
                rec.speed_bps = speed_bps;
                rec.peak_speed_bps = rec.peak_speed_bps.max(speed_bps);
                rec.active_connections = conns;
                rec.segments = segs;
                rec.eta_secs = match (rec.total_bytes, speed_bps) {
                    (Some(total), bps) if bps > 0 => {
                        Some(total.saturating_sub(current_bytes) / bps)
                    }
                    (Some(total), _) if current_bytes >= total => Some(0),
                    _ => None,
                };
                rec.push_speed_sample(speed_bps);
            }
        }

        self.tick_counter = self.tick_counter.wrapping_add(1);
        if self.tick_counter.is_multiple_of(20) {
            self.persist_state();
        }
        self.publish_snapshot();
    }

    pub(super) fn build_persisted_state(&self) -> PersistedState {
        let mut downloads = self.downloads.clone();
        for rec in &mut downloads {
            if let Some(entry) = self.active.get(&rec.id) {
                rec.downloaded_bytes = entry.transfer.flushed_downloaded_bytes();
                rec.segments = entry.transfer.snapshot_flushed_segments();
            }
        }
        PersistedState {
            next_id: self.next_id,
            config: self.config.clone(),
            queues: self.queues.clone(),
            downloads,
        }
    }

    pub(super) fn persist_state(&self) {
        self.saver.enqueue(self.build_persisted_state());
    }

    pub(super) fn publish_snapshot(&self) {
        let rpc_addr = self.rpc_server.as_ref().map(|r| r.address.as_str());
        let snapshot = Arc::new(build_snapshot(
            &self.downloads,
            &self.config,
            &self.queues,
            rpc_addr,
            &self.update_state,
        ));
        if let Ok(mut guard) = self.shared_snapshot.write() {
            *guard = snapshot.clone();
        }
        (self.on_event)(EngineEvent::Snapshot(snapshot));
    }
}

pub(super) fn build_snapshot(
    downloads: &[DownloadRecord],
    config: &EngineConfig,
    queues: &[DownloadQueue],
    rpc_address: Option<&str>,
    update_state: &UpdateState,
) -> EngineSnapshot {
    let mut total_speed_bps = 0u64;
    let mut active_count = 0usize;
    let mut queued_count = 0usize;
    let mut active_connections = 0u16;

    for rec in downloads {
        if rec.is_active() {
            active_count += 1;
            total_speed_bps = total_speed_bps.saturating_add(rec.speed_bps);
            active_connections = active_connections.saturating_add(rec.active_connections as u16);
        } else if rec.status == DownloadStatus::Queued {
            queued_count += 1;
        }
    }

    EngineSnapshot {
        downloads: downloads.to_vec(),
        config: config.clone(),
        queues: queues.to_vec(),
        total_speed_bps,
        active_count,
        queued_count,
        active_connections,
        memory: read_process_memory(),
        rpc_running: rpc_address.is_some(),
        rpc_address: rpc_address.map(str::to_string),
        update_state: update_state.clone(),
    }
}
