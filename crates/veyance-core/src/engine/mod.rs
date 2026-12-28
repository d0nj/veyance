mod commands;
mod http;
mod scheduler;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use futures_util::future::join_all;
use reqwest::Client;
use tokio::runtime::{Builder as RuntimeBuilder, Runtime};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Interval, MissedTickBehavior};

use crate::filename::PathRegistry;
use crate::limiter::RateLimiter;
use crate::model::{
    AddDownloadRequest, DownloadId, DownloadQueue, DownloadRecord, DownloadStatus, EngineConfig,
    EngineEvent, EngineSnapshot, UpdateState,
};
use crate::rpc::{RpcCommand, RpcServerHandle, start_rpc_server};
use crate::store::{PersistedState, StateSaver, StateStore, default_state_path};
use crate::worker::{ActiveTransfer, TransferUpdate};

use http::build_http_client;
use scheduler::build_snapshot;

pub(super) enum Command {
    AddDownload(AddDownloadRequest),
    AddUrlsBulk {
        urls: Vec<String>,
        save_dir: Option<PathBuf>,
        queue_id: Option<String>,
    },
    Pause(DownloadId),
    Resume(DownloadId),
    Retry(DownloadId),
    RetryAllFailed,
    Restart(DownloadId),
    Remove {
        id: DownloadId,
        delete_file: bool,
    },
    PauseAll,
    ResumeAll,
    ClearCompleted,
    VerifyChecksum {
        id: DownloadId,
        expected: Option<String>,
    },
    AddMirror {
        id: DownloadId,
        url: String,
    },
    RemoveMirror {
        id: DownloadId,
        url: String,
    },
    RefreshUrl {
        id: DownloadId,
        new_url: String,
        headers: Option<Vec<(String, String)>>,
    },
    UpdateQueue(DownloadQueue),
    MoveToQueue {
        id: DownloadId,
        queue_id: String,
    },
    MovePriority {
        id: DownloadId,
        delta: i32,
    },
    SetDownloadSpeedLimit {
        id: DownloadId,
        bps: Option<u64>,
    },
    ExportUrls(PathBuf),
    UpdateConfig(EngineConfig),
    SetSpeedLimit(Option<u64>),
    CheckForUpdates {
        silent: bool,
    },
    DownloadUpdate,
    DismissUpdate,
    Shutdown(oneshot::Sender<()>),
}

pub(super) enum InternalEvent {
    Transfer(TransferUpdate),
    VerifyDone {
        id: DownloadId,
        algorithm: String,
        expected: Option<String>,
        result: Result<String, String>,
    },
    UpdateStateChanged {
        state: UpdateState,
        silent: bool,
    },
}

pub(super) struct ActiveEntry {
    pub(super) transfer: Arc<ActiveTransfer>,
    pub(super) samples: VecDeque<(Instant, u64)>,
    pub(super) ema_speed_bps: f64,
    pub(super) displayed_eta_secs: Option<u64>,
    pub(super) last_display_update: Instant,
    pub(super) has_displayed_speed: bool,
    pub(super) join: tokio::task::JoinHandle<()>,
}

struct EngineRuntime {
    _runtime: Runtime,
    cmd_tx: mpsc::UnboundedSender<Command>,
    snapshot: Arc<RwLock<Arc<EngineSnapshot>>>,
}

#[derive(Clone)]
pub struct EngineHandle {
    inner: Arc<EngineRuntime>,
}

