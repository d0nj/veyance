use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::header::{ACCEPT, USER_AGENT};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use url::Url;

use crate::filename::sanitize_filename;
use crate::model::{APP_VERSION, GITHUB_REPO, UpdateState};
use crate::store::atomic_replace_file;

const MAX_CHECKSUMS_BYTES: usize = 256 * 1024;
const UPDATE_BUF_BYTES: usize = 128 * 1024;
const MAX_NOTES_CHARS: usize = 400;

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

pub fn target_arch_slug() -> &'static str {
    #[cfg(target_arch = "aarch64")]
    {
        "arm64"
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        "x64"
    }
}

pub async fn check_latest_release(client: &Client) -> Result<UpdateState, String> {
    let api_url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let ua = format!("Veyance/{APP_VERSION}");

    let resp = client
        .get(&api_url)
        .header(ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header(USER_AGENT, ua)
        .send()
        .await
        .map_err(|e| format!("Update check failed: {e}"))?;

    if resp.status() == StatusCode::NOT_FOUND {
        return Ok(UpdateState::UpToDate {
            current: APP_VERSION.to_owned(),
        });
    }

    if !resp.status().is_success() {
        return Err(format!("GitHub API returned HTTP {}", resp.status()));
    }

    let body_bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed to read release metadata: {e}"))?;
    let release: GithubRelease = serde_json::from_slice(&body_bytes)
        .map_err(|e| format!("Failed to parse release metadata: {e}"))?;

    if !is_newer_version(APP_VERSION, &release.tag_name) {
        return Ok(UpdateState::UpToDate {
            current: APP_VERSION.to_owned(),
        });
    }

    let version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let arch = target_arch_slug();
    let exact_name = format!("veyance-{version}-windows-{arch}-setup.exe");
    let suffix = format!("-windows-{arch}-setup.exe");

    let setup_asset = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(&exact_name))
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(&suffix))
        })
        .ok_or_else(|| format!("Release {version} is missing Windows {arch} setup asset"))?;

    let checksums_asset = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .ok_or_else(|| format!("Release {version} is missing SHA256SUMS.txt"))?;

    validate_https_url(&setup_asset.browser_download_url)?;
    validate_https_url(&checksums_asset.browser_download_url)?;

    let notes = release
        .body
        .unwrap_or_default()
        .trim()
        .chars()
        .take(MAX_NOTES_CHARS)
        .collect::<String>();

    Ok(UpdateState::Available {
        version,
        release_url: release.html_url,
        asset_name: setup_asset.name.clone(),
        download_url: setup_asset.browser_download_url.clone(),
        checksums_url: checksums_asset.browser_download_url.clone(),
        size_bytes: setup_asset.size,
        notes,
    })
}

fn validate_https_url(raw: &str) -> Result<(), String> {
    let parsed = Url::parse(raw).map_err(|e| format!("Invalid update URL: {e}"))?;
    if parsed.scheme() != "https" || parsed.host_str().is_none() {
        return Err(String::from("Update asset URL must use HTTPS"));
    }
    Ok(())
}

