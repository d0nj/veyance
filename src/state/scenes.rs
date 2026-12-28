use std::sync::Arc;

use rune::TextEdit;
use veyance_core::{
    APP_VERSION, AddDownloadRequest, CaptureConfirmation, ChecksumState, DEFAULT_QUEUE_ID,
    DownloadRecord, DownloadStatus, EngineConfig, EngineSnapshot, FileCategory, NIGHT_QUEUE_ID,
    PostQueueAction, ProcessMemory, QueueSchedule, SPEED_HISTORY_LEN, SegmentProgress,
    SegmentStatus, UpdateState, default_downloads_dir, default_queues,
};

use crate::state::{AddTab, NavView, SettingsForm, TransferFilter, VeyanceApp};
use crate::theme::ThemeMode;

type SceneFn = fn(&mut VeyanceApp);

pub const SCENES: &[(&str, SceneFn)] = &[
    ("empty", scene_empty),
    ("active", scene_active),
    ("add-url", scene_add_url),
    ("batch", scene_batch),
    ("capture", scene_capture),
    ("collapsed", scene_collapsed),
    ("settings", scene_settings),
    ("light", scene_light),
];

fn make_segments(total: u64, specs: &[(f64, SegmentStatus, u8)]) -> Vec<SegmentProgress> {
    let count = specs.len() as u64;
    let chunk = total / count;
    specs
        .iter()
        .enumerate()
        .map(|(idx, &(frac, status, mirror_idx))| {
            let start = idx as u64 * chunk;
            let end = if idx + 1 == specs.len() {
                total - 1
            } else {
                start + chunk - 1
            };
            let len = end - start + 1;
            let downloaded = ((len as f64) * frac).round() as u64;
            SegmentProgress {
                id: idx as u8,
                start,
                end,
                downloaded: downloaded.min(len),
                status,
                mirror_idx,
            }
        })
        .collect()
}

fn make_speed_history(samples_mb: &[u32]) -> ([u32; SPEED_HISTORY_LEN], u8) {
    let mut arr = [0u32; SPEED_HISTORY_LEN];
    let n = samples_mb.len().min(SPEED_HISTORY_LEN);
    for (i, &mb) in samples_mb.iter().take(n).enumerate() {
        arr[i] = mb * 1024;
    }
    (arr, n as u8)
}

