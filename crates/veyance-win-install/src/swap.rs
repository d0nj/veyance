#[cfg(windows)]
mod imp {
    use std::ffi::OsString;
    use std::fs::OpenOptions;
    use std::io::ErrorKind;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::ptr;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, GENERIC_READ, GENERIC_WRITE,
        GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_HIDDEN, FILE_FLAG_DELETE_ON_CLOSE, OPEN_ALWAYS,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Environment::GetCommandLineW;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
        QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
    };
    use windows_sys::core::BOOL;

    use crate::product::{EXE_NAME, os_to_wide_null};
    use crate::{registry, shortcut};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_SUSPENDED: u32 = 0x0000_0004;
    const DETACHED_PROCESS: u32 = 0x0000_0008;

    pub struct InstallLock {
        handle: HANDLE,
    }

    unsafe impl Send for InstallLock {}

    impl Drop for InstallLock {
        fn drop(&mut self) {
            if !self.handle.is_null() && self.handle != INVALID_HANDLE_VALUE {
                unsafe {
                    CloseHandle(self.handle);
                }
            }
        }
    }

    pub fn beside(root: &Path, suffix: &str) -> PathBuf {
        let folder = root.file_name().unwrap_or_default();
        let mut name = OsString::with_capacity(folder.len() + suffix.len() + 2);
        name.push(".");
        name.push(folder);
        name.push(".");
        name.push(suffix);
        root.parent().unwrap_or(root).join(name)
    }

    pub fn acquire_install_lock(root: &Path) -> Result<InstallLock, String> {
        if let Some(parent) = root.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
        }
        let lock_path = beside(root, "install.lock");
        let wide = os_to_wide_null(lock_path.as_os_str());
        for attempt in 0..50 {
            let handle = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    ptr::null(),
                    OPEN_ALWAYS,
                    FILE_ATTRIBUTE_HIDDEN | FILE_FLAG_DELETE_ON_CLOSE,
                    ptr::null_mut(),
                )
            };
            if handle != INVALID_HANDLE_VALUE {
                return Ok(InstallLock { handle });
            }
            let err = unsafe { GetLastError() };
            if err == ERROR_SHARING_VIOLATION && attempt < 49 {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            return Err(format!(
                "another installation is in progress ({}; Win32 error {err})",
                lock_path.display()
            ));
        }
        Err(format!(
            "failed to acquire install lock {}",
            lock_path.display()
        ))
    }

    fn normalize_path_key(path: &Path) -> String {
        let s = path.to_string_lossy();
        let trimmed = s.strip_prefix(r"\\?\").unwrap_or(&s);
        trimmed.trim_end_matches(['\\', '/']).to_ascii_lowercase()
    }

    fn process_image_path(pid: u32) -> Option<PathBuf> {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) };
        unsafe {
            CloseHandle(handle);
        }
        if ok == 0 || len == 0 {
            return None;
        }
        buf.truncate(len as usize);
        Some(PathBuf::from(String::from_utf16_lossy(&buf)))
    }

    fn find_running_pids(root: &Path) -> Vec<u32> {
        let target_key = normalize_path_key(&root.join(EXE_NAME));
        let self_pid = std::process::id();
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut pids = Vec::new();
        let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) };
        while ok != 0 {
            let pid = entry.th32ProcessID;
            if pid != 0
                && pid != self_pid
                && let Some(img) = process_image_path(pid)
                && normalize_path_key(&img) == target_key
            {
                pids.push(pid);
            }
            ok = unsafe { Process32NextW(snapshot, &mut entry) };
        }
        unsafe {
            CloseHandle(snapshot);
        }
        pids
    }

    pub fn is_app_running(root: &Path) -> bool {
        !find_running_pids(root).is_empty()
    }

    unsafe extern "system" fn enum_close_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let pids = unsafe { &*(lparam as *const Vec<u32>) };
        let mut win_pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut win_pid);
        }
        if pids.contains(&win_pid) {
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
        1
    }

    pub fn close_running_app(root: &Path, timeout: Duration) -> bool {
        let pids = find_running_pids(root);
        if pids.is_empty() {
            return true;
        }
        unsafe {
            EnumWindows(
                Some(enum_close_windows),
                (&pids as *const Vec<u32>) as LPARAM,
            );
        }
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if find_running_pids(root).is_empty() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        for pid in find_running_pids(root) {
            let handle = unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid) };
            if !handle.is_null() {
                unsafe {
                    TerminateProcess(handle, 1);
                    WaitForSingleObject(handle, 2000);
                    CloseHandle(handle);
                }
            }
        }
        find_running_pids(root).is_empty()
    }

    fn is_dir_hold_error(err: &std::io::Error) -> bool {
        matches!(
            err.raw_os_error(),
            Some(code) if code == ERROR_ACCESS_DENIED as i32 || code == ERROR_SHARING_VIOLATION as i32
        )
    }

    fn rename_with_retry(
        from: &Path,
        to: &Path,
        fast_tries: usize,
        slow_tries: usize,
    ) -> std::io::Result<()> {
        let total = fast_tries + slow_tries;
        for attempt in 0..=total {
            match std::fs::rename(from, to) {
                Ok(()) => return Ok(()),
                Err(e) if attempt == total => return Err(e),
                Err(_) => {
                    let delay = if attempt < fast_tries { 10 } else { 200 };
                    std::thread::sleep(Duration::from_millis(delay));
                }
            }
        }
        Err(std::io::Error::other("rename failed"))
    }

    fn is_preserved_state_file(name: &std::ffi::OsStr) -> bool {
        let lower = name.to_string_lossy().to_ascii_lowercase();
        lower == "state.json" || lower.starts_with("state.json.")
    }

    fn restore_preserved_state_files(old: &Path, root: &Path) {
        let Ok(entries) = std::fs::read_dir(old) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if is_preserved_state_file(&name) {
                let dst = root.join(&name);
                if !dst.exists() {
                    let _ = std::fs::rename(entry.path(), dst);
                }
            }
        }
    }

    fn replace_in_place(staging: &Path, root: &Path, old: &Path) -> Result<(), String> {
        std::fs::create_dir_all(old)
            .map_err(|e| format!("failed to create backup dir {}: {e}", old.display()))?;
        let mut moved_old: Vec<OsString> = Vec::new();
        let existing = std::fs::read_dir(root)
            .map_err(|e| format!("failed to read {}: {e}", root.display()))?;
        for entry in existing.flatten() {
            let name = entry.file_name();
            if is_preserved_state_file(&name) {
                continue;
            }
            let src = entry.path();
            let dst = old.join(&name);
            if let Err(e) = rename_with_retry(&src, &dst, 10, 10) {
                for prev in moved_old.into_iter().rev() {
                    let _ = std::fs::rename(old.join(&prev), root.join(&prev));
                }
                return Err(format!("failed to evacuate {}: {e}", src.display()));
            }
            moved_old.push(name);
        }

        let mut moved_new: Vec<OsString> = Vec::new();
        let staged = std::fs::read_dir(staging)
            .map_err(|e| format!("failed to read staging {}: {e}", staging.display()))?;
        for entry in staged.flatten() {
            let name = entry.file_name();
            let src = entry.path();
            let dst = root.join(&name);
            if let Err(e) = rename_with_retry(&src, &dst, 10, 10) {
                for prev in moved_new.into_iter().rev() {
                    let _ = std::fs::rename(root.join(&prev), staging.join(&prev));
                }
                for prev in moved_old.into_iter().rev() {
                    let _ = std::fs::rename(old.join(&prev), root.join(&prev));
                }
                return Err(format!("failed to install {}: {e}", src.display()));
            }
            moved_new.push(name);
        }
        Ok(())
    }

    pub fn remove_dir_best_effort(path: &Path) -> bool {
        if !path.exists() {
            return true;
        }
        if std::fs::remove_dir_all(path).is_ok() {
            return true;
        }
        let mut stack = vec![path.to_path_buf()];
        while let Some(dir) = stack.pop() {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if let Ok(meta) = entry.metadata() {
                        let mut perms = meta.permissions();
                        if perms.readonly() {
                            #[allow(clippy::permissions_set_readonly_false)]
                            perms.set_readonly(false);
                            let _ = std::fs::set_permissions(&p, perms);
                        }
                        if meta.is_dir() {
                            stack.push(p);
                        }
                    }
                }
            }
        }
        std::fs::remove_dir_all(path).is_ok()
    }

    fn sweep_stale_siblings(root: &Path) {
        let Some(parent) = root.parent() else {
            return;
        };
        let Some(folder) = root.file_name().and_then(|n| n.to_str()) else {
            return;
        };
        let old_prefix = format!(".{folder}.old-").to_ascii_lowercase();
        let setup_prefix = format!(".{folder}.setup-").to_ascii_lowercase();
        let Ok(entries) = std::fs::read_dir(parent) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with(&old_prefix) || name.starts_with(&setup_prefix) {
                remove_dir_best_effort(&entry.path());
            }
        }
    }

    pub fn swap_install_dir(staging: &Path, root: &Path) -> Result<(), String> {
        let old = beside(root, &format!("old-{}", std::process::id()));
        if old.exists() {
            remove_dir_best_effort(&old);
        }

        let had_root = root.exists();
        if had_root {
            match rename_with_retry(root, &old, 30, 15) {
                Ok(()) => {
                    if let Err(e) = rename_with_retry(staging, root, 10, 15) {
                        let _ = rename_with_retry(&old, root, 10, 15);
                        return Err(format!(
                            "failed to move staged files into {}: {e}",
                            root.display()
                        ));
                    }
                    restore_preserved_state_files(&old, root);
                    remove_dir_best_effort(&old);
                }
                Err(e) if is_dir_hold_error(&e) && root.is_dir() => {
                    replace_in_place(staging, root, &old)?;
                    remove_dir_best_effort(&old);
                    remove_dir_best_effort(staging);
                }
                Err(e) => {
                    return Err(format!("failed to replace {}: {e}", root.display()));
                }
            }
        } else {
            rename_with_retry(staging, root, 10, 15)
                .map_err(|e| format!("failed to move staged files into {}: {e}", root.display()))?;
        }

        sweep_stale_siblings(root);
        Ok(())
    }

    pub fn flush_binaries(root: &Path) -> Result<usize, String> {
        let mut count = 0usize;
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let entries = std::fs::read_dir(&dir)
                .map_err(|e| format!("failed to read {}: {e}", dir.display()))?;
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if meta.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("dll")
                }) {
                    let file = OpenOptions::new()
                        .write(true)
                        .open(&path)
                        .map_err(|e| format!("failed to open {} for flush: {e}", path.display()))?;
                    file.sync_all()
                        .map_err(|e| format!("failed to flush {}: {e}", path.display()))?;
                    count += 1;
                }
            }
        }
        Ok(count)
    }

    pub fn prewarm_first_start(exe: &Path) -> Result<(), String> {
        let mut child = Command::new(exe)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("failed to prewarm {}: {e}", exe.display()))?;
        let _ = child.kill();
        let _ = child.wait();
        Ok(())
    }

    pub fn launch_detached(exe: &Path) -> Result<u32, String> {
        let workdir = std::env::var_os("USERPROFILE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| exe.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let child = Command::new(exe)
            .current_dir(workdir)
            .env_remove("__COMPAT_LAYER")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(DETACHED_PROCESS)
            .spawn()
            .map_err(|e| format!("failed to launch {}: {e}", exe.display()))?;
        Ok(child.id())
    }

    pub fn raw_command_line() -> Option<String> {
        let ptr = unsafe { GetCommandLineW() };
        if ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        unsafe {
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            Some(String::from_utf16_lossy(slice))
        }
    }

    fn is_installed_directory(exe: &Path, root: &Path) -> bool {
        let is_exe_name = exe
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(EXE_NAME));
        if !is_exe_name || root.parent().is_none() {
            return false;
        }
        let root_lower = normalize_path_key(root);
        !(root_lower.ends_with(r"\target\debug") || root_lower.ends_with(r"\target\release"))
    }

    pub fn uninstall_self() -> Result<(), String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("failed to resolve current executable: {e}"))?;
        let root = exe
            .parent()
            .ok_or_else(|| String::from("executable has no parent directory"))?;

        close_running_app(root, Duration::from_secs(5));
        shortcut::remove_shortcuts()?;
        registry::unregister_all()?;

        if is_installed_directory(&exe, root) {
            for extra in ["LICENSE", "README.md"] {
                let p = root.join(extra);
                if let Err(e) = std::fs::remove_file(&p)
                    && e.kind() != ErrorKind::NotFound
                {
                    return Err(format!("failed to remove {}: {e}", p.display()));
                }
            }
            let has_state = root.join("state.json").exists();
            let root_str = root.display().to_string();
            let exe_str = exe.display().to_string();
            let script = if has_state {
                format!(
                    "ping 127.0.0.1 -n 2 > nul & del /F /Q \"{exe_str}\" & rmdir \"{root_str}\" 2>nul"
                )
            } else {
                format!("ping 127.0.0.1 -n 2 > nul & rmdir /S /Q \"{root_str}\"")
            };
            let workdir = std::env::var_os("TEMP")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\"));
            Command::new("cmd.exe")
                .args(["/C", &script])
                .current_dir(workdir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
                .spawn()
                .map_err(|e| format!("failed to schedule cleanup: {e}"))?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    pub struct InstallLock;

    pub fn beside(root: &Path, suffix: &str) -> PathBuf {
        let folder = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        root.parent()
            .unwrap_or(root)
            .join(format!(".{folder}.{suffix}"))
    }

    pub fn acquire_install_lock(_root: &Path) -> Result<InstallLock, String> {
        Ok(InstallLock)
    }

    pub fn is_app_running(_root: &Path) -> bool {
        false
    }

    pub fn close_running_app(_root: &Path, _timeout: Duration) -> bool {
        true
    }

    pub fn swap_install_dir(_staging: &Path, _root: &Path) -> Result<(), String> {
        Ok(())
    }

    pub fn flush_binaries(_root: &Path) -> Result<usize, String> {
        Ok(0)
    }

    pub fn prewarm_first_start(_exe: &Path) -> Result<(), String> {
        Ok(())
    }

    pub fn launch_detached(_exe: &Path) -> Result<u32, String> {
        Ok(0)
    }

    pub fn raw_command_line() -> Option<String> {
        None
    }

    pub fn remove_dir_best_effort(path: &Path) -> bool {
        std::fs::remove_dir_all(path).is_ok() || !path.exists()
    }

    pub fn uninstall_self() -> Result<(), String> {
        Ok(())
    }
}

pub use imp::{
    InstallLock, acquire_install_lock, beside, close_running_app, flush_binaries, is_app_running,
    launch_detached, prewarm_first_start, raw_command_line, remove_dir_best_effort,
    swap_install_dir, uninstall_self,
};
