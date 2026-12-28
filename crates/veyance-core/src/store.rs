use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::model::{
    DEFAULT_QUEUE_ID, DownloadId, DownloadQueue, DownloadRecord, DownloadStatus, EngineConfig,
    SegmentStatus, default_queues, now_unix_ms,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedState {
    pub next_id: DownloadId,
    pub config: EngineConfig,
    #[serde(default = "default_queues")]
    pub queues: Vec<DownloadQueue>,
    pub downloads: Vec<DownloadRecord>,
}

impl Default for PersistedState {
    fn default() -> Self {
        Self {
            next_id: 1,
            config: EngineConfig::default().sanitized(),
            queues: default_queues(),
            downloads: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub struct StateStore {
    path: PathBuf,
}

impl StateStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> (PersistedState, Option<String>) {
        let mut warning: Option<String> = None;

        let loaded = if self.path.exists() {
            match self.read_and_parse(&self.path) {
                Ok(state) => Some(state),
                Err(err) => {
                    let corrupt_path = self.corrupt_backup_path();
                    let _ = std::fs::rename(&self.path, &corrupt_path);
                    let tmp_path = self.tmp_path();
                    if tmp_path.exists()
                        && let Ok(recovered) = self.read_and_parse(&tmp_path)
                    {
                        warning = Some(format!(
                            "State file was corrupt ({err}); recovered from temporary backup"
                        ));
                        Some(recovered)
                    } else {
                        warning = Some(format!(
                            "State file was corrupt ({err}); backed up to {}",
                            corrupt_path.display()
                        ));
                        None
                    }
                }
            }
        } else {
            None
        };

        let mut state = loaded.unwrap_or_default();
        normalize_loaded_state(&mut state);
        (state, warning)
    }

    fn read_and_parse(&self, path: &Path) -> Result<PersistedState, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str::<PersistedState>(&raw).map_err(|e| e.to_string())
    }

    fn tmp_path(&self) -> PathBuf {
        let mut tmp_os = self.path.as_os_str().to_os_string();
        tmp_os.push(".tmp");
        PathBuf::from(tmp_os)
    }

    fn corrupt_backup_path(&self) -> PathBuf {
        let mut os = self.path.as_os_str().to_os_string();
        os.push(format!(".corrupt.{}", now_unix_ms()));
        PathBuf::from(os)
    }

    pub fn save(&self, state: &PersistedState) -> io::Result<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }

        let tmp_path = self.tmp_path();
        let payload = serde_json::to_vec_pretty(state).map_err(io::Error::other)?;
        {
            let mut file: File = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp_path)?;
            file.write_all(&payload)?;
            file.sync_all()?;
        }

        atomic_replace_file(&tmp_path, &self.path)
    }
}

fn normalize_loaded_state(state: &mut PersistedState) {
    state.config = state.config.clone().sanitized();
    if state.queues.is_empty() {
        state.queues = default_queues();
    } else {
        for q in &mut state.queues {
            *q = q.clone().sanitized();
        }
        if !state.queues.iter().any(|q| q.id == DEFAULT_QUEUE_ID) {
            state.queues.insert(0, default_queues().remove(0));
        }
    }

    let auto_resume = state.config.auto_resume_on_start;
    let mut max_id = 0u64;

    for record in &mut state.downloads {
        max_id = max_id.max(record.id);
        record.speed_bps = 0;
        record.eta_secs = None;
        record.active_connections = 0;

        if record.queue_id.trim().is_empty()
            || !state.queues.iter().any(|q| q.id == record.queue_id)
        {
            record.queue_id = String::from(DEFAULT_QUEUE_ID);
        }

        if matches!(
            record.status,
            DownloadStatus::Downloading | DownloadStatus::Probing | DownloadStatus::Verifying
        ) {
            record.status = if auto_resume {
                DownloadStatus::Queued
            } else {
                DownloadStatus::Paused
            };
        }

        for seg in &mut record.segments {
            if matches!(seg.status, SegmentStatus::Active | SegmentStatus::Retrying) {
                seg.status = SegmentStatus::Pending;
            }
        }
    }

    if state.next_id <= max_id {
        state.next_id = max_id + 1;
    }
}

#[cfg(windows)]
pub(crate) fn atomic_replace_file(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };

    let src_wide: Vec<u16> = src
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let dst_wide: Vec<u16> = dst
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let flags = MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH;
    for attempt in 0..5u32 {
        let ok = unsafe { MoveFileExW(src_wide.as_ptr(), dst_wide.as_ptr(), flags) };
        if ok != 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        let code = err.raw_os_error().unwrap_or(0) as u32;
        if (code == ERROR_SHARING_VIOLATION || code == ERROR_ACCESS_DENIED) && attempt < 4 {
            std::thread::sleep(Duration::from_millis(40));
            continue;
        }
        return Err(err);
    }
    Err(io::Error::other("failed to replace state file"))
}

#[cfg(not(windows))]
pub(crate) fn atomic_replace_file(src: &Path, dst: &Path) -> io::Result<()> {
    std::fs::rename(src, dst)
}

struct SaverShared {
    pending: Option<PersistedState>,
    shutdown: bool,
}

pub struct StateSaver {
    shared: Arc<(Mutex<SaverShared>, Condvar)>,
    store: StateStore,
    thread: Option<JoinHandle<()>>,
}

impl StateSaver {
    pub fn start(store: StateStore, on_error: Arc<dyn Fn(String) + Send + Sync>) -> Self {
        let shared = Arc::new((
            Mutex::new(SaverShared {
                pending: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let bg_shared = shared.clone();
        let bg_store = store.clone();

        let thread = std::thread::Builder::new()
            .name(String::from("veyance-state-saver"))
            .stack_size(256 * 1024)
            .spawn(move || {
                let (lock, cv) = &*bg_shared;
                loop {
                    let next = {
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(p) => p.into_inner(),
                        };
                        while guard.pending.is_none() && !guard.shutdown {
                            guard = match cv.wait(guard) {
                                Ok(g) => g,
                                Err(p) => p.into_inner(),
                            };
                        }
                        if let Some(state) = guard.pending.take() {
                            Some(state)
                        } else if guard.shutdown {
                            break;
                        } else {
                            None
                        }
                    };

                    if let Some(state) = next
                        && let Err(e) = bg_store.save(&state)
                    {
                        on_error(format!("Failed to save state: {e}"));
                    }
                }
            })
            .ok();

        Self {
            shared,
            store,
            thread,
        }
    }

    pub fn enqueue(&self, state: PersistedState) {
        let (lock, cv) = &*self.shared;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        guard.pending = Some(state);
        cv.notify_one();
    }

    pub fn flush_and_stop(&mut self, final_state: PersistedState) -> io::Result<()> {
        {
            let (lock, cv) = &*self.shared;
            let mut guard = match lock.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            guard.pending = None;
            guard.shutdown = true;
            cv.notify_all();
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        self.store.save(&final_state)
    }
}

pub fn default_state_path() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.is_empty()
        {
            return PathBuf::from(local).join("veyance").join("state.json");
        }
        if let Ok(roaming) = std::env::var("APPDATA")
            && !roaming.is_empty()
        {
            return PathBuf::from(roaming).join("veyance").join("state.json");
        }
    }

    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
            && !xdg.is_empty()
        {
            return PathBuf::from(xdg).join("veyance").join("state.json");
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.is_empty()
        {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("veyance")
                .join("state.json");
        }
    }

    PathBuf::from(".veyance").join("state.json")
}
