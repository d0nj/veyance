mod actions;
mod keys;
pub mod scenes;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{TextEdit, Tx};
use veyance_core::{
    CaptureConfirmation, DEFAULT_QUEUE_ID, DownloadId, DownloadQueue, DownloadRecord,
    DownloadStatus, EngineConfig, EngineHandle, EngineSnapshot, FileCategory, default_queues,
    filename_from_url, sanitize_filename, validate_download_url,
};

use crate::theme::{MotionMode, ThemeMode};

pub use scenes::SCENES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferFilter {
    All,
    Active,
    Queued,
    Completed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavView {
    Transfers(TransferFilter),
    Queue(String),
    Category(FileCategory),
    Settings,
}

impl NavView {
    pub fn title(&self, queues: &[DownloadQueue]) -> String {
        match self {
            Self::Transfers(TransferFilter::All) => String::from("All Downloads"),
            Self::Transfers(TransferFilter::Active) => String::from("Active"),
            Self::Transfers(TransferFilter::Queued) => String::from("Queued & Paused"),
            Self::Transfers(TransferFilter::Completed) => String::from("Completed"),
            Self::Transfers(TransferFilter::Failed) => String::from("Failed"),
            Self::Queue(id) => queues
                .iter()
                .find(|q| &q.id == id)
                .map(|q| q.name.clone())
                .unwrap_or_else(|| id.clone()),
            Self::Category(FileCategory::Archives) => String::from("Archives"),
            Self::Category(FileCategory::Programs) => String::from("Programs"),
            Self::Category(FileCategory::Media) => String::from("Media"),
            Self::Category(FileCategory::Documents) => String::from("Documents"),
            Self::Category(FileCategory::Other) => String::from("Other Files"),
            Self::Settings => String::from("Settings"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SortOrder {
    #[default]
    Newest,
    Speed,
    Progress,
    Size,
    Name,
}

impl SortOrder {
    pub fn next(self) -> Self {
        match self {
            Self::Newest => Self::Speed,
            Self::Speed => Self::Progress,
            Self::Progress => Self::Size,
            Self::Size => Self::Name,
            Self::Name => Self::Newest,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Newest => "Newest",
            Self::Speed => "Speed",
            Self::Progress => "Progress",
            Self::Size => "Size",
            Self::Name => "Name",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AddTab {
    #[default]
    Single,
    Batch,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NavCounts {
    pub all: usize,
    pub active: usize,
    pub queued: usize,
    pub completed: usize,
    pub failed: usize,
    pub archives: usize,
    pub programs: usize,
    pub media: usize,
    pub documents: usize,
    pub other: usize,
}

pub struct AddUrlForm {
    pub open: bool,
    pub tab: AddTab,
    pub advanced: bool,
    pub url: TextEdit,
    pub batch_pattern: TextEdit,
    pub filename: TextEdit,
    pub save_dir: PathBuf,
    pub queue_id: String,
    pub connections: u8,
    pub speed_limit_mb: TextEdit,
    pub expected_checksum: TextEdit,
    pub mirrors: TextEdit,
    pub custom_header: TextEdit,
    pub error: Option<String>,
}

impl AddUrlForm {
    pub fn new(default_dir: PathBuf, default_connections: u8) -> Self {
        Self {
            open: false,
            tab: AddTab::Single,
            advanced: false,
            url: TextEdit::new(""),
            batch_pattern: TextEdit::new(""),
            filename: TextEdit::new(""),
            save_dir: default_dir,
            queue_id: String::from(DEFAULT_QUEUE_ID),
            connections: default_connections.clamp(1, 16),
            speed_limit_mb: TextEdit::new(""),
            expected_checksum: TextEdit::new(""),
            mirrors: TextEdit::new(""),
            custom_header: TextEdit::new(""),
            error: None,
        }
    }
}

pub struct CaptureDialogState {
    pub url: TextEdit,
    pub filename: TextEdit,
    pub save_dir: PathBuf,
    pub queue_id: String,
    pub connections: u8,
    pub speed_limit_mb: TextEdit,
    pub size_bytes: Option<u64>,
    pub mime_type: Option<String>,
    pub referer: Option<String>,
    pub headers: Vec<(String, String)>,
    pub mirrors: Vec<String>,
    pub expected_checksum: Option<String>,
    pub error: Option<String>,
}

impl CaptureDialogState {
    pub fn from_capture(
        capture: CaptureConfirmation,
        default_dir: PathBuf,
        default_connections: u8,
    ) -> Self {
        let req = capture.request;
        let initial_filename = req
            .filename_override
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                validate_download_url(&req.url)
                    .ok()
                    .and_then(|u| filename_from_url(&u))
            })
            .map(|s| sanitize_filename(&s))
            .unwrap_or_default();
        let save_dir = req.save_dir.unwrap_or(default_dir);
        let queue_id = req
            .queue_id
            .filter(|q| !q.trim().is_empty())
            .unwrap_or_else(|| String::from(DEFAULT_QUEUE_ID));
        let connections = req
            .max_connections
            .unwrap_or(default_connections)
            .clamp(1, 16);
        let speed_text = req
            .speed_limit_bps
            .map(|bps| {
                let mb = bps as f64 / (1024.0 * 1024.0);
                if (mb - mb.round()).abs() < 0.05 {
                    format!("{}", mb.round() as u64)
                } else {
                    format!("{mb:.1}")
                }
            })
            .unwrap_or_default();
        Self {
            url: TextEdit::new(req.url),
            filename: TextEdit::new(initial_filename),
            save_dir,
            queue_id,
            connections,
            speed_limit_mb: TextEdit::new(speed_text),
            size_bytes: capture.size_bytes,
            mime_type: capture.mime_type,
            referer: req.referer,
            headers: req.headers,
            mirrors: req.mirrors,
            expected_checksum: req.expected_checksum,
            error: None,
        }
    }
}

pub struct SettingsForm {
    pub user_agent: TextEdit,
    pub speed_limit_mb: TextEdit,
    pub proxy_url: TextEdit,
    pub proxy_user: TextEdit,
    pub proxy_pass: TextEdit,
}

impl SettingsForm {
    pub fn from_config(config: &EngineConfig) -> Self {
        let speed_text = config
            .global_speed_limit_bps
            .map(|bps| {
                let mb = bps as f64 / (1024.0 * 1024.0);
                if (mb - mb.round()).abs() < 0.05 {
                    format!("{}", mb.round() as u64)
                } else {
                    format!("{mb:.1}")
                }
            })
            .unwrap_or_default();
        Self {
            user_agent: TextEdit::new(config.user_agent.clone()),
            speed_limit_mb: TextEdit::new(speed_text),
            proxy_url: TextEdit::new(config.proxy.url.clone()),
            proxy_user: TextEdit::new(config.proxy.username.clone().unwrap_or_default()),
            proxy_pass: TextEdit::new(config.proxy.password.clone().unwrap_or_default()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ToastNotice {
    pub message: String,
    pub is_error: bool,
    pub expires_at: Instant,
}

pub struct VeyanceApp {
    pub engine: Option<EngineHandle>,
    pub snapshot: Arc<EngineSnapshot>,
    pub startup_error: Option<String>,
    pub tray_available: bool,
    pub nav: NavView,
    pub sort: SortOrder,
    pub sidebar_collapsed: bool,
    pub inspector_open: bool,
    pub selected_id: Option<DownloadId>,
    pub search: TextEdit,
    pub add_form: AddUrlForm,
    pub settings_form: SettingsForm,
    pub inspector_sha_input: TextEdit,
    pub inspector_mirror_input: TextEdit,
    pub inspector_refresh_url_input: TextEdit,
    pub clipboard_detected_url: Option<String>,
    pub last_clipboard_seen: String,
    pub theme_mode: ThemeMode,
    pub motion_mode: MotionMode,
    pub toast: Option<ToastNotice>,
    pub confirm_delete: Option<(DownloadId, bool)>,
    pub capture_dialog: Option<CaptureDialogState>,
    pub pending_captures: VecDeque<CaptureConfirmation>,
    pub(crate) next_preview_id: DownloadId,
}

impl VeyanceApp {
    pub fn new(
        engine: Option<EngineHandle>,
        startup_error: Option<String>,
        tray_available: bool,
    ) -> Self {
        let snapshot = engine
            .as_ref()
            .map(EngineHandle::snapshot)
            .unwrap_or_else(|| {
                Arc::new(EngineSnapshot {
                    config: EngineConfig::default(),
                    queues: default_queues(),
                    memory: veyance_core::read_process_memory(),
                    ..EngineSnapshot::default()
                })
            });
        let selected_id = snapshot.downloads.first().map(|d| d.id);
        let add_form = AddUrlForm::new(
            snapshot.config.default_dir.clone(),
            snapshot.config.default_connections,
        );
        let settings_form = SettingsForm::from_config(&snapshot.config);
        let theme_mode = ThemeMode::parse(&snapshot.config.theme_mode);
        let motion_mode = MotionMode::parse(&snapshot.config.motion_mode);
        let initial_sha = selected_id
            .and_then(|id| snapshot.downloads.iter().find(|r| r.id == id))
            .and_then(|r| r.checksum.expected.clone())
            .unwrap_or_default();

        Self {
            engine,
            snapshot,
            startup_error,
            tray_available,
            nav: NavView::Transfers(TransferFilter::All),
            sort: SortOrder::Newest,
            sidebar_collapsed: false,
            inspector_open: false,
            selected_id,
            search: TextEdit::new(""),
            add_form,
            settings_form,
            inspector_sha_input: TextEdit::new(initial_sha),
            inspector_mirror_input: TextEdit::new(""),
            inspector_refresh_url_input: TextEdit::new(""),
            clipboard_detected_url: None,
            last_clipboard_seen: String::new(),
            theme_mode,
            motion_mode,
            toast: None,
            confirm_delete: None,
            capture_dialog: None,
            pending_captures: VecDeque::new(),
            next_preview_id: 1000,
        }
    }

    pub fn filtered_indices(&self) -> Vec<usize> {
        let query = self.search.text.trim().to_ascii_lowercase();
        let mut indices: Vec<usize> = self
            .snapshot
            .downloads
            .iter()
            .enumerate()
            .filter(|(_, rec)| {
                let nav_ok = match &self.nav {
                    NavView::Transfers(TransferFilter::All) => true,
                    NavView::Transfers(TransferFilter::Active) => rec.is_active(),
                    NavView::Transfers(TransferFilter::Queued) => {
                        matches!(rec.status, DownloadStatus::Queued | DownloadStatus::Paused)
                    }
                    NavView::Transfers(TransferFilter::Completed) => {
                        rec.status == DownloadStatus::Completed
                    }
                    NavView::Transfers(TransferFilter::Failed) => {
                        rec.status == DownloadStatus::Failed
                    }
                    NavView::Queue(qid) => &rec.queue_id == qid,
                    NavView::Category(cat) => rec.category == *cat,
                    NavView::Settings => false,
                };
                if !nav_ok {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                rec.filename.to_ascii_lowercase().contains(&query)
                    || rec.host.to_ascii_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect();

        let downloads = &self.snapshot.downloads;
        match self.sort {
            SortOrder::Newest => {}
            SortOrder::Speed => {
                indices.sort_by(|&a, &b| downloads[b].speed_bps.cmp(&downloads[a].speed_bps));
            }
            SortOrder::Progress => {
                indices.sort_by(|&a, &b| {
                    let pa = downloads[a].progress().unwrap_or(-1.0);
                    let pb = downloads[b].progress().unwrap_or(-1.0);
                    pb.total_cmp(&pa)
                });
            }
            SortOrder::Size => {
                indices.sort_by(|&a, &b| {
                    downloads[b]
                        .total_bytes
                        .unwrap_or(downloads[b].downloaded_bytes)
                        .cmp(
                            &downloads[a]
                                .total_bytes
                                .unwrap_or(downloads[a].downloaded_bytes),
                        )
                });
            }
            SortOrder::Name => {
                indices.sort_by(|&a, &b| {
                    downloads[a]
                        .filename
                        .to_ascii_lowercase()
                        .cmp(&downloads[b].filename.to_ascii_lowercase())
                });
            }
        }
        indices
    }

    pub fn selected_record(&self) -> Option<&DownloadRecord> {
        let id = self.selected_id?;
        self.snapshot.downloads.iter().find(|r| r.id == id)
    }

    pub fn counts(&self) -> NavCounts {
        let mut c = NavCounts {
            all: self.snapshot.downloads.len(),
            ..NavCounts::default()
        };
        for rec in &self.snapshot.downloads {
            if rec.is_active() {
                c.active += 1;
            }
            match rec.status {
                DownloadStatus::Queued | DownloadStatus::Paused => c.queued += 1,
                DownloadStatus::Completed => c.completed += 1,
                DownloadStatus::Failed => c.failed += 1,
                _ => {}
            }
            match rec.category {
                FileCategory::Archives => c.archives += 1,
                FileCategory::Programs => c.programs += 1,
                FileCategory::Media => c.media += 1,
                FileCategory::Documents => c.documents += 1,
                FileCategory::Other => c.other += 1,
            }
        }
        c
    }

    pub fn queue_count(&self, queue_id: &str) -> usize {
        self.snapshot
            .downloads
            .iter()
            .filter(|r| r.queue_id == queue_id)
            .count()
    }

    pub fn sync_inspector_inputs(&mut self) {
        let expected = self
            .selected_record()
            .and_then(|r| r.checksum.expected.clone())
            .unwrap_or_default();
        self.inspector_sha_input = TextEdit::new(expected);
        self.inspector_mirror_input = TextEdit::new("");
        self.inspector_refresh_url_input = TextEdit::new("");
    }

    pub fn select_download(&mut self, id: DownloadId) {
        let changed = self.selected_id != Some(id);
        self.selected_id = Some(id);
        self.confirm_delete = None;
        if changed {
            self.sync_inspector_inputs();
        }
    }

    pub fn open_add_url(&mut self, tab: AddTab, tx: Option<&mut Tx>) {
        if self.nav == NavView::Settings {
            self.nav = NavView::Transfers(TransferFilter::All);
        }
        self.add_form.open = true;
        self.add_form.tab = tab;
        self.add_form.error = None;
        self.add_form.save_dir = self.snapshot.config.default_dir.clone();
        self.add_form.connections = self.snapshot.config.default_connections;
        if let Some(tx) = tx {
            match tab {
                AddTab::Single => tx.focus("add-url-input", false),
                AddTab::Batch => tx.focus("add-batch-input", false),
            }
        }
    }

    pub fn close_add_url(&mut self) {
        self.add_form.open = false;
        self.add_form.advanced = false;
        self.add_form.error = None;
    }

    pub fn show_toast(&mut self, message: impl Into<String>, is_error: bool, tx: Option<&mut Tx>) {
        let duration = Duration::from_secs(4);
        self.toast = Some(ToastNotice {
            message: message.into(),
            is_error,
            expires_at: Instant::now() + duration,
        });
        if let Some(tx) = tx {
            tx.wake_after(duration);
        }
    }
}
