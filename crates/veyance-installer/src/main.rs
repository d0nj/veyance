#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
mod args;
#[cfg(target_os = "windows")]
mod install;
#[cfg(target_os = "windows")]
mod pages;
#[cfg(target_os = "windows")]
mod payload;

fn main() {
    #[cfg(target_os = "windows")]
    std::process::exit(install::run());
    #[cfg(not(target_os = "windows"))]
    eprintln!("veyance-setup is only supported on Windows.");
}
