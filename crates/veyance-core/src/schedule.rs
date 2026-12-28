use crate::model::{PostQueueAction, QueueSchedule};

pub fn local_hour_minute() -> (u8, u8) {
    #[cfg(windows)]
    {
        use std::mem::zeroed;
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;

        unsafe {
            let mut st: SYSTEMTIME = zeroed();
            GetLocalTime(&mut st);
            (st.wHour as u8, st.wMinute as u8)
        }
    }

    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mins_today = (secs / 60) % (24 * 60);
        ((mins_today / 60) as u8, (mins_today % 60) as u8)
    }
}

pub fn is_within_schedule(schedule: &QueueSchedule, hour: u8, minute: u8) -> bool {
    let now = (hour as u16) * 60 + (minute as u16);
    let start = (schedule.start_hour as u16) * 60 + (schedule.start_minute as u16);
    let end = (schedule.end_hour as u16) * 60 + (schedule.end_minute as u16);

    if start == end {
        return true;
    }
    if start < end {
        now >= start && now < end
    } else {
        now >= start || now < end
    }
}

pub fn execute_post_queue_action(action: PostQueueAction, queue_name: &str) -> Option<String> {
    match action {
        PostQueueAction::None => None,
        PostQueueAction::Notify => Some(format!("Queue \"{queue_name}\" completed all downloads")),
        PostQueueAction::Sleep => {
            #[cfg(windows)]
            {
                let _ = std::process::Command::new("rundll32.exe")
                    .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                    .spawn();
            }
            Some(format!(
                "Queue \"{queue_name}\" finished — putting system to sleep"
            ))
        }
        PostQueueAction::Shutdown => {
            #[cfg(windows)]
            {
                let _ = std::process::Command::new("shutdown")
                    .args(["/s", "/t", "60"])
                    .spawn();
            }
            Some(format!(
                "Queue \"{queue_name}\" finished — system shutdown scheduled in 60s"
            ))
        }
    }
}
