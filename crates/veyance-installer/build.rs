use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

fn remove_if_exists(path: &Path) {
    if let Err(e) = fs::remove_file(path)
        && e.kind() != ErrorKind::NotFound
    {
        panic!("failed to remove {}: {e}", path.display());
    }
}

fn stage_payload(out: &Path) {
    let payload = std::env::var("VEYANCE_SETUP_PAYLOAD")
        .ok()
        .filter(|v| !v.is_empty());
    remove_if_exists(out);
    let Some(src_str) = payload else {
        File::create(out).unwrap_or_else(|e| panic!("failed to create {}: {e}", out.display()));
        return;
    };
    println!("cargo:rerun-if-changed={src_str}");
    let src = Path::new(&src_str);
    let meta = fs::metadata(src)
        .unwrap_or_else(|e| panic!("VEYANCE_SETUP_PAYLOAD {}: {e}", src.display()));
    if meta.is_file() && meta.len() > 0 && !meta.permissions().readonly() {
        let link_src = fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
        if fs::hard_link(&link_src, out).is_ok() {
            return;
        }
    }
    fs::copy(src, out).unwrap_or_else(|e| {
        panic!(
            "failed to copy VEYANCE_SETUP_PAYLOAD {} to {}: {e}",
            src.display(),
            out.display()
        )
    });
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=VEYANCE_SETUP_PAYLOAD");
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    println!("cargo:rerun-if-changed=../../assets/windows/setup.manifest");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR not set"));
    stage_payload(&out_dir.join("payload.bin"));

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_resources();
    }
}

#[cfg(windows)]
fn embed_windows_resources() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let icon = manifest_dir.join("../../assets/icon.ico");
    let manifest = manifest_dir.join("../../assets/windows/setup.manifest");

    let mut res = winresource::WindowsResource::new();
    res.set_icon(&icon.to_string_lossy());
    res.set_manifest_file(&manifest.to_string_lossy());
    res.set("ProductName", "Veyance Setup");
    res.set("FileDescription", "Veyance Installer");
    res.set("CompanyName", "Veyance");
    res.set("OriginalFilename", "veyance-setup.exe");
    res.compile()
        .expect("failed to compile Windows setup resources");
}

#[cfg(not(windows))]
fn embed_windows_resources() {}
