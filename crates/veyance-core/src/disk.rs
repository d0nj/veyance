use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sha2::{Digest, Sha256, Sha512};
use tokio::sync::watch;

use crate::filename::unique_destination;

pub const WRITE_BUFFER_BYTES: usize = 128 * 1024;

#[derive(Clone)]
pub struct PositionalFile {
    file: Arc<File>,
}

impl PositionalFile {
    pub fn open_or_create(path: &Path, total_bytes: Option<u64>) -> io::Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let existed = path.exists();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;

        if !existed {
            mark_sparse(&file);
        }

        if let Some(total) = total_bytes {
            let current_len = file.metadata()?.len();
            if current_len != total {
                file.set_len(total)?;
            }
        }

        Ok(Self {
            file: Arc::new(file),
        })
    }

    pub fn set_len(&self, len: u64) -> io::Result<()> {
        self.file.set_len(len)
    }

    pub fn write_all_at(&self, mut offset: u64, mut buf: &[u8]) -> io::Result<()> {
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileExt;
            while !buf.is_empty() {
                match self.file.seek_write(buf, offset) {
                    Ok(0) => {
                        return Err(io::Error::new(
                            io::ErrorKind::WriteZero,
                            "failed to write whole buffer",
                        ));
                    }
                    Ok(written) => {
                        buf = &buf[written..];
                        offset += written as u64;
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::FileExt;
            while !buf.is_empty() {
                match self.file.write_at(buf, offset) {
                    Ok(0) => {
                        return Err(io::Error::new(
                            io::ErrorKind::WriteZero,
                            "failed to write whole buffer",
                        ));
                    }
                    Ok(written) => {
                        buf = &buf[written..];
                        offset += written as u64;
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        }
    }

    pub fn sync_all(&self) -> io::Result<()> {
        self.file.sync_all()
    }
}

#[cfg(windows)]
fn mark_sparse(file: &File) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::FSCTL_SET_SPARSE;

    let mut bytes_returned = 0u32;
    unsafe {
        let _ = DeviceIoControl(
            file.as_raw_handle() as _,
            FSCTL_SET_SPARSE,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut bytes_returned,
            std::ptr::null_mut(),
        );
    }
}

#[cfg(not(windows))]
fn mark_sparse(_file: &File) {}

pub struct CoalescingWriter {
    file: PositionalFile,
    flushed_offset: u64,
    buf: Vec<u8>,
}

impl CoalescingWriter {
    pub fn new(file: PositionalFile, start_offset: u64) -> Self {
        Self {
            file,
            flushed_offset: start_offset,
            buf: Vec::with_capacity(WRITE_BUFFER_BYTES),
        }
    }

    pub fn flushed_position(&self) -> u64 {
        self.flushed_offset
    }

    pub fn live_position(&self) -> u64 {
        self.flushed_offset + self.buf.len() as u64
    }

    pub fn reset_offset(&mut self, offset: u64) {
        self.buf.clear();
        self.flushed_offset = offset;
    }

    pub async fn write(&mut self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            let space = WRITE_BUFFER_BYTES.saturating_sub(self.buf.len());
            if space == 0 {
                self.flush().await?;
                continue;
            }
            let take = data.len().min(space);
            self.buf.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buf.len() >= WRITE_BUFFER_BYTES {
                self.flush().await?;
            }
        }
        Ok(())
    }

    pub async fn flush(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let mut chunk = std::mem::take(&mut self.buf);
        let file = self.file.clone();
        let offset = self.flushed_offset;
        let len = chunk.len() as u64;

        let (result, returned) = tokio::task::spawn_blocking(move || {
            let res = file.write_all_at(offset, &chunk);
            if res.is_ok() {
                chunk.clear();
            }
            (res, chunk)
        })
        .await
        .map_err(io::Error::other)?;

        self.buf = returned;
        result?;
        self.flushed_offset += len;
        Ok(())
    }
}

pub fn finalize_part(part_path: &Path, final_path: &Path) -> io::Result<PathBuf> {
    let dir = final_path.parent().unwrap_or_else(|| Path::new("."));
    let base_name = final_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download.bin");

    if !dir.as_os_str().is_empty() {
        std::fs::create_dir_all(dir)?;
    }

    let mut target = if final_path.exists() {
        unique_destination(dir, base_name)
    } else {
        final_path.to_path_buf()
    };

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{
            ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, ERROR_SHARING_VIOLATION,
        };
        use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

        let src_wide: Vec<u16> = part_path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        for _collision_try in 0..16 {
            let dst_wide: Vec<u16> = target
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();

            let mut last_err = None;
            let mut need_new_name = false;

            for attempt in 0..6u32 {
                let ok = unsafe { MoveFileExW(src_wide.as_ptr(), dst_wide.as_ptr(), 0) };
                if ok != 0 {
                    return Ok(target);
                }
                let err = io::Error::last_os_error();
                let code = err.raw_os_error().unwrap_or(0) as u32;
                if code == ERROR_FILE_EXISTS || code == ERROR_ALREADY_EXISTS {
                    need_new_name = true;
                    break;
                }
                if (code == ERROR_SHARING_VIOLATION || code == ERROR_ACCESS_DENIED) && attempt < 5 {
                    let delay = 50 + (attempt as u64) * 20;
                    std::thread::sleep(Duration::from_millis(delay.min(150)));
                    continue;
                }
                last_err = Some(err);
                break;
            }

            if need_new_name {
                target = unique_destination(dir, base_name);
                continue;
            }
            if let Some(err) = last_err {
                return Err(err);
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not allocate non-colliding final filename",
        ))
    }

    #[cfg(not(windows))]
    {
        for _ in 0..16 {
            match std::fs::hard_link(part_path, &target) {
                Ok(()) => {
                    let _ = std::fs::remove_file(part_path);
                    return Ok(target);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    target = unique_destination(dir, base_name);
                }
                Err(_) => {
                    std::fs::rename(part_path, &target)?;
                    return Ok(target);
                }
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not allocate non-colliding final filename",
        ))
    }
}

pub fn compute_hash_file(
    path: &Path,
    algorithm: &str,
    cancel_rx: &watch::Receiver<bool>,
) -> io::Result<Option<String>> {
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; WRITE_BUFFER_BYTES];

    if algorithm.eq_ignore_ascii_case("SHA-512") {
        let mut hasher = Sha512::new();
        loop {
            if *cancel_rx.borrow() {
                return Ok(None);
            }
            let read = file.read(&mut buf)?;
            if read == 0 {
                break;
            }
            hasher.update(&buf[..read]);
        }
        let digest = hasher.finalize();
        Ok(Some(hex_lower(&digest)))
    } else {
        let mut hasher = Sha256::new();
        loop {
            if *cancel_rx.borrow() {
                return Ok(None);
            }
            let read = file.read(&mut buf)?;
            if read == 0 {
                break;
            }
            hasher.update(&buf[..read]);
        }
        let digest = hasher.finalize();
        Ok(Some(hex_lower(&digest)))
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}
