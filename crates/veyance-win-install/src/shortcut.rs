use std::path::Path;

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::io::ErrorKind;
    use std::path::{Path, PathBuf};
    use std::ptr;

    use windows_sys::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows_sys::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows_sys::core::{GUID, HRESULT, PCWSTR};

    use crate::product::{
        EXE_NAME, desktop_shortcut_path, os_to_wide_null, start_menu_shortcut_path, to_wide_null,
    };

    const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_C000_000000000046);
    const IID_ISHELL_LINK_W: GUID = GUID::from_u128(0x000214F9_0000_0000_C000_000000000046);
    const IID_IPERSIST_FILE: GUID = GUID::from_u128(0x0000010B_0000_0000_C000_000000000046);

    #[repr(C)]
    struct IShellLinkWVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_path: *const c_void,
        get_id_list: *const c_void,
        set_id_list: *const c_void,
        get_description: *const c_void,
        set_description: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
        get_working_directory: *const c_void,
        set_working_directory: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
        get_arguments: *const c_void,
        set_arguments: *const c_void,
        get_hotkey: *const c_void,
        set_hotkey: *const c_void,
        get_show_cmd: *const c_void,
        set_show_cmd: *const c_void,
        get_icon_location: *const c_void,
        set_icon_location: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
        set_relative_path: *const c_void,
        resolve: *const c_void,
        set_path: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
    }

    #[repr(C)]
    struct IShellLinkW {
        vtbl: *const IShellLinkWVtbl,
    }

    #[repr(C)]
    struct IPersistFileVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_class_id: *const c_void,
        is_dirty: *const c_void,
        load: *const c_void,
        save: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
        save_completed: *const c_void,
        get_cur_file: *const c_void,
    }

    #[repr(C)]
    struct IPersistFile {
        vtbl: *const IPersistFileVtbl,
    }

    struct ComGuard(bool);

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    fn init_com() -> Result<ComGuard, String> {
        let hr = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        if hr == S_OK || hr == S_FALSE {
            Ok(ComGuard(true))
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(ComGuard(false))
        } else {
            Err(format!("CoInitializeEx failed with HRESULT 0x{hr:08x}"))
        }
    }

    fn write_lnk(
        link_path: &Path,
        target: &Path,
        workdir: &Path,
        description: &str,
    ) -> Result<(), String> {
        if let Some(parent) = link_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
        }
        let _com = init_com()?;
        let mut raw_link: *mut c_void = ptr::null_mut();
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_SHELL_LINK,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ISHELL_LINK_W,
                &mut raw_link,
            )
        };
        if hr < 0 || raw_link.is_null() {
            return Err(format!(
                "CoCreateInstance(ShellLink) failed with HRESULT 0x{hr:08x}"
            ));
        }
        let link = raw_link.cast::<IShellLinkW>();
        let result = (|| -> Result<(), String> {
            let vtbl = unsafe { &*(*link).vtbl };
            let target_w = os_to_wide_null(target.as_os_str());
            let workdir_w = os_to_wide_null(workdir.as_os_str());
            let desc_w = to_wide_null(description);
            let link_w = os_to_wide_null(link_path.as_os_str());

            let hr = unsafe { (vtbl.set_path)(raw_link, target_w.as_ptr()) };
            if hr < 0 {
                return Err(format!("IShellLinkW::SetPath failed: 0x{hr:08x}"));
            }
            let hr = unsafe { (vtbl.set_working_directory)(raw_link, workdir_w.as_ptr()) };
            if hr < 0 {
                return Err(format!(
                    "IShellLinkW::SetWorkingDirectory failed: 0x{hr:08x}"
                ));
            }
            let hr = unsafe { (vtbl.set_description)(raw_link, desc_w.as_ptr()) };
            if hr < 0 {
                return Err(format!("IShellLinkW::SetDescription failed: 0x{hr:08x}"));
            }
            let hr = unsafe { (vtbl.set_icon_location)(raw_link, target_w.as_ptr(), 0) };
            if hr < 0 {
                return Err(format!("IShellLinkW::SetIconLocation failed: 0x{hr:08x}"));
            }

            let mut raw_persist: *mut c_void = ptr::null_mut();
            let hr =
                unsafe { (vtbl.query_interface)(raw_link, &IID_IPERSIST_FILE, &mut raw_persist) };
            if hr < 0 || raw_persist.is_null() {
                return Err(format!("QueryInterface(IPersistFile) failed: 0x{hr:08x}"));
            }
            let persist = raw_persist.cast::<IPersistFile>();
            let save_hr = unsafe { ((*(*persist).vtbl).save)(raw_persist, link_w.as_ptr(), 1) };
            unsafe {
                ((*(*persist).vtbl).release)(raw_persist);
            }
            if save_hr < 0 {
                return Err(format!("IPersistFile::Save failed: 0x{save_hr:08x}"));
            }
            Ok(())
        })();
        unsafe {
            ((*(*link).vtbl).release)(raw_link);
        }
        result
    }

    fn remove_if_present(path: &Path) -> Result<(), String> {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("failed to remove {}: {e}", path.display())),
        }
    }

    pub fn create_shortcuts(root: &Path, desktop: bool) -> Result<(), String> {
        let exe = root.join(EXE_NAME);
        let workdir = std::env::var_os("USERPROFILE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| root.to_path_buf());
        if let Some(start_menu) = start_menu_shortcut_path() {
            write_lnk(&start_menu, &exe, &workdir, "Veyance Download Manager")?;
        }
        if desktop && let Some(desktop_link) = desktop_shortcut_path() {
            write_lnk(&desktop_link, &exe, &workdir, "Veyance Download Manager")?;
        }
        Ok(())
    }

    pub fn remove_shortcuts() -> Result<(), String> {
        if let Some(start_menu) = start_menu_shortcut_path() {
            remove_if_present(&start_menu)?;
        }
        if let Some(desktop_link) = desktop_shortcut_path() {
            remove_if_present(&desktop_link)?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;

    pub fn create_shortcuts(_root: &Path, _desktop: bool) -> Result<(), String> {
        Ok(())
    }

    pub fn remove_shortcuts() -> Result<(), String> {
        Ok(())
    }
}

pub fn create_shortcuts(root: &Path, desktop: bool) -> Result<(), String> {
    imp::create_shortcuts(root, desktop)
}

pub fn remove_shortcuts() -> Result<(), String> {
    imp::remove_shortcuts()
}