fn populate_demo_downloads(app: &mut VeyanceApp) {
    let dir = default_downloads_dir();

    let ubuntu_total: u64 = 5_905_580_032;
    let ubuntu_segs = make_segments(
        ubuntu_total,
        &[
            (1.0, SegmentStatus::Completed, 0),
            (0.92, SegmentStatus::Active, 1),
            (0.84, SegmentStatus::Active, 0),
            (0.68, SegmentStatus::Active, 2),
            (0.55, SegmentStatus::Active, 0),
            (0.41, SegmentStatus::Active, 1),
            (0.28, SegmentStatus::Active, 0),
            (0.14, SegmentStatus::Active, 2),
        ],
    );
    let ubuntu_done: u64 = ubuntu_segs.iter().map(|s| s.downloaded).sum();
    let (ubuntu_hist, ubuntu_hist_len) = make_speed_history(&[
        18, 29, 44, 58, 66, 72, 75, 79, 82, 85, 84, 88, 91, 89, 86, 92, 95, 93, 90, 88, 91, 94, 96,
        92, 89, 85, 87, 90, 93, 95, 97, 94, 91, 88, 86, 89, 92, 90, 87, 84,
    ]);

    let llama_total: u64 = 42_516_840_448;
    let llama_segs = make_segments(
        llama_total,
        &[
            (1.0, SegmentStatus::Completed, 0),
            (0.62, SegmentStatus::Active, 0),
            (0.48, SegmentStatus::Active, 1),
            (0.35, SegmentStatus::Active, 0),
            (0.22, SegmentStatus::Retrying, 1),
            (0.18, SegmentStatus::Active, 0),
        ],
    );
    let llama_done: u64 = llama_segs.iter().map(|s| s.downloaded).sum();
    let (llama_hist, llama_hist_len) = make_speed_history(&[
        12, 18, 22, 27, 31, 34, 36, 35, 33, 34, 38, 37, 36, 34, 35, 36, 34, 33, 34, 35,
    ]);

    let blender_total: u64 = 358_612_992;
    let blender_segs = make_segments(
        blender_total,
        &[
            (1.0, SegmentStatus::Completed, 0),
            (1.0, SegmentStatus::Completed, 0),
            (0.45, SegmentStatus::Pending, 0),
            (0.0, SegmentStatus::Pending, 0),
        ],
    );
    let blender_done: u64 = blender_segs.iter().map(|s| s.downloaded).sum();

    let rust_total: u64 = 186_646_528;
    let cuda_total: u64 = 48_234_496;
    let mkv_total: u64 = 8_421_130_240;

    let downloads = vec![
        DownloadRecord {
            id: 1,
            url: String::from(
                "https://releases.ubuntu.com/24.04.2/ubuntu-24.04.2-desktop-amd64.iso",
            ),
            final_url: None,
            host: String::from("releases.ubuntu.com"),
            filename: String::from("ubuntu-24.04.2-desktop-amd64.iso"),
            save_dir: dir.clone(),
            part_path: dir.join("ubuntu-24.04.2-desktop-amd64.iso.veyance.part"),
            final_path: dir.join("ubuntu-24.04.2-desktop-amd64.iso"),
            category: FileCategory::Archives,
            status: DownloadStatus::Downloading,
            total_bytes: Some(ubuntu_total),
            downloaded_bytes: ubuntu_done,
            speed_bps: 88_290_099,
            peak_speed_bps: 101_711_872,
            eta_secs: Some(26),
            active_connections: 8,
            max_connections: 8,
            supports_range: true,
            etag: Some(String::from("\"67b7a10c-160000000\"")),
            last_modified: Some(String::from("Thu, 20 Feb 2025 14:12:00 GMT")),
            content_type: Some(String::from("application/x-iso9660-image")),
            segments: ubuntu_segs,
            speed_history_kib: ubuntu_hist,
            speed_history_len: ubuntu_hist_len,
            error: None,
            checksum: ChecksumState {
                algorithm: String::from("SHA-256"),
                expected: Some(String::from(
                    "d6dabf6c5d12a7e9e4c9f8b23a4b019c7e21d8a4b5f1903c4e2d887a1b3c4d5e",
                )),
                computed: None,
                verified: None,
            },
            created_at_ms: 1_740_000_000_000,
            completed_at_ms: None,
            queue_id: String::from(DEFAULT_QUEUE_ID),
            priority: 10,
            speed_limit_bps: None,
            mirrors: vec![
                String::from(
                    "https://mirror.math.princeton.edu/pub/ubuntu-iso/24.04.2/ubuntu-24.04.2-desktop-amd64.iso",
                ),
                String::from(
                    "https://mirrors.kernel.org/ubuntu-releases/24.04.2/ubuntu-24.04.2-desktop-amd64.iso",
                ),
            ],
            referer: None,
            headers: vec![(String::from("X-Mirror-Region"), String::from("us-east"))],
        },
        DownloadRecord {
            id: 2,
            url: String::from(
                "https://huggingface.co/bartowski/Llama-3.3-70B-Instruct-GGUF/resolve/main/llama-3.3-70b-q4_k_m.gguf",
            ),
            final_url: None,
            host: String::from("huggingface.co"),
            filename: String::from("llama-3.3-70b-q4_k_m.gguf"),
            save_dir: dir.clone(),
            part_path: dir.join("llama-3.3-70b-q4_k_m.gguf.veyance.part"),
            final_path: dir.join("llama-3.3-70b-q4_k_m.gguf"),
            category: FileCategory::Other,
            status: DownloadStatus::Downloading,
            total_bytes: Some(llama_total),
            downloaded_bytes: llama_done,
            speed_bps: 35_861_299,
            peak_speed_bps: 39_845_888,
            eta_secs: Some(612),
            active_connections: 6,
            max_connections: 8,
            supports_range: true,
            etag: Some(String::from("\"94f21c8a-9e6000000\"")),
            last_modified: None,
            content_type: Some(String::from("application/octet-stream")),
            segments: llama_segs,
            speed_history_kib: llama_hist,
            speed_history_len: llama_hist_len,
            error: None,
            checksum: ChecksumState::default(),
            created_at_ms: 1_740_000_010_000,
            completed_at_ms: None,
            queue_id: String::from(DEFAULT_QUEUE_ID),
            priority: 5,
            speed_limit_bps: Some(50 * 1024 * 1024),
            mirrors: vec![String::from(
                "https://hf-mirror.com/bartowski/Llama-3.3-70B-Instruct-GGUF/resolve/main/llama-3.3-70b-q4_k_m.gguf",
            )],
            referer: None,
            headers: vec![(
                String::from("Authorization"),
                String::from("Bearer hf_secret_token_991"),
            )],
        },
        DownloadRecord {
            id: 3,
            url: String::from(
                "https://download.blender.org/release/Blender4.4/blender-4.4.0-windows-x64.zip",
            ),
            final_url: None,
            host: String::from("download.blender.org"),
            filename: String::from("blender-4.4.0-windows-x64.zip"),
            save_dir: dir.clone(),
            part_path: dir.join("blender-4.4.0-windows-x64.zip.veyance.part"),
            final_path: dir.join("blender-4.4.0-windows-x64.zip"),
            category: FileCategory::Archives,
            status: DownloadStatus::Paused,
            total_bytes: Some(blender_total),
            downloaded_bytes: blender_done,
            speed_bps: 0,
            peak_speed_bps: 64_172_851,
            eta_secs: None,
            active_connections: 0,
            max_connections: 8,
            supports_range: true,
            etag: Some(String::from("\"b440-15600000\"")),
            last_modified: None,
            content_type: Some(String::from("application/zip")),
            segments: blender_segs,
            speed_history_kib: [0; SPEED_HISTORY_LEN],
            speed_history_len: 0,
            error: None,
            checksum: ChecksumState::default(),
            created_at_ms: 1_740_000_020_000,
            completed_at_ms: None,
            queue_id: String::from(DEFAULT_QUEUE_ID),
            priority: 0,
            speed_limit_bps: None,
            mirrors: Vec::new(),
            referer: None,
            headers: Vec::new(),
        },
        DownloadRecord {
            id: 4,
            url: String::from(
                "https://static.rust-lang.org/dist/rust-1.100.1-x86_64-pc-windows-msvc.msi",
            ),
            final_url: None,
            host: String::from("static.rust-lang.org"),
            filename: String::from("rust-1.100.1-x86_64-pc-windows-msvc.msi"),
            save_dir: dir.clone(),
            part_path: dir.join("rust-1.100.1-x86_64-pc-windows-msvc.msi.veyance.part"),
            final_path: dir.join("rust-1.100.1-x86_64-pc-windows-msvc.msi"),
            category: FileCategory::Programs,
            status: DownloadStatus::Completed,
            total_bytes: Some(rust_total),
            downloaded_bytes: rust_total,
            speed_bps: 0,
            peak_speed_bps: 117_859_942,
            eta_secs: None,
            active_connections: 0,
            max_connections: 8,
            supports_range: true,
            etag: Some(String::from("\"rust-11001-msi\"")),
            last_modified: None,
            content_type: Some(String::from("application/x-msi")),
            segments: make_segments(
                rust_total,
                &[
                    (1.0, SegmentStatus::Completed, 0),
                    (1.0, SegmentStatus::Completed, 0),
                    (1.0, SegmentStatus::Completed, 0),
                    (1.0, SegmentStatus::Completed, 0),
                ],
            ),
            speed_history_kib: [0; SPEED_HISTORY_LEN],
            speed_history_len: 0,
            error: None,
            checksum: ChecksumState {
                algorithm: String::from("SHA-256"),
                expected: Some(String::from(
                    "8f434346648f6b96df89dda901c5176b10a6d83961dd3c1ac88b59b2dc327aa4",
                )),
                computed: Some(String::from(
                    "8f434346648f6b96df89dda901c5176b10a6d83961dd3c1ac88b59b2dc327aa4",
                )),
                verified: Some(true),
            },
            created_at_ms: 1_740_000_030_000,
            completed_at_ms: Some(1_740_000_038_000),
            queue_id: String::from(DEFAULT_QUEUE_ID),
            priority: 0,
            speed_limit_bps: None,
            mirrors: Vec::new(),
            referer: None,
            headers: Vec::new(),
        },
        DownloadRecord {
            id: 5,
            url: String::from("https://media.example.org/samples/4k-hdr-showcase-remux.mkv"),
            final_url: None,
            host: String::from("media.example.org"),
            filename: String::from("4k-hdr-showcase-remux.mkv"),
            save_dir: dir.clone(),
            part_path: dir.join("4k-hdr-showcase-remux.mkv.veyance.part"),
            final_path: dir.join("4k-hdr-showcase-remux.mkv"),
            category: FileCategory::Media,
            status: DownloadStatus::Queued,
            total_bytes: Some(mkv_total),
            downloaded_bytes: 0,
            speed_bps: 0,
            peak_speed_bps: 0,
            eta_secs: None,
            active_connections: 0,
            max_connections: 8,
            supports_range: true,
            etag: None,
            last_modified: None,
            content_type: Some(String::from("video/x-matroska")),
            segments: Vec::new(),
            speed_history_kib: [0; SPEED_HISTORY_LEN],
            speed_history_len: 0,
            error: None,
            checksum: ChecksumState::default(),
            created_at_ms: 1_740_000_040_000,
            completed_at_ms: None,
            queue_id: String::from(NIGHT_QUEUE_ID),
            priority: 0,
            speed_limit_bps: None,
            mirrors: Vec::new(),
            referer: None,
            headers: Vec::new(),
        },
        DownloadRecord {
            id: 6,
            url: String::from("https://developer.nvidia.com/docs/cuda-toolkit-12.8-guide.pdf"),
            final_url: None,
            host: String::from("developer.nvidia.com"),
            filename: String::from("cuda-toolkit-12.8-guide.pdf"),
            save_dir: dir.clone(),
            part_path: dir.join("cuda-toolkit-12.8-guide.pdf.veyance.part"),
            final_path: dir.join("cuda-toolkit-12.8-guide.pdf"),
            category: FileCategory::Documents,
            status: DownloadStatus::Failed,
            total_bytes: Some(cuda_total),
            downloaded_bytes: 11_534_336,
            speed_bps: 0,
            peak_speed_bps: 22_020_096,
            eta_secs: None,
            active_connections: 0,
            max_connections: 4,
            supports_range: true,
            etag: None,
            last_modified: None,
            content_type: Some(String::from("application/pdf")),
            segments: Vec::new(),
            speed_history_kib: [0; SPEED_HISTORY_LEN],
            speed_history_len: 0,
            error: Some(String::from(
                "HTTP 403 Forbidden. Signed link expired; refresh the URL to resume.",
            )),
            checksum: ChecksumState::default(),
            created_at_ms: 1_740_000_050_000,
            completed_at_ms: None,
            queue_id: String::from(DEFAULT_QUEUE_ID),
            priority: 0,
            speed_limit_bps: None,
            mirrors: Vec::new(),
            referer: None,
            headers: Vec::new(),
        },
    ];

    let mut queues = default_queues();
    if let Some(night) = queues.iter_mut().find(|q| q.id == NIGHT_QUEUE_ID) {
        night.schedule = QueueSchedule {
            enabled: true,
            start_hour: 1,
            start_minute: 0,
            end_hour: 7,
            end_minute: 0,
        };
        night.post_action = PostQueueAction::Sleep;
    }

    let config = EngineConfig {
        rpc_enabled: true,
        clipboard_monitor: true,
        ..EngineConfig::default()
    };

    app.snapshot = Arc::new(EngineSnapshot {
        downloads,
        config,
        queues,
        total_speed_bps: 124_151_398,
        active_count: 2,
        queued_count: 1,
        active_connections: 14,
        memory: ProcessMemory {
            working_set_bytes: 20_342_374,
            private_bytes: 16_986_931,
        },
        rpc_running: true,
        rpc_address: Some(String::from("127.0.0.1:6890")),
        update_state: UpdateState::Idle,
    });
    app.settings_form = SettingsForm::from_config(&app.snapshot.config);
    app.select_download(1);
}

