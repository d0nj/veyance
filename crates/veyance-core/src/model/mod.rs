pub mod config;
pub mod download;
pub mod queue;

use std::time::{SystemTime, UNIX_EPOCH};

pub use config::{
    EngineConfig, ProxyConfig, ProxyMode, default_downloads_dir, generate_rpc_token,
    redact_header_value,
};
pub use download::{
    AddDownloadRequest, ChecksumState, DownloadRecord, DownloadStatus, FileCategory,
    SegmentProgress, SegmentStatus,
};
pub use queue::{
    CaptureConfirmation, DownloadQueue, EngineEvent, EngineSnapshot, PostQueueAction,
    ProcessMemory, QueueSchedule, UpdateState, default_queues,
};

pub type DownloadId = u64;

pub const SPEED_HISTORY_LEN: usize = 40;
pub const DEFAULT_QUEUE_ID: &str = "main";
pub const NIGHT_QUEUE_ID: &str = "night";
pub const MAX_BULK_URLS: usize = 500;
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO: &str = match option_env!("VEYANCE_GITHUB_REPO") {
    Some(r) => r,
    None => "d0nj/veyance",
};

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
