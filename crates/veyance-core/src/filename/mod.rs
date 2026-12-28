pub mod pattern;
pub mod sanitize;

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use crate::model::MAX_BULK_URLS;
pub use pattern::{
    ParsedCurl, expand_url_pattern, extract_urls_from_text, parse_curl_command,
    validate_download_url,
};
pub use sanitize::{
    filename_from_url, parse_content_disposition, percent_decode_str, sanitize_filename,
};

use crate::model::FileCategory;
use sanitize::split_stem_ext;

#[derive(Clone, Default)]
pub struct PathRegistry {
    inner: Arc<Mutex<HashSet<PathBuf>>>,
}

impl PathRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reserve_pair(&self, final_path: &Path, part_path: &Path) {
        let mut guard = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        guard.insert(normalize_path_key(final_path));
        guard.insert(normalize_path_key(part_path));
    }

    pub fn release_pair(&self, final_path: &Path, part_path: &Path) {
        let mut guard = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        guard.remove(&normalize_path_key(final_path));
        guard.remove(&normalize_path_key(part_path));
    }

    pub fn reserve_unique(&self, dir: &Path, filename: &str) -> (PathBuf, PathBuf) {
        let clean = sanitize_filename(filename);
        let mut guard = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };

        let is_free = |cand: &Path, set: &HashSet<PathBuf>| -> bool {
            let part = part_path_for(cand);
            !cand.exists()
                && !part.exists()
                && !set.contains(&normalize_path_key(cand))
                && !set.contains(&normalize_path_key(&part))
        };

        let initial = dir.join(&clean);
        if is_free(&initial, &guard) {
            let part = part_path_for(&initial);
            guard.insert(normalize_path_key(&initial));
            guard.insert(normalize_path_key(&part));
            return (initial, part);
        }

        let (stem, ext) = match split_stem_ext(&clean) {
            Some((s, e)) => (s, Some(e)),
            None => (clean.as_str(), None),
        };

        for index in 1..=10_000u32 {
            let candidate_name = match ext {
                Some(e) => format!("{stem} ({index}).{e}"),
                None => format!("{stem} ({index})"),
            };
            let candidate = dir.join(candidate_name);
            if is_free(&candidate, &guard) {
                let part = part_path_for(&candidate);
                guard.insert(normalize_path_key(&candidate));
                guard.insert(normalize_path_key(&part));
                return (candidate, part);
            }
        }

        let fallback_name = match ext {
            Some(e) => format!("{stem}_{}.{e}", crate::model::now_unix_ms()),
            None => format!("{stem}_{}", crate::model::now_unix_ms()),
        };
        let fallback = dir.join(fallback_name);
        let part = part_path_for(&fallback);
        guard.insert(normalize_path_key(&fallback));
        guard.insert(normalize_path_key(&part));
        (fallback, part)
    }
}

fn normalize_path_key(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(path.to_string_lossy().to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

pub fn part_path_for(final_path: &Path) -> PathBuf {
    let mut os = OsString::from(final_path.as_os_str());
    os.push(".veyance.part");
    PathBuf::from(os)
}

pub fn unique_destination(dir: &Path, filename: &str) -> PathBuf {
    let clean = sanitize_filename(filename);
    let initial = dir.join(&clean);
    if !initial.exists() && !part_path_for(&initial).exists() {
        return initial;
    }

    let (stem, ext) = match split_stem_ext(&clean) {
        Some((s, e)) => (s, Some(e)),
        None => (clean.as_str(), None),
    };

    for index in 1..=10_000u32 {
        let candidate_name = match ext {
            Some(e) => format!("{stem} ({index}).{e}"),
            None => format!("{stem} ({index})"),
        };
        let candidate = dir.join(candidate_name);
        if !candidate.exists() && !part_path_for(&candidate).exists() {
            return candidate;
        }
    }

    let fallback_name = match ext {
        Some(e) => format!("{stem}_{}.{e}", crate::model::now_unix_ms()),
        None => format!("{stem}_{}", crate::model::now_unix_ms()),
    };
    dir.join(fallback_name)
}

pub fn classify_file(filename: &str) -> FileCategory {
    let Some((_, ext)) = filename.rsplit_once('.') else {
        return FileCategory::Other;
    };
    match ext.to_ascii_lowercase().as_str() {
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "zst" | "lz4" | "iso"
        | "cab" => FileCategory::Archives,
        "exe" | "msi" | "msix" | "dmg" | "pkg" | "deb" | "rpm" | "appimage" | "apk" | "bin"
        | "dll" | "so" | "dylib" | "wasm" | "sh" | "bat" | "ps1" => FileCategory::Programs,
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "wmv" | "m4v" | "mp3" | "flac" | "wav"
        | "ogg" | "opus" | "aac" | "m4a" | "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg"
        | "bmp" | "ico" | "avif" | "heic" => FileCategory::Media,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" | "rtf" | "csv"
        | "json" | "xml" | "yaml" | "yml" | "toml" | "epub" | "odt" | "ods" | "odp" | "html"
        | "htm" => FileCategory::Documents,
        _ => FileCategory::Other,
    }
}
