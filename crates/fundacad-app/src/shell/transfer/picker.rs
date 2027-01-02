//! The file dialogs every transfer goes through, rfd's as files::open and save use.

use std::future::Future;
use std::path::{Path, PathBuf};

use fundacad_client::transfer::export::ExportFormat;
use gpui::Window;

use crate::files::dialog::{file_dialog, ExportFile};
use crate::i18n::t;

/// A path to save to, None when the user backed out.
#[cfg(not(test))]
pub fn pick_save_path(
    window: &Window,
    dir: Option<&Path>,
    suggested: &str,
    format: ExportFormat,
    cx: &gpui::App,
) -> impl Future<Output = Option<ExportFile>> + 'static {
    let info = format.info();
    let mut dialog =
        file_dialog(window).set_title(t("export.title")).set_file_name(suggested).add_filter(info.label, info.exts);
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    let cx = cx.to_async();
    async move { crate::files::dialog::export_file(dialog, &cx).await }
}

/// Tests never open the system's dialog, they count the asks and get `SAVE_ANSWER` once.
#[cfg(test)]
pub fn pick_save_path(
    _window: &Window,
    _dir: Option<&Path>,
    _suggested: &str,
    _format: ExportFormat,
    _cx: &gpui::App,
) -> impl Future<Output = Option<ExportFile>> + 'static {
    SAVE_ASKS.set(SAVE_ASKS.get() + 1);
    std::future::ready(SAVE_ANSWER.take().map(ExportFile::Direct))
}

#[cfg(test)]
thread_local! {
    pub static SAVE_ASKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub static SAVE_ANSWER: std::cell::Cell<Option<PathBuf>> = const { std::cell::Cell::new(None) };
}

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
