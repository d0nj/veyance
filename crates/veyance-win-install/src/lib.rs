pub mod product;
pub mod registry;
pub mod shortcut;
pub mod swap;

pub use product::{
    APP_ID, APP_NAME, EXE_NAME, PUBLISHER, URL_SCHEME, default_install_dir, desktop_shortcut_path,
    start_menu_shortcut_path,
};
pub use registry::{
    is_launch_at_login_enabled, register_uninstall_and_protocol, set_launch_at_login,
    unregister_all,
};
pub use shortcut::{create_shortcuts, remove_shortcuts};
pub use swap::{
    InstallLock, acquire_install_lock, beside, close_running_app, flush_binaries, is_app_running,
    launch_detached, prewarm_first_start, raw_command_line, remove_dir_best_effort,
    swap_install_dir, uninstall_self,
};
