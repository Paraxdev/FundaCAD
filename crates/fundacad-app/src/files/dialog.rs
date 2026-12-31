//! Every file dialog is made here, so that it belongs to a window and cannot hide behind it. On Android it is the
//! system's file picker behind the same calls.

/// Windows disables the owner while the dialog is open, macOS shows it as a sheet on it, a Linux portal keeps it
/// above it. Make it outside any await, the parent is a raw handle.
#[cfg(not(target_os = "android"))]
pub fn file_dialog(window: &gpui::Window) -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new().set_parent(window)
}

#[cfg(target_os = "android")]
pub fn file_dialog(_window: &gpui::Window) -> picker::AsyncFileDialog {
    picker::AsyncFileDialog::default()
}

#[cfg(test)]
thread_local!(static SAVES: std::cell::RefCell<Option<async_channel::Receiver<std::path::PathBuf>>> = const { std::cell::RefCell::new(None) });

/// Tests never open the system's dialog, what is sent here is what the person picks in the save dialogs to come.
#[cfg(test)]
pub fn script_saves() -> async_channel::Sender<std::path::PathBuf> {
    let (tx, rx) = async_channel::unbounded();
    SAVES.set(Some(rx));
    tx
}

#[cfg(test)]
pub async fn scripted_save() -> Option<std::path::PathBuf> {
    let picks = SAVES.with_borrow(Clone::clone)?;
    picks.recv().await.ok()
}

/// Android's picker has no title, no start folder and no filter by extension. Callers check what was picked.
#[cfg(target_os = "android")]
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
            gpui_android::files::pick(false).await.ok()?.into_iter().next().map(FileHandle)
        }

        pub async fn pick_files(self) -> Option<Vec<FileHandle>> {
            let picked = gpui_android::files::pick(true).await.ok()?;
            (!picked.is_empty()).then(|| picked.into_iter().map(FileHandle).collect())
        }

        /// A folder picked there is no path the app may read.
        pub async fn pick_folder(self) -> Option<FileHandle> {
            None
        }

        pub async fn save_file(self) -> Option<FileHandle> {
            gpui_android::files::create(&self.name).await.ok()?.into_iter().next().map(FileHandle)
        }
    }
}

#[cfg(test)]
#[path = "dialog_tests.rs"]
mod tests;
