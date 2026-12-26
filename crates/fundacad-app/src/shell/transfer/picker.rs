//! The file dialogs every transfer goes through, rfd's as files::open and save use.

use std::future::Future;
use std::path::{Path, PathBuf};

use gpui::Window;

use crate::files::dialog::file_dialog;
use crate::i18n::t;

/// A path to save to, None when the user backed out.
#[cfg(not(test))]
pub fn pick_save_path(
    window: &Window,
    dir: Option<&Path>,
    suggested: &str,
) -> impl Future<Output = Option<PathBuf>> + 'static {
    let mut dialog = file_dialog(window).set_title(t("export.title")).set_file_name(suggested);
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    async move { dialog.save_file().await.map(|f| f.path().to_path_buf()) }
}

/// Tests never open the system's dialog, they count the asks and back out.
#[cfg(test)]
pub fn pick_save_path(
    _window: &Window,
    _dir: Option<&Path>,
    _suggested: &str,
) -> impl Future<Output = Option<PathBuf>> + 'static {
    SAVE_ASKS.set(SAVE_ASKS.get() + 1);
    std::future::ready(None)
}

#[cfg(test)]
thread_local!(pub static SAVE_ASKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

/// Files to open with one of `exts`, empty when the user backed out.
pub fn pick_open_paths(
    window: &Window,
    exts: &'static [&'static str],
    multiple: bool,
) -> impl Future<Output = Vec<String>> + 'static {
    // The shot harness opens a file without the dialog.
    #[cfg(feature = "shot")]
    let scripted = std::env::var("FUNDA_SHOT_OPEN").ok();
    #[cfg(not(feature = "shot"))]
    let scripted: Option<String> = None;
    let dialog = file_dialog(window).add_filter(t("files.filter.allSupported"), exts);
    async move {
        if let Some(path) = scripted {
            return keep_exts(vec![PathBuf::from(path)], exts);
        }
        let picked = if multiple {
            dialog.pick_files().await.unwrap_or_default()
        } else {
            dialog.pick_file().await.into_iter().collect()
        };
        keep_exts(picked.iter().map(|f| f.path().to_path_buf()).collect(), exts)
    }
}

/// The filter is only a hint on some platforms, so what the dialog returns is filtered again.
pub fn keep_exts(paths: Vec<PathBuf>, exts: &[&str]) -> Vec<String> {
    paths
        .into_iter()
        .filter(|p| {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            exts.iter().any(|x| x.eq_ignore_ascii_case(ext))
        })
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}
