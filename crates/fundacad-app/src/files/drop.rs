//! Files dropped on the window, FundaCAD 1's src/io/dropRouting.ts, desktopDrop.ts and DropHint.vue. The first
//! document dropped opens through the unsaved changes guard, mesh and CAD files are imported into what is open after it,
//! and the last .hdr or .exr lights the view.

#[cfg(test)]
#[path = "drop_tests.rs"]
mod tests;

use std::path::PathBuf;

use fundacad_client::transfer::files::{plan_drop, DropPlan};
use gpui::*;

use crate::i18n::{self, tr};
use crate::overlay::{self, Toast};
use crate::theme::{Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_SMALL, S_1, S_3, S_4, W_SEMIBOLD};
use crate::ui::text;

/// FundaCAD 1's outline-offset, the dashed outline sits this far inside the window.
const INSET: f32 = 10.;

pub type Plan = DropPlan<PathBuf>;

pub fn plan(paths: &[PathBuf]) -> Plan {
    let names: Vec<(PathBuf, String)> = paths.iter().map(|p| (p.clone(), p.to_string_lossy().into_owned())).collect();
    let plan = plan_drop(names, |(_, n)| n.as_str());
    let keep = |v: Vec<(PathBuf, String)>| v.into_iter().map(|(p, _)| p).collect();
    DropPlan {
        open: plan.open.map(|(p, _)| p),
        imports: keep(plan.imports),
        environments: keep(plan.environments),
        skipped: keep(plan.skipped),
        rejected: keep(plan.rejected),
    }
}

/// Whether the plan does anything beyond saying what it left out.
pub fn takes_any(plan: &Plan) -> bool {
    plan.open.is_some() || !plan.imports.is_empty() || !plan.environments.is_empty()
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
        parts.push(tr!("files.drop.rejected", nothing = !takes_any(plan), names = names(&plan.rejected)));
    }
    if !plan.skipped.is_empty() {
        parts.push(tr!("files.drop.skipped", n = plan.skipped.len(), names = names(&plan.skipped)));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

pub fn on_drop(paths: &ExternalPaths, window: &mut Window, cx: &mut App) {
    if crate::shell::render_dock::picture_node::dropped(paths.paths(), window.mouse_position(), cx) {
        return;
    }
    open_paths(paths.paths().to_vec(), window, cx);
}

/// Files handed to the window, by a drop, a later launch or the system opening them once the app runs.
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
    let note = leftovers(&plan);
    if takes_any(&plan) {
        crate::shell::take_drop(plan, note, window, cx);
    } else if let Some(note) = note {
        overlay::toast(cx, Toast::warning(note));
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
