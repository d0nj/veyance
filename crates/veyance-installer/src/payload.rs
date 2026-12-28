use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};

use ruzstd::decoding::StreamingDecoder;
use tar::{Archive, EntryType};
use veyance_win_install::EXE_NAME;

static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));

pub fn has_embedded_payload() -> bool {
    !PAYLOAD.is_empty()
}

fn validate_rel_path(path: &Path) -> Result<PathBuf, String> {
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(part) => clean.push(part),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("unsafe archive path rejected: {}", path.display()));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(String::from("empty archive entry path rejected"));
    }
    Ok(clean)
}

pub fn extract_tar_zst(dest: &Path) -> Result<PathBuf, String> {
    if !has_embedded_payload() {
        return Err(String::from(
            "This installer was built without an embedded Veyance payload.",
        ));
    }
    if !veyance_win_install::remove_dir_best_effort(dest) {
        return Err(format!(
            "failed to clear staging directory {}",
            dest.display()
        ));
    }
    fs::create_dir_all(dest)
        .map_err(|e| format!("failed to create staging directory {}: {e}", dest.display()))?;

    let decoder = StreamingDecoder::new(PAYLOAD)
        .map_err(|e| format!("failed to initialize zstd decoder: {e}"))?;
    let mut archive = Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|e| format!("failed to read tar archive entries: {e}"))?;

    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("corrupt tar entry: {e}"))?;
        let entry_type = entry.header().entry_type();
        if entry_type.is_symlink() || entry_type.is_hard_link() {
            return Err(String::from(
                "archive contains disallowed symlink or hard link",
            ));
        }
        if matches!(
            entry_type,
            EntryType::XGlobalHeader
                | EntryType::XHeader
                | EntryType::GNULongName
                | EntryType::GNULongLink
        ) {
            continue;
        }
        let raw_path = entry
            .path()
            .map_err(|e| format!("invalid archive entry path: {e}"))?
            .into_owned();
        let rel = validate_rel_path(&raw_path)?;
        let out_path = dest.join(&rel);

        if entry_type.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("failed to create dir {}: {e}", out_path.display()))?;
        } else if entry_type.is_file() {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create dir {}: {e}", parent.display()))?;
            }
            let mut out_file = File::create(&out_path)
                .map_err(|e| format!("failed to create file {}: {e}", out_path.display()))?;
            io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("failed to write file {}: {e}", out_path.display()))?;
        } else {
            return Err(format!(
                "unsupported archive entry type for {}",
                rel.display()
            ));
        }
    }

    if dest.join(EXE_NAME).is_file() {
        return Ok(dest.to_path_buf());
    }
    let mut dirs = fs::read_dir(dest)
        .map_err(|e| format!("failed to inspect staging directory: {e}"))?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|ft| ft.is_dir()))
        .map(|e| e.path());
    match (dirs.next(), dirs.next()) {
        (Some(one), None) if one.join(EXE_NAME).is_file() => Ok(one),
        _ => Err(format!("embedded payload does not contain {EXE_NAME}")),
    }
}
