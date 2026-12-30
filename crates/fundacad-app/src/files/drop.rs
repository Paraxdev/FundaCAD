//! Files dropped on the window, FundaCAD 1's src/io/dropRouting.ts, desktopDrop.ts and DropHint.vue. The first
//! document dropped opens through the unsaved changes guard, mesh and CAD files are imported into what is open after it,
//! the last .hdr or .exr lights the view, and .fmat files add their materials to its library.

#[cfg(test)]
#[path = "drop_tests.rs"]
mod tests;

use std::path::{Path, PathBuf};

use fundacad_client::transfer::files::{plan_drop, DropPlan};
use gpui::*;

use crate::i18n::{self, tr};
use crate::overlay::{self, Toast};
use crate::theme::{Theme, FS_BODY, FS_SMALL, R_LG, S_1, S_2, S_3, S_4, W_SEMIBOLD};
use crate::ui::{icon, text};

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
        materials: keep(plan.materials),
        skipped: keep(plan.skipped),
        rejected: keep(plan.rejected),
    }
}

/// Whether the plan does anything beyond saying what it left out.
pub fn takes_any(plan: &Plan) -> bool {
    plan.open.is_some() || !plan.imports.is_empty() || !plan.environments.is_empty() || !plan.materials.is_empty()
}

pub(crate) fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn names(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| file_name(p)).collect::<Vec<_>>().join(", ")
}

/// Where the mesh and CAD files of a drop go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Goes {
    /// Into the document of this name.
    Into(String),
    /// The person is asked.
    Ask,
    /// Into a new document.
    New,
}

/// The files being dragged over the window.
#[derive(Default)]
struct Over(Vec<PathBuf>);

impl Global for Over {}

/// The files dragged over the window now.
pub fn dragged(cx: &App) -> Option<&[PathBuf]> {
    cx.try_global::<Over>().filter(|_| cx.has_active_drag()).map(|o| o.0.as_slice()).filter(|p| !p.is_empty())
}

