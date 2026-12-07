//! Files dropped on the window, FundaCAD 1's src/io/dropRouting.ts and DropHint.vue. The first document dropped
//! opens through the unsaved changes guard, the rest are named in a toast.

#[cfg(test)]
#[path = "drop_tests.rs"]
mod tests;

use std::path::{Path, PathBuf};

use gpui::*;

use crate::i18n::{self, tr};
use crate::overlay::{self, Toast};
use crate::theme::{Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_SMALL, S_1, S_3, S_4, W_SEMIBOLD};
use crate::ui::text;

/// FundaCAD 1's outline-offset, the dashed outline sits this far inside the window.
const INSET: f32 = 10.;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub open: Option<PathBuf>,
    /// Further documents, only one is open at a time.
    pub skipped: Vec<PathBuf>,
    pub rejected: Vec<PathBuf>,
}

fn opens(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("stl") || super::DOC_EXTS.iter().any(|o| e.eq_ignore_ascii_case(o)))
}

pub fn plan(paths: &[PathBuf]) -> Plan {
    let mut plan = Plan::default();
    for path in paths {
        if !opens(path) {
            plan.rejected.push(path.clone());
        } else if plan.open.is_none() {
            plan.open = Some(path.clone());
        } else {
            plan.skipped.push(path.clone());
        }
    }
    plan
}

fn names(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// One sentence about what a drop left out, None when it took everything.
pub fn leftovers(plan: &Plan) -> Option<String> {
    let mut parts = Vec::new();
    if !plan.rejected.is_empty() {
        parts.push(tr!("files.drop.cannotOpen", names = names(&plan.rejected)));
    }
    if !plan.skipped.is_empty() {
        parts.push(tr!("files.drop.skipped", n = plan.skipped.len(), names = names(&plan.skipped)));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

pub fn on_drop(paths: &ExternalPaths, window: &mut Window, cx: &mut App) {
    open_paths(paths.paths().to_vec(), window, cx);
}

/// Files handed to the window, by a drop or by the system once the app is running.
pub fn open_paths(paths: Vec<PathBuf>, window: &mut Window, cx: &mut App) {
    let (packages, rest): (Vec<PathBuf>, Vec<PathBuf>) =
        paths.into_iter().partition(|p| crate::plugins::package::is_package(p));
    if let Some(p) = packages.first() {
        crate::plugins::manager::open_package(p, window, cx);
    }
    if rest.is_empty() {
        return;
    }
    let plan = plan(&rest);
    if let Some(note) = leftovers(&plan) {
        overlay::toast(cx, Toast::warning(note));
    }
    if let Some(path) = plan.open {
        super::open_recent_path(path, window, cx);
    }
}

/// The local path a `file://` URL names, percent escapes decoded. None for any other URL.
pub fn file_url_path(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (bytes[i], bytes.get(i + 1).copied().and_then(hex), bytes.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(hi), Some(lo)) => {
                out.push((hi * 16 + lo) as u8);
                i += 3;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    let path = String::from_utf8(out).ok()?;
    // A Windows file URL keeps a slash before the drive letter.
    let path = match path.strip_prefix('/') {
        Some(p) if cfg!(windows) && p.as_bytes().get(1) == Some(&b':') => p.to_string(),
        _ => path,
    };
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Covers the window while files are dragged over it. The panels and cards occlude the shell below, so the drop is
/// taken here, above them.
pub fn hint(t: &Theme) -> impl IntoElement {
    layer(t, on_drop)
}

fn layer(t: &Theme, on: impl Fn(&ExternalPaths, &mut Window, &mut App) + 'static) -> impl IntoElement {
    let card = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(S_1 + 2.))
        .max_w(px(360.))
        .px(px(S_4 + 4.))
        .py(px(S_4))
        .rounded(px(FLOAT_CHIP_RADIUS + 2.))
        .bg(t.float_bg_solid)
        .text_center()
        .child(text(t, FS_BODY).font_weight(W_SEMIBOLD).text_color(t.text).child(i18n::t("files.drop.title")))
        .child(text(t, FS_SMALL).text_color(t.text_dim).child(i18n::t("files.drop.hint")));
    let frame = div()
        .absolute()
        .inset(px(INSET))
        .flex()
        .items_center()
        .justify_center()
        .p(px(S_3 - 2.))
        .border_2()
        .border_dashed()
        .border_color(t.accent)
        .child(card);
    let tint = t.accent_tint;
    div()
        .id("drop-hint")
        .absolute()
        .inset_0()
        .opacity(0.)
        .drag_over::<ExternalPaths>(move |s, _, _, _| s.opacity(1.).bg(tint))
        .on_drop(on)
        .child(frame)
}