impl EngineHandle {
    pub fn start(
        state_path: Option<PathBuf>,
        on_event: Arc<dyn Fn(EngineEvent) + Send + Sync>,
    ) -> Result<Self, String> {
        let worker_threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(2);

        let runtime = RuntimeBuilder::new_multi_thread()
            .worker_threads(worker_threads)
            .thread_stack_size(512 * 1024)
            .max_blocking_threads(16)
            .thread_name("veyance-worker")
            .enable_all()
            .build()
            .map_err(|e| format!("Failed to start runtime: {e}"))?;

        let store = StateStore::new(state_path.unwrap_or_else(default_state_path));
        let (persisted, load_warning) = store.load();

        let initial_snapshot = Arc::new(build_snapshot(
            &persisted.downloads,
            &persisted.config,
            &persisted.queues,
            None,
            &UpdateState::Idle,
        ));
        let shared_snapshot = Arc::new(RwLock::new(initial_snapshot));
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();

        let snap_for_coord = shared_snapshot.clone();
        runtime.spawn(async move {
            let mut coord = Coordinator::new(persisted, store, snap_for_coord, on_event.clone());
            if let Some(warn) = load_warning {
                (on_event)(EngineEvent::Error(warn));
            }
            coord.sync_rpc_server().await;
            coord.publish_snapshot();
            coord.schedule_queued();
            coord.maybe_spawn_startup_update_check();
            coord.run(cmd_rx).await;
        });

        Ok(Self {
            inner: Arc::new(EngineRuntime {
                _runtime: runtime,
                cmd_tx,
                snapshot: shared_snapshot,
            }),
        })
    }

    pub fn add_download(&self, req: AddDownloadRequest) {
        let _ = self.inner.cmd_tx.send(Command::AddDownload(req));
    }

    pub fn add_urls_bulk(
        &self,
        urls: Vec<String>,
        save_dir: Option<PathBuf>,
        queue_id: Option<String>,
    ) {
        let _ = self.inner.cmd_tx.send(Command::AddUrlsBulk {
            urls,
            save_dir,
            queue_id,
        });
    }

    pub fn pause(&self, id: DownloadId) {
        let _ = self.inner.cmd_tx.send(Command::Pause(id));
    }

    pub fn resume(&self, id: DownloadId) {
        let _ = self.inner.cmd_tx.send(Command::Resume(id));
    }

    pub fn retry(&self, id: DownloadId) {
        let _ = self.inner.cmd_tx.send(Command::Retry(id));
    }

    pub fn retry_all_failed(&self) {
        let _ = self.inner.cmd_tx.send(Command::RetryAllFailed);
    }

    pub fn restart(&self, id: DownloadId) {
        let _ = self.inner.cmd_tx.send(Command::Restart(id));
    }

    pub fn remove(&self, id: DownloadId, delete_file: bool) {
        let _ = self.inner.cmd_tx.send(Command::Remove { id, delete_file });
    }

    pub fn pause_all(&self) {
        let _ = self.inner.cmd_tx.send(Command::PauseAll);
    }

    pub fn resume_all(&self) {
        let _ = self.inner.cmd_tx.send(Command::ResumeAll);
    }

    pub fn clear_completed(&self) {
        let _ = self.inner.cmd_tx.send(Command::ClearCompleted);
    }

    pub fn verify_checksum(&self, id: DownloadId, expected: Option<String>) {
        let _ = self
            .inner
            .cmd_tx
            .send(Command::VerifyChecksum { id, expected });
    }

    pub fn add_mirror(&self, id: DownloadId, url: String) {
        let _ = self.inner.cmd_tx.send(Command::AddMirror { id, url });
    }

    pub fn remove_mirror(&self, id: DownloadId, url: String) {
        let _ = self.inner.cmd_tx.send(Command::RemoveMirror { id, url });
    }

    pub fn refresh_url(
        &self,
        id: DownloadId,
        new_url: String,
        headers: Option<Vec<(String, String)>>,
    ) {
        let _ = self.inner.cmd_tx.send(Command::RefreshUrl {
            id,
            new_url,
            headers,
        });
    }

    pub fn update_queue(&self, queue: DownloadQueue) {
        let _ = self.inner.cmd_tx.send(Command::UpdateQueue(queue));
    }

