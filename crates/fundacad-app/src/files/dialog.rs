//! The system's file dialogs: rfd's, and on Android the system's file picker behind the same calls.

#[cfg(not(target_os = "android"))]
pub use rfd::AsyncFileDialog;

#[cfg(target_os = "android")]
pub use picker::AsyncFileDialog;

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
        pub fn new() -> Self {
            Self::default()
        }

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
