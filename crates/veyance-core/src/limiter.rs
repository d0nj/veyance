use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::{Notify, watch};

struct BucketState {
    tokens: f64,
    last_refill: Instant,
}

pub struct RateLimiter {
    limit_bps: AtomicU64,
    bucket: Mutex<BucketState>,
    notify: Notify,
}

impl RateLimiter {
    pub fn new(limit_bps: Option<u64>) -> Self {
        Self {
            limit_bps: AtomicU64::new(limit_bps.unwrap_or(0)),
            bucket: Mutex::new(BucketState {
                tokens: 0.0,
                last_refill: Instant::now(),
            }),
            notify: Notify::new(),
        }
    }

    pub fn set_limit(&self, limit_bps: Option<u64>) {
        let raw = limit_bps.unwrap_or(0);
        self.limit_bps.store(raw, Ordering::Relaxed);
        if let Ok(mut guard) = self.bucket.lock() {
            guard.tokens = 0.0;
            guard.last_refill = Instant::now();
        }
        self.notify.notify_waiters();
    }

    pub fn limit(&self) -> Option<u64> {
        let raw = self.limit_bps.load(Ordering::Relaxed);
        if raw == 0 { None } else { Some(raw) }
    }

    pub fn chunk_slice_bytes(&self, default_max: usize) -> usize {
        let limit = self.limit_bps.load(Ordering::Relaxed);
        if limit == 0 {
            return default_max;
        }
        (limit / 10).clamp(1024, default_max as u64) as usize
    }

    pub async fn acquire(&self, bytes: u64, cancel_rx: &mut watch::Receiver<bool>) -> bool {
        if bytes == 0 {
            return !*cancel_rx.borrow();
        }
        let mut remaining = bytes;
        while remaining > 0 {
            if *cancel_rx.borrow() {
                return false;
            }
            let limit = self.limit_bps.load(Ordering::Relaxed);
            if limit == 0 {
                return true;
            }

            let sleep_duration = {
                let mut guard = match self.bucket.lock() {
                    Ok(g) => g,
                    Err(poisoned) => poisoned.into_inner(),
                };
                let now = Instant::now();
                let elapsed = now
                    .saturating_duration_since(guard.last_refill)
                    .as_secs_f64();
                guard.last_refill = now;

                let rate = limit as f64;
                let max_burst = (rate * 0.2).clamp(4096.0, 262_144.0);
                guard.tokens = (guard.tokens + elapsed * rate).min(max_burst);

                let needed = remaining as f64;
                if guard.tokens >= needed {
                    guard.tokens -= needed;
                    remaining = 0;
                    None
                } else {
                    if guard.tokens >= 1.0 {
                        let taken = guard.tokens.floor() as u64;
                        guard.tokens -= taken as f64;
                        remaining = remaining.saturating_sub(taken);
                    }
                    let wait_secs = (remaining as f64 / rate).clamp(0.002, 1.0);
                    Some(Duration::from_secs_f64(wait_secs))
                }
            };

            if let Some(dur) = sleep_duration {
                tokio::select! {
                    _ = tokio::time::sleep(dur) => {}
                    _ = self.notify.notified() => {}
                    _ = wait_cancelled(cancel_rx) => return false,
                }
            }
        }
        !*cancel_rx.borrow()
    }
}

async fn wait_cancelled(rx: &mut watch::Receiver<bool>) {
    if *rx.borrow() {
        return;
    }
    while rx.changed().await.is_ok() {
        if *rx.borrow() {
            return;
        }
    }
}
