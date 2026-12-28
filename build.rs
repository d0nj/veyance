use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/windows/app.manifest");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_resources();
    }
}

#[cfg(windows)]
fn embed_windows_resources() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let icon = manifest_dir.join("assets/icon.ico");
    let manifest = manifest_dir.join("assets/windows/app.manifest");

    let mut res = winresource::WindowsResource::new();
    res.set_icon(&icon.to_string_lossy());
    res.set_manifest_file(&manifest.to_string_lossy());
    res.set("ProductName", "Veyance");
    res.set("FileDescription", "Veyance Download Manager");
    res.set("CompanyName", "Veyance");
    res.set("OriginalFilename", "veyance.exe");
    res.compile()
        .expect("failed to compile Windows app resources");
}

#[cfg(not(windows))]
fn embed_windows_resources() {}
