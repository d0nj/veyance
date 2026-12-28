use crate::model::ProcessMemory;

pub fn read_process_memory() -> ProcessMemory {
    #[cfg(windows)]
    {
        use std::mem::{size_of, zeroed};
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;

        unsafe {
            let mut counters: PROCESS_MEMORY_COUNTERS_EX = zeroed();
            counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            let ok = K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut counters as *mut PROCESS_MEMORY_COUNTERS_EX as *mut _,
                counters.cb,
            );
            if ok != 0 {
                return ProcessMemory {
                    working_set_bytes: counters.WorkingSetSize as u64,
                    private_bytes: counters.PrivateUsage as u64,
                };
            }
        }
        ProcessMemory::default()
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(statm) = std::fs::read_to_string("/proc/self/statm") {
            let mut parts = statm.split_whitespace();
            let _size = parts.next();
            if let Some(rss_pages) = parts.next().and_then(|s| s.parse::<u64>().ok()) {
                let page_size = 4096u64;
                let rss = rss_pages.saturating_mul(page_size);
                return ProcessMemory {
                    working_set_bytes: rss,
                    private_bytes: rss,
                };
            }
        }
        ProcessMemory::default()
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    {
        ProcessMemory::default()
    }
}
