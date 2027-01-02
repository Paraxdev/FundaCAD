//! A document is replaced by rename, so the lock must outlive the file it protects.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) struct Guard {
    _file: File,
    #[cfg(unix)]
    path: PathBuf,
}

pub(super) fn beside(target: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(".fundacad-lock");
    target.with_file_name(name)
}

#[cfg(windows)]
fn take(path: &Path) -> io::Result<Guard> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Foundation::ERROR_SHARING_VIOLATION;
    use windows::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;

    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0)
        .open(path)
        .map_err(|e| {
            if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32) {
                io::ErrorKind::WouldBlock.into()
            } else {
                e
            }
        })?;
    Ok(Guard { _file: file })
}

#[cfg(unix)]
fn take(path: &Path) -> io::Result<Guard> {
    use std::os::unix::fs::MetadataExt;

    let file = File::options().write(true).create(true).truncate(false).open(path)?;
    file.try_lock()?;
    // The last owner may have unlinked this file between our open and lock.
    if file.metadata()?.nlink() == 0 {
        return Err(io::ErrorKind::WouldBlock.into());
    }
    Ok(Guard { _file: file, path: path.to_owned() })
}

#[cfg(unix)]
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A share without locks still allows the usual save. Only a live writer calls for the conflict question.
pub(super) fn acquire(target: &Path) -> Result<Option<Guard>, ()> {
    if cfg!(target_os = "android") {
        return Ok(None);
    }
    let path = beside(target);
    let began = Instant::now();
    loop {
        match take(&path) {
            Ok(guard) => return Ok(Some(guard)),
            Err(e) if e.kind() != io::ErrorKind::WouldBlock => return Ok(None),
            Err(_) if began.elapsed() >= Duration::from_secs(2) => return Err(()),
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}