pub fn parse_checksum_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let hash = parts.next()?.trim();
        let rest = parts.next()?.trim().trim_start_matches('*');
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let matches_name = {
            #[cfg(windows)]
            {
                rest.eq_ignore_ascii_case(asset_name)
            }
            #[cfg(not(windows))]
            {
                rest == asset_name
            }
        };
        if matches_name {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub async fn download_and_verify_update<F>(
    client: &Client,
    asset_name: &str,
    download_url: &str,
    checksums_url: &str,
    total_bytes: u64,
    updates_dir: &Path,
    on_progress: F,
) -> Result<PathBuf, String>
where
    F: Fn(u64, u64) + Send + Sync,
{
    validate_https_url(download_url)?;
    validate_https_url(checksums_url)?;

    let sums_resp = client
        .get(checksums_url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch SHA256SUMS.txt: {e}"))?;
    if !sums_resp.status().is_success() {
        return Err(format!(
            "Failed to fetch SHA256SUMS.txt: HTTP {}",
            sums_resp.status()
        ));
    }

    let mut sums_bytes = Vec::new();
    let mut sums_stream = sums_resp.bytes_stream();
    while let Some(chunk_res) = sums_stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("Failed reading SHA256SUMS.txt: {e}"))?;
        if sums_bytes.len() + chunk.len() > MAX_CHECKSUMS_BYTES {
            return Err(String::from("SHA256SUMS.txt exceeds size limit"));
        }
        sums_bytes.extend_from_slice(&chunk);
    }
    let sums_text = String::from_utf8_lossy(&sums_bytes);
    let expected_sha256 = parse_checksum_for_asset(&sums_text, asset_name)
        .ok_or_else(|| format!("Checksum for {asset_name} not found in SHA256SUMS.txt"))?;

    std::fs::create_dir_all(updates_dir)
        .map_err(|e| format!("Failed to create updates directory: {e}"))?;

    let clean_name = sanitize_filename(asset_name);
    let final_path = updates_dir.join(&clean_name);
    let part_path = updates_dir.join(format!("{clean_name}.part"));

    let resp = client
        .get(download_url)
        .send()
        .await
        .map_err(|e| format!("Failed to download update: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Update download returned HTTP {}", resp.status()));
    }

    let effective_total = resp.content_length().unwrap_or(total_bytes);
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&part_path)
        .map_err(|e| format!("Failed to create update file: {e}"))?;

    let mut hasher = Sha256::new();
    let mut write_buf = Vec::with_capacity(UPDATE_BUF_BYTES);
    let mut downloaded = 0u64;
    let mut last_report = Instant::now();
    let mut stream = resp.bytes_stream();

    while let Some(chunk_res) = stream.next().await {
        let chunk = match chunk_res {
            Ok(c) => c,
            Err(e) => {
                drop(file);
                let _ = std::fs::remove_file(&part_path);
                return Err(format!("Update download interrupted: {e}"));
            }
        };

        hasher.update(&chunk);
        downloaded += chunk.len() as u64;

        let mut slice: &[u8] = &chunk;
        while !slice.is_empty() {
            let space = UPDATE_BUF_BYTES.saturating_sub(write_buf.len());
            if space == 0 {
                if let Err(e) = file.write_all(&write_buf) {
                    drop(file);
                    let _ = std::fs::remove_file(&part_path);
                    return Err(format!("Failed writing update file: {e}"));
                }
                write_buf.clear();
                continue;
            }
            let take = slice.len().min(space);
            write_buf.extend_from_slice(&slice[..take]);
            slice = &slice[take..];
            if write_buf.len() >= UPDATE_BUF_BYTES {
                if let Err(e) = file.write_all(&write_buf) {
                    drop(file);
                    let _ = std::fs::remove_file(&part_path);
                    return Err(format!("Failed writing update file: {e}"));
                }
                write_buf.clear();
            }
        }

        if last_report.elapsed() >= Duration::from_millis(100) {
            on_progress(downloaded, effective_total);
            last_report = Instant::now();
        }
    }

    if !write_buf.is_empty()
        && let Err(e) = file.write_all(&write_buf)
    {
        drop(file);
        let _ = std::fs::remove_file(&part_path);
        return Err(format!("Failed writing update file: {e}"));
    }

    if let Err(e) = file.sync_all() {
        drop(file);
        let _ = std::fs::remove_file(&part_path);
        return Err(format!("Failed syncing update file: {e}"));
    }
    drop(file);

    on_progress(downloaded, effective_total);

    let computed_sha256 = hex_lower(&hasher.finalize());
    if !computed_sha256.eq_ignore_ascii_case(&expected_sha256) {
        let _ = std::fs::remove_file(&part_path);
        return Err(format!(
            "Update SHA-256 verification failed (expected {expected_sha256}, got {computed_sha256})"
        ));
    }

    atomic_replace_file(&part_path, &final_path)
        .map_err(|e| format!("Failed to stage update installer: {e}"))?;

    Ok(final_path)
}

pub fn spawn_installer(installer_path: &Path) -> Result<(), String> {
    if !installer_path.exists() {
        return Err(format!(
            "Installer not found at {}",
            installer_path.display()
        ));
    }

    let mut cmd = std::process::Command::new(installer_path);
    cmd.args(["--silent", "--launch"])
        .env_remove("__COMPAT_LAYER");

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(DETACHED_PROCESS);
    }

    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to launch update installer: {e}"))
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}
