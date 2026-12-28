use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{AddDownloadRequest, DEFAULT_QUEUE_ID, DownloadRecord, EngineConfig, NIGHT_QUEUE_ID};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PostQueueAction {
    #[default]
    None,
    Notify,
    Sleep,
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueSchedule {
    pub enabled: bool,
    pub start_hour: u8,
    pub start_minute: u8,
    pub end_hour: u8,
    pub end_minute: u8,
}

impl Default for QueueSchedule {
    fn default() -> Self {
        Self {
            enabled: false,
            start_hour: 1,
            start_minute: 0,
            end_hour: 7,
            end_minute: 0,
        }
    }
}

impl QueueSchedule {
    pub fn sanitized(mut self) -> Self {
        self.start_hour = self.start_hour.min(23);
        self.start_minute = self.start_minute.min(59);
        self.end_hour = self.end_hour.min(23);
        self.end_minute = self.end_minute.min(59);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadQueue {
    pub id: String,
    pub name: String,
    pub max_concurrent: u8,
    pub schedule: QueueSchedule,
    pub post_action: PostQueueAction,
    pub paused: bool,
}

impl DownloadQueue {
    pub fn sanitized(mut self) -> Self {
        if self.id.trim().is_empty() {
            self.id = String::from(DEFAULT_QUEUE_ID);
        }
        if self.name.trim().is_empty() {
            self.name = self.id.clone();
        }
        self.max_concurrent = self.max_concurrent.clamp(1, 8);
        self.schedule = self.schedule.sanitized();
        self
    }
}

pub fn default_queues() -> Vec<DownloadQueue> {
    vec![
        DownloadQueue {
            id: String::from(DEFAULT_QUEUE_ID),
            name: String::from("Main Queue"),
            max_concurrent: 3,
            schedule: QueueSchedule {
                enabled: false,
                start_hour: 0,
                start_minute: 0,
                end_hour: 23,
                end_minute: 59,
            },
            post_action: PostQueueAction::None,
            paused: false,
        },
        DownloadQueue {
            id: String::from(NIGHT_QUEUE_ID),
            name: String::from("Night Queue"),
            max_concurrent: 2,
            schedule: QueueSchedule {
                enabled: false,
                start_hour: 1,
                start_minute: 0,
                end_hour: 7,
                end_minute: 0,
            },
            post_action: PostQueueAction::None,
            paused: false,
        },
    ]
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessMemory {
    pub working_set_bytes: u64,
    pub private_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate {
        current: String,
    },
    Available {
        version: String,
        release_url: String,
        asset_name: String,
        download_url: String,
        checksums_url: String,
        size_bytes: u64,
        notes: String,
    },
    Downloading {
        version: String,
        downloaded_bytes: u64,
        total_bytes: u64,
    },
    ReadyToInstall {
        version: String,
        installer_path: PathBuf,
        release_url: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct EngineSnapshot {
    pub downloads: Vec<DownloadRecord>,
    pub config: EngineConfig,
    pub queues: Vec<DownloadQueue>,
    pub total_speed_bps: u64,
    pub active_count: usize,
    pub queued_count: usize,
    pub active_connections: u16,
    pub memory: ProcessMemory,
    pub rpc_running: bool,
    pub rpc_address: Option<String>,
    pub update_state: UpdateState,
}

#[derive(Debug, Clone)]
pub struct CaptureConfirmation {
    pub request: AddDownloadRequest,
    pub size_bytes: Option<u64>,
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    Snapshot(Arc<EngineSnapshot>),
    Notice(String),
    Error(String),
    ConfirmCapture(Box<CaptureConfirmation>),
}