pub fn scene_empty(app: &mut VeyanceApp) {
    app.engine = None;
    app.theme_mode = ThemeMode::Dark;
    app.nav = NavView::Transfers(TransferFilter::All);
    app.sidebar_collapsed = false;
    app.inspector_open = false;
    app.add_form.open = false;
    app.capture_dialog = None;
    app.pending_captures.clear();
    app.selected_id = None;
    app.snapshot = Arc::new(EngineSnapshot {
        downloads: Vec::new(),
        config: EngineConfig::default(),
        queues: default_queues(),
        total_speed_bps: 0,
        active_count: 0,
        queued_count: 0,
        active_connections: 0,
        memory: ProcessMemory {
            working_set_bytes: 18_454_937,
            private_bytes: 14_889_779,
        },
        rpc_running: false,
        rpc_address: None,
        update_state: UpdateState::Idle,
    });
    app.settings_form = SettingsForm::from_config(&app.snapshot.config);
}

pub fn scene_active(app: &mut VeyanceApp) {
    app.engine = None;
    app.theme_mode = ThemeMode::Dark;
    app.nav = NavView::Transfers(TransferFilter::All);
    app.sidebar_collapsed = false;
    app.inspector_open = true;
    app.add_form.open = false;
    app.capture_dialog = None;
    app.pending_captures.clear();
    populate_demo_downloads(app);
}