fn forget(cx: &mut App) {
    if cx.has_global::<Over>() {
        cx.remove_global::<Over>();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Light {
    With(PathBuf),
    NeedsDocument,
}

/// What becomes of a drop's panorama, for the hint and the drop alike. `document` says whether one is open.
pub fn light(plan: &Plan, document: bool) -> Option<Light> {
    let path = plan.environments.last()?;
    let lit = document || plan.open.is_some() || !plan.imports.is_empty();
    Some(if lit { Light::With(path.clone()) } else { Light::NeedsDocument })
}

/// What the hint says a drop will do, each line with its icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Says {
    pub title: String,
    pub lines: Vec<(&'static str, String)>,
    /// Whether the drop does anything at all.
    pub takes: bool,
}

/// `goes` is asked with the plan, `waits` while another task holds the drop back.
pub fn says(paths: &[PathBuf], waits: bool, document: bool, goes: impl FnOnce(&Plan) -> Goes) -> Says {
    let (packages, rest) = split_packages(paths.to_vec());
    let plan = plan(&rest);
    let mut lines = Vec::new();
    if let Some(p) = packages.first() {
        lines.push(("settings", tr!("files.drop.plugin", name = file_name(p))));
    }
    if let Some(p) = &plan.open {
        lines.push(("open", tr!("files.drop.opens", name = file_name(p))));
    }
    let (n, names) = (plan.imports.len(), names(&plan.imports));
    if n > 0 {
        lines.push((
            "import",
            match goes(&plan) {
                Goes::Into(doc) => tr!("files.drop.adds", n = n, names = names, doc = doc),
                Goes::Ask => tr!("files.drop.asks", n = n, names = names),
                Goes::New => tr!("files.drop.starts", n = n, names = names),
            },
        ));
    }
    // A drop that waits follows an import, which may bring the document.
    let light = light(&plan, document || waits);
    if let Some(Light::With(p)) = &light {
        lines.push(("lightSun", tr!("files.drop.lights", name = file_name(p))));
    }
    let has_document = document || waits || plan.open.is_some() || !plan.imports.is_empty();
    let (n, names) = (plan.materials.len(), self::names(&plan.materials));
    if n > 0 && has_document {
        lines.push(("material", tr!("files.drop.materials", n = n, names = names)));
    }
    let homeless = light == Some(Light::NeedsDocument) || (n > 0 && !has_document);
    let left: Vec<PathBuf> = plan
        .environments
        .iter()
        .rev()
        .skip(1)
        .rev()
        .chain(&plan.skipped)
        .chain(&plan.rejected)
        .chain(packages.iter().skip(1))
        .cloned()
        .collect();
    let (n, names) = (left.len(), self::names(&left));
    let takes = !lines.is_empty();
    if !takes && !homeless {
        return Says { title: tr!("files.drop.unknown", n = n, names = names), lines, takes };
    }
    if n > 0 {
        lines.push(("warning", tr!("files.drop.leaves", n = n, names = names)));
    }
    if !takes {
        return Says { title: i18n::t("files.openDocumentFirst"), lines, takes };
    }
    if homeless {
        lines.push(("warning", i18n::t("files.openDocumentFirst")));
    }
    if waits && takes_any(&plan) {
        lines.push(("history", i18n::t("files.drop.queued")));
    }
    Says { title: i18n::t("files.drop.title"), lines, takes: true }
}

pub fn split_packages(paths: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    paths.into_iter().partition(|p| crate::plugins::package::is_package(p))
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
    let (packages, rest) = split_packages(paths);
    if let Some(p) = packages.first() {
        crate::plugins::manager::open_package(p, window, cx);
    }
    if rest.is_empty() {
        return;
    }
    land(plan(&rest), window, cx);
}

/// Carries `plan` out, with a word on what it leaves out.
pub fn land(plan: Plan, window: &mut Window, cx: &mut App) {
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
pub fn hint(t: &Theme, says: Option<Says>) -> impl IntoElement {
    layer(t, says, on_drop)
}

fn layer(
    t: &Theme,
    says: Option<Says>,
    on: impl Fn(&ExternalPaths, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let takes = says.as_ref().is_none_or(|s| s.takes);
    let frame = div()
        .absolute()
        .inset(px(INSET))
        .flex()
        .items_center()
        .justify_center()
        .p(px(S_3 - 2.))
        .border_2()
        .border_dashed()
        .border_color(if takes { t.accent } else { t.warn })
        .children(says.map(|s| card(t, s)));
    let tint = t.accent_tint;
    div()
        .id("drop-hint")
        .absolute()
        .inset_0()
        .opacity(0.)
        .drag_over::<ExternalPaths>(move |s, _, _, _| if takes { s.opacity(1.).bg(tint) } else { s.opacity(1.) })
        .on_drag_move::<ExternalPaths>(|e, window, cx| {
            let paths = e.drag(cx).paths();
            if dragged(cx) != Some(paths) {
                let paths = paths.to_vec();
                cx.set_global(Over(paths));
                window.refresh();
            }
        })
        .on_drop(on)
        .child(frame)
        .child(canvas(|_, _, _| (), |_, _, window, _| forget_when_over(window)).absolute().size_0())
}

/// A file drag leaves or ends as a FileDropEvent and drops as a mouse up.
fn forget_when_over(window: &mut Window) {
    window.on_mouse_event(|e: &FileDropEvent, _, _, cx| {
        if matches!(e, FileDropEvent::Exited | FileDropEvent::Ended) {
            forget(cx);
        }
    });
    window.on_mouse_event(|_: &MouseUpEvent, _, _, cx| forget(cx));
}

fn card(t: &Theme, says: Says) -> Div {
    let line = |(glyph, words): (&'static str, String)| {
        let ink = if glyph == "warning" { t.warn } else { t.text_dim };
        let named = words.clone();
        div()
            .debug_selector(move || format!("drop-line {named}"))
            .flex()
            .items_start()
            .gap(px(S_2))
            .child(icon(glyph, 16., ink))
            .child(text(t, FS_SMALL).flex_1().min_w_0().text_color(t.text_dim).child(words))
    };
    let title = says.title.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(S_2))
        .max_w(px(360.))
        .px(px(S_4 + 4.))
        .py(px(S_4))
        .rounded(px(R_LG))
        .squircle()
        .bg(t.float_bg_solid)
        .child(
            text(t, FS_BODY)
                .debug_selector(move || format!("drop-title {title}"))
                .pb(px(S_1))
                .text_center()
                .font_weight(W_SEMIBOLD)
                .text_color(t.text)
                .child(says.title),
        )
        .children(says.lines.into_iter().map(line))
}
