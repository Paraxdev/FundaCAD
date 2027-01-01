//! Every file dialog is made here, so that it belongs to a window and cannot hide behind it. On a phone it is the
//! system's file picker behind the same calls.

use std::path::Path;

use gpui::AsyncWindowContext;

use crate::i18n::{t, tr};
use crate::overlay::{self, Choice};

/// Windows disables the owner while the dialog is open, macOS shows it as a sheet on it, a Linux portal keeps it
/// above it. Make it outside any await, the parent is a raw handle.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn file_dialog(window: &gpui::Window) -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new().set_parent(window)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn file_dialog(_window: &gpui::Window) -> picker::AsyncFileDialog {
    picker::AsyncFileDialog::default()
}

#[cfg(test)]
thread_local!(static PICKS: std::cell::RefCell<Option<async_channel::Receiver<std::path::PathBuf>>> = const { std::cell::RefCell::new(None) });

/// Tests never open the system's dialog, what is sent here is what the person picks in Open and the save dialogs to
/// come.
#[cfg(test)]
pub fn script_picks() -> async_channel::Sender<std::path::PathBuf> {
    let (tx, rx) = async_channel::unbounded();
    PICKS.set(Some(rx));
    tx
}

#[cfg(test)]
pub async fn scripted_pick() -> Option<std::path::PathBuf> {
    let picks = PICKS.with_borrow(Clone::clone)?;
    picks.recv().await.ok()
}

/// Whether `path` may be written. The dialog asked about the name that was `picked`, so a file already there is asked
/// about here when the extension was added after it.
pub async fn may_replace(picked: &Path, path: &Path, cx: &mut AsyncWindowContext) -> bool {
    if picked == path || !path.exists() {
        return true;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let choices = vec![Choice::danger(t("shortcuts.replace")).icon("save"), Choice::plain(t("common.cancel"))];
    let question = tr!("files.replaceAsk", name = name);
    let Ok(answer) = cx.update(|window, cx| overlay::confirm(window, cx, question, choices)) else { return false };
    answer.recv().await.ok().flatten() == Some(0)
}

/// Writes beside `path` first and moves it over, so a failed write leaves the file that was there whole.
pub fn write_whole(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.tmp"));
    std::fs::write(&temp, bytes).and_then(|_| std::fs::rename(&temp, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// A phone's picker has no title, no start folder and no filter by extension. Callers check what was picked.
#[cfg(any(target_os = "android", target_os = "ios"))]
mod picker {
    use std::path::{Path, PathBuf};

    #[derive(Default)]
    pub struct AsyncFileDialog {
        name: String,
    }

    pub struct FileHandle(PathBuf);

    impl FileHandle {
        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl AsyncFileDialog {
        pub fn set_title(self, _title: impl Into<String>) -> Self {
            self
        }

        pub fn add_filter(self, _name: impl Into<String>, _exts: &[impl ToString]) -> Self {
            self
        }

        pub fn set_directory(self, _dir: impl AsRef<Path>) -> Self {
            self
        }

        pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
            self.name = name.into();
            self
        }

        pub async fn pick_file(self) -> Option<FileHandle> {
            crate::phone::files::pick(false).await.ok()?.into_iter().next().map(FileHandle)
        }

        pub async fn pick_files(self) -> Option<Vec<FileHandle>> {
            let picked = crate::phone::files::pick(true).await.ok()?;
            (!picked.is_empty()).then(|| picked.into_iter().map(FileHandle).collect())
        }

        /// A folder picked there is no path the app may read.
        pub async fn pick_folder(self) -> Option<FileHandle> {
            None
        }

        pub async fn save_file(self) -> Option<FileHandle> {
            crate::phone::files::create(&self.name).await.ok()?.into_iter().next().map(FileHandle)
        }
    }
}

#[cfg(test)]
#[path = "dialog_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "may_replace_tests.rs"]
mod may_replace_tests;
