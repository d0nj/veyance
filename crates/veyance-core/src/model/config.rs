use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::now_unix_ms;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ProxyMode {
    #[default]
    System,
    Direct,
    Manual,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProxyConfig {
    #[serde(default)]
    pub mode: ProxyMode,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
}

fn default_rpc_port() -> u16 {
    6890
}

fn default_theme_mode() -> String {
    String::from("system")
}

fn default_motion_mode() -> String {
    String::from("system")
}

fn default_true() -> bool {
    true
}

pub fn generate_rpc_token() -> String {
    let mut bytes = [0u8; 16];
    let now = now_unix_ms();
    let pid = std::process::id() as u64;
    let s1 = RandomState::new();
    let mut h1 = s1.build_hasher();
    h1.write_u64(now);
    h1.write_u64(pid);
    let a = h1.finish();

    let s2 = RandomState::new();
    let mut h2 = s2.build_hasher();
    h2.write_u64(a.rotate_left(17));
    h2.write_u64(now.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let b = h2.finish();

    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());

    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(32);
    for &byte in &bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineConfig {
    pub default_dir: PathBuf,
    pub max_concurrent: u8,
    pub default_connections: u8,
    pub global_speed_limit_bps: Option<u64>,
    pub auto_resume_on_start: bool,
    #[serde(default)]
    pub launch_at_login: bool,
    pub close_to_tray: bool,
    pub user_agent: String,
    pub min_segment_bytes: u64,
    pub max_retries: u8,
    #[serde(default)]
    pub proxy: ProxyConfig,
    #[serde(default)]
    pub organize_by_category: bool,
    #[serde(default)]
    pub clipboard_monitor: bool,
    #[serde(default)]
    pub rpc_enabled: bool,
    #[serde(default = "default_rpc_port")]
    pub rpc_port: u16,
    #[serde(default = "generate_rpc_token")]
    pub rpc_token: String,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    #[serde(default = "default_motion_mode")]
    pub motion_mode: String,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            default_dir: default_downloads_dir(),
            max_concurrent: 3,
            default_connections: 8,
            global_speed_limit_bps: None,
            auto_resume_on_start: false,
            launch_at_login: false,
            close_to_tray: true,
            user_agent: String::from("Veyance/0.1"),
            min_segment_bytes: 1024 * 1024,
            max_retries: 5,
            proxy: ProxyConfig::default(),
            organize_by_category: false,
            clipboard_monitor: false,
            rpc_enabled: false,
            rpc_port: default_rpc_port(),
            rpc_token: generate_rpc_token(),
            theme_mode: default_theme_mode(),
            motion_mode: default_motion_mode(),
            auto_check_updates: true,
        }
    }
}

impl EngineConfig {
    pub fn sanitized(mut self) -> Self {
        self.max_concurrent = self.max_concurrent.clamp(1, 8);
        self.default_connections = self.default_connections.clamp(1, 16);
        self.min_segment_bytes = self.min_segment_bytes.max(64 * 1024);
        self.max_retries = self.max_retries.min(20);
        if self.global_speed_limit_bps == Some(0) {
            self.global_speed_limit_bps = None;
        }
        if self.user_agent.trim().is_empty() {
            self.user_agent = String::from("Veyance/0.1");
        }
        if self.default_dir.as_os_str().is_empty() {
            self.default_dir = default_downloads_dir();
        }
        if self.rpc_port < 1024 {
            self.rpc_port = default_rpc_port();
        }
        if self.rpc_token.trim().is_empty() {
            self.rpc_token = generate_rpc_token();
        }
        if !matches!(self.theme_mode.as_str(), "system" | "light" | "dark") {
            self.theme_mode = default_theme_mode();
        }
        if !matches!(self.motion_mode.as_str(), "system" | "reduced" | "full") {
            self.motion_mode = default_motion_mode();
        }
        self
    }
}

pub fn default_downloads_dir() -> PathBuf {
    #[cfg(windows)]
    if let Ok(profile) = std::env::var("USERPROFILE")
        && !profile.is_empty()
    {
        return PathBuf::from(profile).join("Downloads");
    }
    #[cfg(not(windows))]
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join("Downloads");
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn redact_header_value(name: &str, value: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "authorization" | "cookie" | "proxy-authorization" | "x-api-key"
    ) {
        if value.len() <= 8 {
            return String::from("••••••••");
        }
        let prefix: String = value.chars().take(4).collect();
        return format!("{prefix}••••••••");
    }
    value.to_string()
}
