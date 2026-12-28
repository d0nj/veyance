use veyance_core::{DownloadStatus, FileCategory, PostQueueAction, ProxyMode, QueueSchedule};

pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    const TIB: f64 = GIB * 1024.0;

    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MIB {
        format!("{:.0} KB", b / KIB)
    } else if b < GIB {
        format!("{:.1} MB", b / MIB)
    } else if b < TIB {
        format!("{:.2} GB", b / GIB)
    } else {
        format!("{:.2} TB", b / TIB)
    }
}

pub fn format_speed(bps: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;

    let b = bps as f64;
    if bps == 0 {
        String::from("0 B/s")
    } else if bps < 1024 {
        format!("{bps} B/s")
    } else if b < MIB {
        format!("{:.0} KB/s", b / KIB)
    } else if b < GIB {
        format!("{:.1} MB/s", b / MIB)
    } else {
        format!("{:.2} GB/s", b / GIB)
    }
}

pub fn format_eta(secs: Option<u64>) -> String {
    let Some(s) = secs else {
        return String::from("--");
    };
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        let m = s / 60;
        let rem = s % 60;
        format!("{m}m {rem:02}s")
    } else {
        let h = s / 3600;
        let m = (s % 3600) / 60;
        format!("{h}h {m:02}m")
    }
}

pub fn format_percent(progress: Option<f32>) -> String {
    match progress {
        Some(p) => format!("{:.1}%", (p * 100.0).clamp(0.0, 100.0)),
        None => String::from("--"),
    }
}

pub fn format_ram_mb(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    format!("{mb:.1} MB")
}

pub fn status_tag_label(status: DownloadStatus) -> &'static str {
    match status {
        DownloadStatus::Queued => "Queued",
        DownloadStatus::Probing => "Probing",
        DownloadStatus::Downloading => "Downloading",
        DownloadStatus::Paused => "Paused",
        DownloadStatus::Verifying => "Verifying",
        DownloadStatus::Completed => "Done",
        DownloadStatus::Failed => "Failed",
    }
}

pub fn category_label(category: FileCategory) -> &'static str {
    match category {
        FileCategory::Archives => "Archives",
        FileCategory::Programs => "Programs",
        FileCategory::Media => "Media",
        FileCategory::Documents => "Documents",
        FileCategory::Other => "Other",
    }
}

pub fn post_action_label(action: PostQueueAction) -> &'static str {
    match action {
        PostQueueAction::None => "None",
        PostQueueAction::Notify => "Notify",
        PostQueueAction::Sleep => "Sleep",
        PostQueueAction::Shutdown => "Shutdown",
    }
}

pub fn format_schedule_window(s: &QueueSchedule) -> String {
    format!(
        "{:02}:{:02}–{:02}:{:02}",
        s.start_hour, s.start_minute, s.end_hour, s.end_minute
    )
}

pub fn proxy_mode_index(mode: ProxyMode) -> usize {
    match mode {
        ProxyMode::System => 0,
        ProxyMode::Direct => 1,
        ProxyMode::Manual => 2,
    }
}

pub fn proxy_mode_from_index(idx: usize) -> ProxyMode {
    match idx {
        1 => ProxyMode::Direct,
        2 => ProxyMode::Manual,
        _ => ProxyMode::System,
    }
}
