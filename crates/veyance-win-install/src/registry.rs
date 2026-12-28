use std::path::Path;

#[cfg(windows)]
mod imp {
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WRITE, REG_BINARY, REG_DWORD,
        REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW,
        RegQueryValueExW, RegSetValueExW,
    };
    use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

    use crate::product::{APP_ID, APP_NAME, EXE_NAME, PUBLISHER, URL_SCHEME, to_wide_null};

    const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const STARTUP_APPROVED_SUBKEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    struct RegKey(HKEY);

    impl Drop for RegKey {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }

    fn create_hkcu_key(subkey: &str) -> Result<RegKey, String> {
        let wide = to_wide_null(subkey);
        let mut hkey: HKEY = ptr::null_mut();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide.as_ptr(),
                0,
                ptr::null(),
                0,
                KEY_WRITE,
                ptr::null(),
                &mut hkey,
                ptr::null_mut(),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!(
                "RegCreateKeyExW({subkey}) failed with code {status}"
            ));
        }
        Ok(RegKey(hkey))
    }

    fn set_sz(key: &RegKey, name: &str, value: &str) -> Result<(), String> {
        let wide_name = to_wide_null(name);
        let wide_val = to_wide_null(value);
        let byte_len = (wide_val.len() * 2) as u32;
        let name_ptr = if name.is_empty() {
            ptr::null()
        } else {
            wide_name.as_ptr()
        };
        let status = unsafe {
            RegSetValueExW(
                key.0,
                name_ptr,
                0,
                REG_SZ,
                wide_val.as_ptr().cast::<u8>(),
                byte_len,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW({name}) failed with code {status}"));
        }
        Ok(())
    }

    fn set_dword(key: &RegKey, name: &str, value: u32) -> Result<(), String> {
        let wide_name = to_wide_null(name);
        let bytes = value.to_le_bytes();
        let status = unsafe {
            RegSetValueExW(
                key.0,
                wide_name.as_ptr(),
                0,
                REG_DWORD,
                bytes.as_ptr(),
                bytes.len() as u32,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW({name}) failed with code {status}"));
        }
        Ok(())
    }

    fn delete_hkcu_tree(subkey: &str) -> Result<(), String> {
        let wide = to_wide_null(subkey);
        let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide.as_ptr()) };
        if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
            return Err(format!(
                "RegDeleteTreeW({subkey}) failed with code {status}"
            ));
        }
        Ok(())
    }

    fn open_hkcu_key(subkey: &str, access: u32) -> Result<Option<RegKey>, String> {
        let wide = to_wide_null(subkey);
        let mut hkey: HKEY = ptr::null_mut();
        let status =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide.as_ptr(), 0, access, &mut hkey) };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if status != ERROR_SUCCESS {
            return Err(format!("RegOpenKeyExW({subkey}) failed with code {status}"));
        }
        Ok(Some(RegKey(hkey)))
    }

    fn delete_hkcu_value(subkey: &str, name: &str) -> Result<(), String> {
        let Some(key) = open_hkcu_key(subkey, KEY_SET_VALUE)? else {
            return Ok(());
        };
        let wide_name = to_wide_null(name);
        let name_ptr = if name.is_empty() {
            ptr::null()
        } else {
            wide_name.as_ptr()
        };
        let status = unsafe { RegDeleteValueW(key.0, name_ptr) };
        if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
            return Err(format!(
                "RegDeleteValueW({subkey}\\{name}) failed with code {status}"
            ));
        }
        Ok(())
    }

    fn query_value(key: &RegKey, name: &str) -> Option<(u32, Vec<u8>)> {
        let wide_name = to_wide_null(name);
        let name_ptr = if name.is_empty() {
            ptr::null()
        } else {
            wide_name.as_ptr()
        };
        let mut val_type: u32 = 0;
        let mut byte_len: u32 = 0;
        let status = unsafe {
            RegQueryValueExW(
                key.0,
                name_ptr,
                ptr::null(),
                &mut val_type,
                ptr::null_mut(),
                &mut byte_len,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        if byte_len == 0 {
            return Some((val_type, Vec::new()));
        }
        let mut buf = vec![0u8; byte_len as usize];
        let status = unsafe {
            RegQueryValueExW(
                key.0,
                name_ptr,
                ptr::null(),
                &mut val_type,
                buf.as_mut_ptr(),
                &mut byte_len,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        buf.truncate(byte_len as usize);
        Some((val_type, buf))
    }

    pub fn is_launch_at_login_enabled() -> bool {
        let Ok(Some(run_key)) = open_hkcu_key(RUN_SUBKEY, KEY_QUERY_VALUE) else {
            return false;
        };
        let Some((val_type, buf)) = query_value(&run_key, APP_NAME) else {
            return false;
        };
        if val_type != REG_SZ || buf.len() <= 2 {
            return false;
        }
        let units: Vec<u16> = buf
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&chunk| u16::from_le_bytes(chunk))
            .collect();
        let first_nul = units.iter().position(|&u| u == 0).unwrap_or(units.len());
        let decoded = String::from_utf16_lossy(&units[..first_nul]);
        if decoded.trim().is_empty() {
            return false;
        }
        if let Ok(Some(approved_key)) = open_hkcu_key(STARTUP_APPROVED_SUBKEY, KEY_QUERY_VALUE)
            && let Some((approved_type, approved_buf)) = query_value(&approved_key, APP_NAME)
            && approved_type == REG_BINARY
            && !approved_buf.is_empty()
            && (approved_buf[0] & 1) == 1
        {
            return false;
        }
        true
    }

    pub fn set_launch_at_login(enabled: bool) -> Result<(), String> {
        if enabled {
            let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
            let raw = exe.to_string_lossy();
            let cleaned = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
            let cmd = format!("\"{cleaned}\"");
            let run_key = create_hkcu_key(RUN_SUBKEY)?;
            set_sz(&run_key, APP_NAME, &cmd)?;
            let _ = delete_hkcu_value(STARTUP_APPROVED_SUBKEY, APP_NAME);
        } else {
            delete_hkcu_value(RUN_SUBKEY, APP_NAME)?;
            let _ = delete_hkcu_value(STARTUP_APPROVED_SUBKEY, APP_NAME);
        }
        Ok(())
    }

    fn dir_size_kib(root: &Path) -> u32 {
        let mut total_bytes: u64 = 0;
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if meta.is_dir() {
                    stack.push(entry.path());
                } else {
                    total_bytes = total_bytes.saturating_add(meta.len());
                }
            }
        }
        let kib = total_bytes.div_ceil(1024);
        u32::try_from(kib).unwrap_or(u32::MAX)
    }

    fn notify_associations_changed() {
        unsafe {
            SHChangeNotify(
                SHCNE_ASSOCCHANGED as i32,
                SHCNF_IDLIST,
                ptr::null(),
                ptr::null(),
            );
        }
    }

    pub fn register_uninstall_and_protocol(root: &Path, version: &str) -> Result<(), String> {
        let exe = root.join(EXE_NAME);
        let exe_str = exe.display().to_string();
        let root_str = root.display().to_string();

        let uninstall_subkey =
            format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{APP_ID}");
        let uninstall = create_hkcu_key(&uninstall_subkey)?;
        set_sz(&uninstall, "DisplayName", APP_NAME)?;
        set_sz(&uninstall, "DisplayVersion", version)?;
        set_sz(&uninstall, "Publisher", PUBLISHER)?;
        set_sz(&uninstall, "DisplayIcon", &format!("{exe_str},0"))?;
        set_sz(&uninstall, "InstallLocation", &root_str)?;
        set_dword(&uninstall, "EstimatedSize", dir_size_kib(root))?;
        set_sz(
            &uninstall,
            "UninstallString",
            &format!("\"{exe_str}\" --uninstall"),
        )?;
        set_dword(&uninstall, "NoModify", 1)?;
        set_dword(&uninstall, "NoRepair", 1)?;

        let scheme_root = format!(r"Software\Classes\{URL_SCHEME}");
        let scheme = create_hkcu_key(&scheme_root)?;
        set_sz(&scheme, "", &format!("URL:{APP_NAME} Protocol"))?;
        set_sz(&scheme, "URL Protocol", "")?;

        let icon_key = create_hkcu_key(&format!(r"{scheme_root}\DefaultIcon"))?;
        set_sz(&icon_key, "", &format!("\"{exe_str}\",0"))?;

        let cmd_key = create_hkcu_key(&format!(r"{scheme_root}\shell\open\command"))?;
        set_sz(&cmd_key, "", &format!("\"{exe_str}\" \"%1\""))?;

        notify_associations_changed();
        Ok(())
    }

    pub fn unregister_all() -> Result<(), String> {
        let uninstall_subkey =
            format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{APP_ID}");
        let scheme_root = format!(r"Software\Classes\{URL_SCHEME}");
        delete_hkcu_tree(&uninstall_subkey)?;
        delete_hkcu_tree(&scheme_root)?;
        let _ = set_launch_at_login(false);
        notify_associations_changed();
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;

    pub fn register_uninstall_and_protocol(_root: &Path, _version: &str) -> Result<(), String> {
        Ok(())
    }

    pub fn unregister_all() -> Result<(), String> {
        Ok(())
    }

    pub fn is_launch_at_login_enabled() -> bool {
        false
    }

    pub fn set_launch_at_login(_enabled: bool) -> Result<(), String> {
        Ok(())
    }
}

pub fn register_uninstall_and_protocol(root: &Path, version: &str) -> Result<(), String> {
    imp::register_uninstall_and_protocol(root, version)
}

pub fn unregister_all() -> Result<(), String> {
    imp::unregister_all()
}

pub fn is_launch_at_login_enabled() -> bool {
    imp::is_launch_at_login_enabled()
}

pub fn set_launch_at_login(enabled: bool) -> Result<(), String> {
    imp::set_launch_at_login(enabled)
}