    pub fn move_to_queue(&self, id: DownloadId, queue_id: String) {
        let _ = self
            .inner
            .cmd_tx
            .send(Command::MoveToQueue { id, queue_id });
    }

    pub fn move_priority(&self, id: DownloadId, delta: i32) {
        let _ = self.inner.cmd_tx.send(Command::MovePriority { id, delta });
    }

    pub fn set_download_speed_limit(&self, id: DownloadId, bps: Option<u64>) {
        let _ = self
            .inner
            .cmd_tx
            .send(Command::SetDownloadSpeedLimit { id, bps });
    }

    pub fn export_urls(&self, path: PathBuf) {
        let _ = self.inner.cmd_tx.send(Command::ExportUrls(path));
    }

    pub fn update_config(&self, config: EngineConfig) {
        let _ = self.inner.cmd_tx.send(Command::UpdateConfig(config));
    }

    pub fn set_speed_limit(&self, bps: Option<u64>) {
        let _ = self.inner.cmd_tx.send(Command::SetSpeedLimit(bps));
    }

    pub fn check_for_updates(&self) {
        let _ = self
            .inner
            .cmd_tx
            .send(Command::CheckForUpdates { silent: false });
    }

    pub fn download_update(&self) {
        let _ = self.inner.cmd_tx.send(Command::DownloadUpdate);
    }

    pub fn dismiss_update(&self) {
        let _ = self.inner.cmd_tx.send(Command::DismissUpdate);
    }

    pub fn install_update_and_shutdown(&self) -> Result<(), String> {
        let snap = self.snapshot();
        let installer_path = match &snap.update_state {
            UpdateState::ReadyToInstall { installer_path, .. } => installer_path.clone(),
            _ => return Err(String::from("No verified update ready to install")),
        };
        self.shutdown();
        crate::updater::spawn_installer(&installer_path)
    }

    pub fn snapshot(&self) -> Arc<EngineSnapshot> {
        match self.inner.snapshot.read() {
            Ok(g) => g.clone(),
            Err(p) => p.into_inner().clone(),
        }
    }

    pub fn shutdown(&self) {
        let (tx, rx) = oneshot::channel();
        if self.inner.cmd_tx.send(Command::Shutdown(tx)).is_ok() {
            self.inner._runtime.block_on(async {
                let _ = tokio::time::timeout(Duration::from_secs(5), rx).await;
            });
        }
    }
}

pub(super) struct Coordinator {
    pub(super) next_id: DownloadId,
    pub(super) config: EngineConfig,
    pub(super) queues: Vec<DownloadQueue>,
    pub(super) downloads: Vec<DownloadRecord>,
    pub(super) saver: StateSaver,
    pub(super) limiter: Arc<RateLimiter>,
    pub(super) client: Client,
    pub(super) path_registry: PathRegistry,
    pub(super) active: HashMap<DownloadId, ActiveEntry>,
    pub(super) pending_remove: HashMap<DownloadId, bool>,
    pub(super) pending_restart: HashMap<DownloadId, ()>,
    pub(super) pending_resume: HashSet<DownloadId>,
    pub(super) schedule_suspended: HashSet<DownloadId>,
    pub(super) queues_that_ran: HashSet<String>,
    pub(super) shutdown_tx: watch::Sender<bool>,
    pub(super) shared_snapshot: Arc<RwLock<Arc<EngineSnapshot>>>,
    pub(super) on_event: Arc<dyn Fn(EngineEvent) + Send + Sync>,
    pub(super) internal_tx: mpsc::UnboundedSender<InternalEvent>,
    pub(super) internal_rx: mpsc::UnboundedReceiver<InternalEvent>,
    pub(super) rpc_cmd_tx: mpsc::UnboundedSender<RpcCommand>,
    pub(super) rpc_cmd_rx: mpsc::UnboundedReceiver<RpcCommand>,
    pub(super) rpc_server: Option<RpcServerHandle>,
    pub(super) update_state: UpdateState,
    pub(super) updates_dir: PathBuf,
    pub(super) tick_counter: u32,
}

