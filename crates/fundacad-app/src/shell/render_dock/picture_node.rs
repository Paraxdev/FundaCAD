//! The Picture node's file: chosen by a dialog or dropped on its card or the canvas, and what its row says about it.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use gpui::*;
use serde_json::{json, Value};

use super::shader_editor::{self, Editor};
use crate::files::dialog::file_dialog;
use crate::i18n::t as t_;
use crate::overlay::{self, Toast};
use crate::viewport::pictures::{self, Status, Use};
use crate::viewport::shader_graph::{layout, Edit, Node};
use crate::viewport::Viewport;

#[cfg(test)]
#[path = "picture_node_tests.rs"]
mod tests;

thread_local! {
    /// The view the drop layer, which knows only the window, writes to.
    static VIEWPORT: RefCell<Option<WeakEntity<Viewport>>> = const { RefCell::new(None) };
}

pub fn install(viewport: &Entity<Viewport>) {
    VIEWPORT.set(Some(viewport.downgrade()));
}

pub const TYPES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

/// What the file row shows: the text, whether it warns, and the longer note its tooltip holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRow {
    pub text: String,
    pub warns: bool,
    pub note: Option<String>,
}

pub fn file_row(n: &Node) -> FileRow {
    let plain = |text: String| FileRow { text, warns: false, note: None };
    let Some(hash) = n.text("image").filter(|h| !h.is_empty()) else { return plain(t_("shader.picture.choose")) };
    let name = n.text("name").filter(|n| !n.trim().is_empty()).unwrap_or(hash).to_string();
    let how = if n.choice("use") == "asColor" { Use::Color } else { Use::Data };
    let warn =
        |text: &str, note: &str| FileRow { text: t_(text), warns: true, note: Some(format!("{name}: {}", t_(note))) };
    match pictures::status(hash, how) {
        Status::Loading => plain(t_("shader.picture.loading")),
        Status::Missing => warn("shader.picture.missing", "shader.picture.missingNote"),
        Status::Broken => warn("shader.picture.broken", "shader.picture.brokenNote"),
        Status::Ready { smaller: true, .. } => {
            let note = Some(format!("{name}: {}", t_("shader.picture.smallerNote")));
            FileRow { text: name, warns: false, note }
        }
        Status::Ready { .. } => FileRow { note: Some(name.clone()), ..plain(name) },
    }
}

fn picks(path: &Path) -> bool {
    path.extension().is_some_and(|e| TYPES.iter().any(|t| e.eq_ignore_ascii_case(t)))
}

/// Asks for the file of `node`.
pub fn choose(vp: &Entity<Viewport>, material: &str, node: &str, window: &mut Window, cx: &mut App) {
    let (vp, material, node) = (vp.clone(), material.to_string(), node.to_string());
    let dialog =
        file_dialog(window).set_title(t_("shader.picture.pick")).add_filter(t_("shader.picture.filter"), &TYPES);
    let opened = vp.read(cx).opened();
    cx.spawn(async move |cx| {
        let Some(picked) = dialog.pick_file().await else { return };
        cx.update(|cx| {
            if vp.read(cx).opened() == opened {
                put(&vp, &material, Spot::Node(node), picked.path().to_path_buf(), cx);
            }
        });
    })
    .detach();
}

/// Where a picture goes: a node there is, or a new one at a place on the canvas.
#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    Node(String),
    New((f32, f32)),
}

/// Stores the file in the document and writes it to the node, one undo step.
pub fn put(vp: &Entity<Viewport>, material: &str, spot: Spot, path: PathBuf, cx: &mut App) {
    let Some(dir) = vp.read(cx).blob_dir().map(PathBuf::from) else {
        overlay::toast(cx, Toast::error(t_("files.openDocumentFirst")));
        return;
    };
    let (vp, material) = (vp.clone(), material.to_string());
    let opened = vp.read(cx).opened();
    cx.spawn(async move |cx| {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let stored = cx.background_spawn(async move { pictures::store(&path, &dir) }).await;
        cx.update(|cx| match stored {
            _ if vp.read(cx).opened() != opened => {}
            Ok(stored) => {
                write(&vp, &material, spot, &name, &stored.hash, cx);
                if stored.smaller {
                    overlay::toast(cx, Toast::info(format!("{name}: {}", t_("shader.picture.smallerNote"))));
                }
            }
            Err(crate::refimage::Refusal::Type) => overlay::toast(cx, Toast::error(t_("shader.picture.type"))),
            Err(r) => overlay::toast(cx, Toast::error(r.message(&name))),
        });
    })
    .detach();
}

fn write(vp: &Entity<Viewport>, material: &str, spot: Spot, name: &str, hash: &str, cx: &mut App) {
    let values: Vec<(String, Value)> = vec![("image".into(), json!(hash)), ("name".into(), json!(name))];
    let id = match &spot {
        Spot::Node(id) => id.clone(),
        Spot::New(_) => {
            let Some((g, _)) = shader_editor::graph_of(vp, material, cx) else { return };
            g.next_id("picture")
        }
    };
    let fold = Some(format!("picture:{id}"));
    if let Spot::New(pos) = spot {
        shader_editor::edit(vp, material, Edit::Add { kind: "picture".into(), pos }, fold.clone(), cx);
        if cx.has_global::<Editor>() {
            cx.global_mut::<Editor>().selected = vec![id.clone()];
        }
    }
    shader_editor::edit(vp, material, Edit::Params { id, values }, fold, cx);
    vp.update(cx, |v, _| v.close_step());
    cx.refresh_windows();
}

/// Takes the picture files of a drop let go over the open node editor: the first goes into the Picture node under it,
/// the others and one let go beside it become nodes. False leaves the drop to the window.
pub fn dropped(paths: &[PathBuf], at: Point<Pixels>, cx: &mut App) -> bool {
    let Some(e) = cx.try_global::<Editor>().filter(|e| e.shown && e.area.contains(&at)).cloned() else { return false };
    let (Some(material), Some(vp)) = (e.material.clone(), VIEWPORT.with_borrow(|v| v.as_ref()?.upgrade())) else {
        return false;
    };
    let Some((g, _)) = shader_editor::graph_of(&vp, &material, cx) else { return false };
    let files: Vec<&PathBuf> = paths.iter().filter(|p| picks(p)).collect();
    if files.is_empty() || files.len() != paths.len() {
        return false;
    }
    let p = e.to_graph(e.local(at));
    let under = g.nodes.iter().rev().find(|n| {
        let (x, y, w, h) = layout::rect(n);
        n.kind == "picture" && p.0 >= x && p.0 <= x + w && p.1 >= y && p.1 <= y + h
    });
    let mut spots = vec![];
    if let Some(n) = under {
        spots.push(Spot::Node(n.id.clone()));
    }
    for k in 0..files.len() {
        spots.push(Spot::New((p.0 + 24.0 * k as f32, p.1 + 24.0 * k as f32)));
    }
    for (file, spot) in files.into_iter().zip(spots) {
        put(&vp, &material, spot, file.clone(), cx);
    }
    true
}
