use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{DEFAULT_QUEUE_ID, DownloadId, SPEED_HISTORY_LEN};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadStatus {
    Queued,
    Probing,
    Downloading,
    Paused,
    Verifying,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileCategory {
    Archives,
    Programs,
    Media,
    Documents,
    Other,
}

impl FileCategory {
    pub fn folder_name(self) -> &'static str {
        match self {
            Self::Archives => "Archives",
            Self::Programs => "Programs",
            Self::Media => "Media",
            Self::Documents => "Documents",
            Self::Other => "Other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SegmentStatus {
    Pending,
    Active,
    Completed,
    Retrying,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentProgress {
    pub id: u8,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub status: SegmentStatus,
    #[serde(default)]
    pub mirror_idx: u8,
}

impl SegmentProgress {
    pub fn len(&self) -> u64 {
        if self.end >= self.start {
            self.end.saturating_sub(self.start).saturating_add(1)
        } else {
            0
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn remaining(&self) -> u64 {
        self.len().saturating_sub(self.downloaded)
    }

    pub fn is_complete(&self) -> bool {
        self.downloaded >= self.len()
    }
}

fn default_sha256_alg() -> String {
    String::from("SHA-256")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChecksumState {
    #[serde(default = "default_sha256_alg")]
    pub algorithm: String,
    #[serde(default, alias = "expected_sha256")]
    pub expected: Option<String>,
    #[serde(default, alias = "computed_sha256")]
    pub computed: Option<String>,
    #[serde(default)]
    pub verified: Option<bool>,
}

impl Default for ChecksumState {
    fn default() -> Self {
        Self {
            algorithm: default_sha256_alg(),
            expected: None,
            computed: None,
            verified: None,
        }
    }
}

impl ChecksumState {
    pub fn detect_algorithm(expected: Option<&str>) -> &'static str {
        match expected.map(str::trim) {
            Some(hex) if hex.len() == 128 && hex.bytes().all(|b| b.is_ascii_hexdigit()) => {
                "SHA-512"
            }
            _ => "SHA-256",
        }
    }
}

fn default_speed_history() -> [u32; SPEED_HISTORY_LEN] {
    [0; SPEED_HISTORY_LEN]
}

fn default_queue_id() -> String {
    String::from(DEFAULT_QUEUE_ID)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadRecord {
    pub id: DownloadId,
    pub url: String,
    pub final_url: Option<String>,
    pub host: String,
    pub filename: String,
    pub save_dir: PathBuf,
    pub part_path: PathBuf,
    pub final_path: PathBuf,
    pub category: FileCategory,
    pub status: DownloadStatus,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub speed_bps: u64,
    pub peak_speed_bps: u64,
    pub eta_secs: Option<u64>,
    pub active_connections: u8,
    pub max_connections: u8,
    pub supports_range: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub content_type: Option<String>,
    pub segments: Vec<SegmentProgress>,
    #[serde(skip, default = "default_speed_history")]
    pub speed_history_kib: [u32; SPEED_HISTORY_LEN],
    #[serde(skip)]
    pub speed_history_len: u8,
    pub error: Option<String>,
    #[serde(default)]
    pub checksum: ChecksumState,
    pub created_at_ms: u64,
    pub completed_at_ms: Option<u64>,
    #[serde(default = "default_queue_id")]
    pub queue_id: String,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub speed_limit_bps: Option<u64>,
    #[serde(default)]
    pub mirrors: Vec<String>,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
}

impl DownloadRecord {
    pub fn progress(&self) -> Option<f32> {
        let total = self.total_bytes?;
        if total == 0 {
            return Some(1.0);
        }
        Some((self.downloaded_bytes as f64 / total as f64).clamp(0.0, 1.0) as f32)
    }

    pub fn push_speed_sample(&mut self, bps: u64) {
        let kib = (bps / 1024).min(u32::MAX as u64) as u32;
        let len = self.speed_history_len as usize;
        if len < SPEED_HISTORY_LEN {
            self.speed_history_kib[len] = kib;
            self.speed_history_len = (len + 1) as u8;
        } else {
            self.speed_history_kib.copy_within(1.., 0);
            self.speed_history_kib[SPEED_HISTORY_LEN - 1] = kib;
        }
    }

    pub fn speed_samples(&self) -> &[u32] {
        let len = (self.speed_history_len as usize).min(SPEED_HISTORY_LEN);
        &self.speed_history_kib[..len]
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self.status,
            DownloadStatus::Probing | DownloadStatus::Downloading | DownloadStatus::Verifying
        )
    }
}

#[derive(Debug, Clone)]
pub struct AddDownloadRequest {
    pub url: String,
    pub save_dir: Option<PathBuf>,
    pub filename_override: Option<String>,
    pub max_connections: Option<u8>,
    pub expected_checksum: Option<String>,
    pub start_immediately: bool,
    pub queue_id: Option<String>,
    pub speed_limit_bps: Option<u64>,
    pub mirrors: Vec<String>,
    pub referer: Option<String>,
    pub headers: Vec<(String, String)>,
}

impl AddDownloadRequest {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            save_dir: None,
            filename_override: None,
            max_connections: None,
            expected_checksum: None,
            start_immediately: true,
            queue_id: None,
            speed_limit_bps: None,
            mirrors: Vec::new(),
            referer: None,
            headers: Vec::new(),
        }
    }
}