impl Coordinator {
    fn new(
        persisted: PersistedState,
        store: StateStore,
        shared_snapshot: Arc<RwLock<Arc<EngineSnapshot>>>,
        on_event: Arc<dyn Fn(EngineEvent) + Send + Sync>,
    ) -> Self {
        let config = persisted.config.sanitized();
        let limiter = Arc::new(RateLimiter::new(config.global_speed_limit_bps));
        let (client, client_err) = build_http_client(&config.user_agent, &config.proxy);
        if let Some(err) = client_err {
            (on_event)(EngineEvent::Error(err));
        }
        let (internal_tx, internal_rx) = mpsc::unbounded_channel();
        let (rpc_cmd_tx, rpc_cmd_rx) = mpsc::unbounded_channel();
        let (shutdown_tx, _) = watch::channel(false);

        let path_registry = PathRegistry::new();
        for rec in &persisted.downloads {
            if rec.status != DownloadStatus::Completed {
                path_registry.reserve_pair(&rec.final_path, &rec.part_path);
            }
        }

        let updates_dir = store
            .path()
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("updates");

        let err_cb = on_event.clone();
        let saver = StateSaver::start(
            store,
            Arc::new(move |msg| (err_cb)(EngineEvent::Error(msg))),
        );

        Self {
            next_id: persisted.next_id,
            config,
            queues: persisted.queues,
            downloads: persisted.downloads,
            saver,
            limiter,
            client,
            path_registry,
            active: HashMap::new(),
            pending_remove: HashMap::new(),
            pending_restart: HashMap::new(),
            pending_resume: HashSet::new(),
            schedule_suspended: HashSet::new(),
            queues_that_ran: HashSet::new(),
            shutdown_tx,
            shared_snapshot,
            on_event,
            internal_tx,
            internal_rx,
            rpc_cmd_tx,
            rpc_cmd_rx,
            rpc_server: None,
            update_state: UpdateState::Idle,
            updates_dir,
            tick_counter: 0,
        }
    }

