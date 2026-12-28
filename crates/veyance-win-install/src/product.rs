use std::ffi::OsStr;
use std::path::PathBuf;

pub const APP_ID: &str = "dev.veyance.app";
pub const APP_NAME: &str = "Veyance";
pub const PUBLISHER: &str = "Veyance";
pub const EXE_NAME: &str = "veyance.exe";
pub const URL_SCHEME: &str = "veyance";

pub fn default_install_dir() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| String::from("LOCALAPPDATA environment variable is not set"))?;
    Ok(PathBuf::from(local).join("Programs").join(APP_NAME))
}

pub fn start_menu_shortcut_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA").filter(|v| !v.is_empty())?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join(format!("{APP_NAME}.lnk")),
    )
}

pub fn desktop_shortcut_path() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty())?;
    Some(
        PathBuf::from(profile)
            .join("Desktop")
            .join(format!("{APP_NAME}.lnk")),
    )
}

#[cfg(windows)]
pub(crate) fn to_wide_null(value: &str) -> Vec<u16> {
    let mut wide = Vec::with_capacity(value.len() + 1);
    wide.extend(value.encode_utf16());
    wide.push(0);
    wide
}

#[cfg(windows)]
pub(crate) fn os_to_wide_null(value: &OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;

    let mut wide: Vec<u16> = value.encode_wide().collect();
    wide.push(0);
    wide
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub(crate) fn to_wide_null(_value: &str) -> Vec<u16> {
    Vec::new()
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub(crate) fn os_to_wide_null(_value: &OsStr) -> Vec<u16> {
    Vec::new()
}