pub fn scene_add_url(app: &mut VeyanceApp) {
    scene_active(app);
    app.inspector_open = false;
    app.add_form.open = true;
    app.add_form.tab = AddTab::Single;
    app.add_form.advanced = true;
    app.add_form.url = TextEdit::new("https://releases.llvm.org/20.1.0/LLVM-20.1.0-win64.exe");
    app.add_form.connections = 12;
    app.add_form.mirrors = TextEdit::new("https://mirror.llvm.org/20.1.0/LLVM-20.1.0-win64.exe");
}

pub fn scene_batch(app: &mut VeyanceApp) {
    scene_active(app);
    app.inspector_open = false;
    app.add_form.open = true;
    app.add_form.tab = AddTab::Batch;
    app.add_form.batch_pattern = TextEdit::new(
        "https://releases.ubuntu.com/24.04.2/ubuntu-24.04.2-desktop-amd64.iso\nhttps://download.blender.org/release/Blender4.4/blender-4.4.0-windows-x64.zip\nhttps://cdn.example.com/releases/pkg-[01-10].tar.zst",
    );
}

pub fn scene_collapsed(app: &mut VeyanceApp) {
    scene_active(app);
    app.sidebar_collapsed = true;
    app.inspector_open = false;
}

pub fn scene_settings(app: &mut VeyanceApp) {
    scene_active(app);
    Arc::make_mut(&mut app.snapshot).update_state = UpdateState::UpToDate {
        current: String::from(APP_VERSION),
    };
    app.nav = NavView::Settings;
    app.inspector_open = false;
    app.add_form.open = false;
}