    fn maybe_spawn_startup_update_check(&self) {
        if !self.config.auto_check_updates {
            return;
        }
        let client = self.client.clone();
        let tx = self.internal_tx.clone();
        let mut shutdown_rx = self.shutdown_tx.subscribe();
        tokio::spawn(async move {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(3)) => {}
                _ = shutdown_rx.changed() => return,
            }
            if *shutdown_rx.borrow() {
                return;
            }
            if let Ok(state) = crate::updater::check_latest_release(&client).await {
                let _ = tx.send(InternalEvent::UpdateStateChanged {
                    state,
                    silent: true,
                });
            }
        });
    }

    async fn run(&mut self, mut cmd_rx: mpsc::UnboundedReceiver<Command>) {
        let mut telemetry_interval: Interval = tokio::time::interval(Duration::from_millis(100));
        telemetry_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

        let mut schedule_interval: Interval = tokio::time::interval(Duration::from_secs(15));
        schedule_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

        loop {
            let has_active = !self.active.is_empty();
            let has_schedules = self.queues.iter().any(|q| q.schedule.enabled);

            tokio::select! {
                cmd = cmd_rx.recv() => {
                    let Some(cmd) = cmd else {
                        self.graceful_shutdown().await;
                        break;
                    };
                    if let Command::Shutdown(done_tx) = cmd {
                        self.graceful_shutdown().await;
                        let _ = done_tx.send(());
                        break;
                    }
                    self.handle_command(cmd).await;
                }
                rpc_cmd = self.rpc_cmd_rx.recv() => {
                    if let Some(rc) = rpc_cmd {
                        match rc {
                            RpcCommand::AddDownload(req) => self.handle_command(Command::AddDownload(*req)).await,
                            RpcCommand::ConfirmCapture(capture) => {
                                (self.on_event)(EngineEvent::ConfirmCapture(capture));
                            }
                            RpcCommand::Pause(id) => self.handle_command(Command::Pause(id)).await,
                            RpcCommand::Resume(id) => self.handle_command(Command::Resume(id)).await,
                            RpcCommand::Retry(id) => self.handle_command(Command::Retry(id)).await,
                            RpcCommand::PauseAll => self.handle_command(Command::PauseAll).await,
                            RpcCommand::ResumeAll => self.handle_command(Command::ResumeAll).await,
                        }
                    }
                }
                ev = self.internal_rx.recv() => {
                    if let Some(ev) = ev {
                        self.handle_internal(ev);
                    }
                }
                _ = async {
                    if has_active {
                        telemetry_interval.tick().await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => {
                    self.on_telemetry_tick();
                }
                _ = async {
                    if has_schedules {
                        schedule_interval.tick().await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => {
                    self.evaluate_schedules();
                }
            }
        }
    }

    async fn graceful_shutdown(&mut self) {
        let _ = self.shutdown_tx.send(true);
        if let Some(rpc) = self.rpc_server.take() {
            rpc.stop();
        }

        for entry in self.active.values() {
            entry.transfer.cancel();
        }

        while let Ok(ev) = self.internal_rx.try_recv() {
            self.handle_internal(ev);
        }

        let entries: Vec<(DownloadId, ActiveEntry)> = self.active.drain().collect();
        let transfers: Vec<(DownloadId, Arc<ActiveTransfer>)> = entries
            .iter()
            .map(|(id, e)| (*id, e.transfer.clone()))
            .collect();
        let joins: Vec<tokio::task::JoinHandle<()>> =
            entries.into_iter().map(|(_, e)| e.join).collect();

        let _ = tokio::time::timeout(Duration::from_secs(3), join_all(joins)).await;

        while let Ok(ev) = self.internal_rx.try_recv() {
            self.handle_internal(ev);
        }

        for (id, transfer) in transfers {
            if let Some(rec) = self.downloads.iter_mut().find(|d| d.id == id)
                && rec.is_active()
            {
                rec.downloaded_bytes = transfer.flushed_downloaded_bytes();
                rec.segments = transfer.snapshot_flushed_segments();
                rec.speed_bps = 0;
                rec.eta_secs = None;
                rec.active_connections = 0;
                rec.status = DownloadStatus::Paused;
            }
        }

        let final_state = self.build_persisted_state();
        if let Err(e) = self.saver.flush_and_stop(final_state) {
            (self.on_event)(EngineEvent::Error(format!(
                "Failed to save state on exit: {e}"
            )));
        }
        self.publish_snapshot();
    }

    pub(super) async fn sync_rpc_server(&mut self) {
        if !self.config.rpc_enabled {
            if let Some(rpc) = self.rpc_server.take() {
                rpc.stop();
            }
            return;
        }

        if let Some(ref rpc) = self.rpc_server
            && rpc.port == self.config.rpc_port
        {
            return;
        }

        if let Some(old) = self.rpc_server.take() {
            old.stop();
        }

        match start_rpc_server(
            self.config.rpc_port,
            self.config.rpc_token.clone(),
            self.shared_snapshot.clone(),
            self.rpc_cmd_tx.clone(),
        )
        .await
        {
            Ok(handle) => {
                (self.on_event)(EngineEvent::Notice(format!(
                    "Browser RPC listening on http://{}",
                    handle.address
                )));
                self.rpc_server = Some(handle);
            }
            Err(err) => {
                self.config.rpc_enabled = false;
                (self.on_event)(EngineEvent::Error(err));
            }
        }
    }

    pub(super) fn find_record_mut(&mut self, id: DownloadId) -> Option<&mut DownloadRecord> {
        self.downloads.iter_mut().find(|d| d.id == id)
    }
}
