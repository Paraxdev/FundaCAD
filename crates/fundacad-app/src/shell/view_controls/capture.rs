//! The column's Screenshot button, FundaCAD 1's ViewportControls screenshot().

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::*;

use crate::files::dialog::{file_dialog, write_whole};
use crate::i18n::tr;
use crate::overlay::{self, Toast};
use crate::theme::ActiveTheme as _;
use crate::viewport::{Picture, Viewport};

/// The name the save dialog offers: the document's, or "screenshot" for one never saved.
pub fn screenshot_name(document: Option<&Path>) -> String {
    let stem = document.and_then(Path::file_stem).map(|s| s.to_string_lossy().to_string());
    format!("{}.png", stem.filter(|s| !s.is_empty()).unwrap_or_else(|| "screenshot".into()))
}

pub fn encode_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or("the picture is not the size it says")?
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

fn document_path(cx: &App) -> Option<PathBuf> {
    crate::files::current(cx).and_then(|f| f.read(cx).path().map(Path::to_path_buf))
}

const READY_POLL: Duration = Duration::from_millis(100);

/// Runs `then` once `ready`, so a picture waits for Realtime without holding the window up. False when it runs at
/// once, which is left to the caller.
pub(in crate::shell) fn wait_for(
    mut ready: impl FnMut(&mut App) -> bool + 'static,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut Window, &mut App) + 'static,
) -> bool {
    if ready(cx) {
        return false;
    }
    window
        .spawn(cx, async move |cx| loop {
            cx.background_executor().timer(READY_POLL).await;
            match cx.update(|_, cx| ready(cx)) {
                Ok(false) => {}
                Ok(true) => break drop(cx.update(then)),
                Err(_) => break,
            }
        })
        .detach();
    true
}

/// `wait_for` the view of the document open now. `then` hears whether it still is, since a wait for a document that
/// was closed meanwhile is over.
pub(in crate::shell) fn wait_for_view(
    viewport: &Entity<Viewport>,
    mut ready: impl FnMut(&mut Viewport) -> bool + 'static,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(bool, &mut Window, &mut App) + 'static,
) -> bool {
    let document = viewport.read(cx).document_identity();
    let waiting = document.clone();
    let (v, after) = (viewport.clone(), viewport.clone());
    let ready = move |cx: &mut App| v.update(cx, |v, _| v.document_identity() != waiting || ready(v));
    wait_for(ready, window, cx, move |window, cx| then(after.read(cx).document_identity() == document, window, cx))
}

/// Draws the view first, as FundaCAD 1 reads the pixels before it awaits the dialog, then asks where to save it. The
/// view as it stands, or at `chosen`'s scale with its options.
pub fn screenshot(
    viewport: &Entity<Viewport>,
    saving: std::rc::Rc<std::cell::Cell<bool>>,
    chosen: Option<(f32, super::screenshot::Options)>,
    window: &mut Window,
    cx: &mut App,
) {
    if saving.get() {
        return;
    }
    let (v, held, same) = (viewport.clone(), saving.clone(), chosen.clone());
    let again = move |still_open, window: &mut Window, cx: &mut App| {
        held.set(false);
        match still_open {
            true => screenshot(&v, held, same, window, cx),
            false => cx.refresh_windows(),
        }
    };
    let ready = Viewport::realtime_ready;
    #[cfg(test)]
    let ready: fn(&mut Viewport) -> bool =
        if cx.has_global::<super::capture_tests::Preparing>() { |_| false } else { ready };
    if wait_for_view(viewport, ready, window, cx, again) {
        saving.set(true);
        return cx.refresh_windows();
    }
    let accent = cx.theme().accent.bytes().into_iter().fold(0, |c, b| c << 8 | u32::from(b));
    let picture = match chosen {
        None => {
            let scale = window.scale_factor();
            viewport.update(cx, |v, _| v.still(scale, accent))
        }
        Some((scale, o)) => viewport.update(cx, |v, _| {
            let (w, h) = v.still_size(scale)?;
            v.still_of((w as i32, h as i32), o.transparent, o.ground, accent)
        }),
    };
    let Some(picture) = picture else {
        return overlay::toast(cx, Toast::warning(tr!("render.picture.notDrawn")));
    };
    saving.set(true);
    cx.refresh_windows();
    save_png(picture, None, window, cx, move |written, cx| {
        saving.set(false);
        match written {
            Some(Ok(path)) => {
                overlay::toast(cx, Toast::info(tr!("viewControls.screenshot.saved", path = path.display().to_string())))
            }
            Some(Err(why)) => overlay::toast(cx, Toast::error(tr!("viewControls.screenshot.failed", why = why))),
            None => {}
        }
        cx.refresh_windows();
    });
}

/// Asks where to save `picture`, offering the document's name or `fallback`'s, writes it there as a PNG and hands
/// `done` the path, the reason it failed, or None when the dialog was dismissed.
pub fn save_png(
    picture: Picture,
    fallback: Option<&str>,
    window: &mut Window,
    cx: &mut App,
    done: impl FnOnce(Option<Result<PathBuf, String>>, &mut App) + 'static,
) {
    let (w, h) = (picture.width, picture.height);
    pick_png_path(fallback, window, cx, move |picked, cx| match picked {
        Some(path) => {
            let read = move || picture.read().ok_or_else(|| "the GPU did not return the picture".to_string());
            write_png(path, read, (w, h), cx, move |written, cx| done(Some(written), cx));
        }
        None => done(None, cx),
    });
}

/// Asks where to save a PNG, offering the document's name or `fallback`'s, and hands `then` the path, None when the
/// dialog was dismissed.
pub fn pick_png_path(
    fallback: Option<&str>,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(Option<PathBuf>, &mut App) + 'static,
) {
    let doc = document_path(cx);
    let name = match (doc.as_deref(), fallback) {
        (None, Some(stem)) => format!("{stem}.png"),
        (doc, _) => screenshot_name(doc),
    };
    let dialog = file_dialog(window).set_file_name(&name).add_filter(tr!("files.filter.png"), &["png"]);
    cx.spawn(async move |cx| {
        let mut dialog = dialog;
        if let Some(dir) = doc.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let picked = dialog.save_file().await.map(|f| f.path().to_path_buf());
        let _ = cx.update(|cx| then(picked, cx));
    })
    .detach();
}

/// Writes the RGBA rows `read` returns to `path` as a PNG off the main thread, handing `done` the path or the reason.
pub fn write_png(
    path: PathBuf,
    read: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
    (w, h): (u32, u32),
    cx: &mut App,
    done: impl FnOnce(Result<PathBuf, String>, &mut App) + 'static,
) {
    cx.spawn(async move |cx| {
        let written = cx
            .background_spawn(async move {
                let rgba = read()?;
                write_whole(&path, encode_png(&rgba, w, h)?).map_err(|e| e.to_string())?;
                Ok::<_, String>(path)
            })
            .await;
        let _ = cx.update(|cx| done(written, cx));
    })
    .detach();
}