pub fn scene_light(app: &mut VeyanceApp) {
    scene_active(app);
    app.theme_mode = ThemeMode::Light;
}

pub fn scene_capture(app: &mut VeyanceApp) {
    scene_active(app);
    app.inspector_open = false;

    let mut first_req = AddDownloadRequest::new(
        "https://releases.ubuntu.com/24.04.2/ubuntu-24.04.2-desktop-amd64.iso",
    );
    first_req.filename_override = Some(String::from("ubuntu-24.04.2-desktop-amd64.iso"));
    first_req.referer = Some(String::from("https://ubuntu.com/download/desktop"));
    first_req.headers = vec![
        (
            String::from("Cookie"),
            String::from("session=eyJhbGciOiJIUzI1NiJ9"),
        ),
        (
            String::from("User-Agent"),
            String::from("Mozilla/5.0 (Windows NT 10.0; Win64; x64)"),
        ),
    ];
    app.enqueue_capture_confirmation(
        CaptureConfirmation {
            request: first_req,
            size_bytes: Some(5_905_580_032),
            mime_type: Some(String::from("application/x-iso9660-image")),
        },
        None,
    );

    let mut second_req = AddDownloadRequest::new("https://releases.ubuntu.com/24.04.2/SHA256SUMS");
    second_req.filename_override = Some(String::from("SHA256SUMS"));
    app.enqueue_capture_confirmation(
        CaptureConfirmation {
            request: second_req,
            size_bytes: Some(2_048),
            mime_type: Some(String::from("text/plain")),
        },
        None,
    );
}
