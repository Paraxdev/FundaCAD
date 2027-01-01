//! The originals behind the file picker of Android and iOS.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::App;

use crate::phone::files;

use super::{Originals, Place, CURRENT};

struct Picker;

impl Place for Picker {
    fn read(&self, uri: &str, to: &Path) -> Result<(), String> {
        files::read(uri, to)
    }

    fn write(&self, uri: &str, from: &Path) -> Result<(), String> {
        files::write(uri, from)
    }

    fn name(&self, uri: &str) -> Option<String> {
        files::name(uri)
    }

    fn watch(&self, folder: &Path) {
        files::watch(folder);
    }

    fn release(&self, uri: &str) {
        files::release(uri);
    }
}

struct Keeper(Arc<Originals>);

impl files::Keeper for Keeper {
    fn take(&self, folder: &str, uri: &str) -> Option<PathBuf> {
        self.0.take(folder, uri)
    }

    fn written(&self, path: &Path) {
        self.0.written(path);
    }
}

/// `files` is the app's own folder, `used` what the person can still open without picking it.
pub fn install(files: &Path, used: Vec<PathBuf>, cx: &mut App) {
    let root = files.join("documents");
    let _ = std::fs::create_dir_all(&root);
    let (tell, told) = async_channel::unbounded();
    let hear = Box::new(move |news| {
        let _ = tell.try_send(news);
    });
    let originals = Arc::new(Originals::new(root, Box::new(Picker), hear));
    if CURRENT.set(originals.clone()).is_err() {
        return;
    }
    #[cfg(target_os = "android")]
    {
        originals.adopt(files::old_links());
        files::forget_old_links();
    }
    files::keep_with(Box::new(Keeper(originals.clone())));
    cx.background_executor().spawn(async move { originals.resume(&used) }).detach();
    cx.spawn(async move |cx| {
        while let Ok(news) = told.recv().await {
            cx.update(|cx| crate::files::hear(news, cx));
        }
    })
    .detach();
}
