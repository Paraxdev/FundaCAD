//! A document is replaced by rename, so the lock must outlive the file it protects.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) struct Guard {
    _file: File,
    #[cfg(unix)]
    path: Option<PathBuf>,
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

    let open = || {
        let mut options = File::options();
        options.write(true).share_mode(0);
        match std::fs::symlink_metadata(path) {
            Ok(meta) if !meta.is_file() => return Err(io::ErrorKind::InvalidInput.into()),
            Ok(meta) if meta.len() != 0 => {}
            Ok(_) => {
                options.custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                options.create_new(true).custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0);
            }
            Err(e) => return Err(e),
        }
        options.open(path)
    };
    let file = open().map_err(|e| {
        if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32)
            || matches!(e.kind(), io::ErrorKind::AlreadyExists | io::ErrorKind::NotFound)
        {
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

    if std::fs::symlink_metadata(path).is_ok_and(|meta| !meta.is_file()) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let file = File::options().write(true).create(true).truncate(false).open(path)?;
    file.try_lock()?;
    // The last owner may have unlinked this file between our open and lock.
    let meta = file.metadata()?;
    if meta.nlink() == 0 {
        return Err(io::ErrorKind::WouldBlock.into());
    }
    Ok(Guard { _file: file, path: (meta.len() == 0).then(|| path.to_owned()) })
}

#[cfg(unix)]
impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(path) = &self.path {
            let _ = std::fs::remove_file(path);
        }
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
