//! RenderMaterials.vue's library editing: New, Duplicate, the Name field, Delete, Remove from the model, picking
//! several tiles, the tile menu, and Import and Export of a material file.

#[cfg(test)]
#[path = "mat_library_tests.rs"]
mod tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::*;
use serde_json::Value;

use super::{apply_picks, mat_groups, targets, usage};
use crate::files::dialog::file_dialog;
use crate::i18n::{t as t_, tr};
use crate::overlay::{self, Choice, MenuItem, MenuRow, Toast};
use crate::timeline::rows::Rows;
use crate::viewport::material::{self, Doc, Problem};
use crate::viewport::shader_program::blend;
use crate::viewport::{material_groups, material_kinds, pictures, Viewport};
use gpui_kit::component::input::{InputEvent, InputState};

#[derive(Default)]
struct Picked(Rows);

impl Global for Picked {}

/// What the library's part of the Material tab keeps between frames.
pub(super) struct Pane {
    pub scroll: ScrollHandle,
    /// A click in the library focuses it, which gives Delete to the materials picked.
    pub focus: FocusHandle,
}

impl Global for Pane {}

pub(super) fn ensure_pane(cx: &mut App) {
    if !cx.has_global::<Pane>() {
        let pane = Pane { scroll: ScrollHandle::new(), focus: cx.focus_handle() };
        cx.set_global(pane);
    }
}

pub(in crate::shell::render_dock) fn has_focus(window: &Window, cx: &App) -> bool {
    cx.try_global::<Pane>().is_some_and(|p| p.focus.is_focused(window))
}

/// The tiles picked, as FundaCAD 1's selectedIds and anchorId.
pub(in crate::shell::render_dock) fn picks(cx: &App) -> Rows {
    cx.try_global::<Picked>().map(|p| p.0.clone()).unwrap_or_default()
}

pub(in crate::shell::render_dock) fn set_picks(rows: Rows, cx: &mut App) {
    cx.set_global(Picked(rows));
    cx.refresh_windows();
}

/// The library belongs to the document, so its picks and the name being typed go with it.
pub(super) fn forget_document(cx: &mut App) {
    if cx.has_global::<Picked>() {
        cx.set_global(Picked(Rows::default()));
    }
    if cx.has_global::<NameField>() {
        cx.remove_global::<NameField>();
    }
    mat_groups::forget(cx);
}

pub fn only(id: &str) -> Rows {
    Rows { keys: vec![id.to_string()], anchor: Some(id.to_string()) }
}

/// RenderMaterials.vue pick: Ctrl adds or drops one, Shift takes the run from the anchor, and a plain click on the one
/// material already picked puts it down again.
pub fn next_picks(now: &Rows, order: &[String], id: &str, toggle: bool, range: bool) -> Rows {
    if !toggle && !range && now.sole() == Some(id) {
        return Rows::default();
    }
    now.click(order, id, toggle, range)
}

pub(super) fn click(order: &[String], id: &str, e: &ClickEvent, cx: &mut App) {
    let m = e.modifiers();
    let toggle = if cfg!(target_os = "macos") { m.platform } else { m.control };
    set_picks(next_picks(&picks(cx), order, id, toggle, m.shift), cx);
}

/// The ones of `ids` a body or face wears, which Delete asks about and Remove from the model takes off.
pub fn worn_among(usage: &HashMap<String, (usize, usize)>, ids: &[String]) -> Vec<String> {
    ids.iter().filter(|id| usage.contains_key(*id)).cloned().collect()
}

fn worn_now(vp: &Entity<Viewport>, ids: &[String], cx: &App) -> Vec<String> {
    let v = vp.read(cx);
    worn_among(&usage(v.doc(), v.bodies().iter().map(|b| b.id.as_str())), ids)
}

/// The undo step's words: the action's label without the ellipsis a button that opens a dialog carries.
pub fn step_label(label: &str) -> String {
    label.trim_end_matches(['…', '.']).trim_end().to_string()
}

fn try_edit(
    vp: &Entity<Viewport>,
    key: Option<&str>,
    label: &str,
    f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
    cx: &mut App,
) -> Result<(), String> {
    let label = step_label(&t_(label));
    let key = key.map(str::to_string);
    vp.update(cx, |v, cx| v.edit_step(key, Some(label), f, cx)).map(|_| ())
}

/// Edits under one `key` are one undo step until it is closed.
pub(super) fn edit(
    vp: &Entity<Viewport>,
    key: Option<&str>,
    label: &str,
    f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
    cx: &mut App,
) -> bool {
    try_edit(vp, key, label, f, cx).inspect_err(|e| log::warn!("material library: not edited: {e}")).is_ok()
}

fn add(vp: &Entity<Viewport>, seed: Option<&Value>, name: &str, label: &str, cx: &mut App) {
    let mut entry = material::new_entry(vp.read(cx).doc(), seed, name);
    let Some(id) = material::id_of(&entry).map(str::to_string) else { return };
    let mut group = material_groups::group_of(&entry).map(str::to_string);
    if group.as_deref().is_some_and(|g| material_groups::SHIPPED.contains(&g)) {
        // One of the user's own stands with those, not among the shipped ones.
        entry.as_object_mut().and_then(|m| m.remove(material_groups::GROUP_KEY));
        group = None;
    }
    if edit(vp, None, label, move |d| material::add(d, &entry), cx) {
        set_picks(only(&id), cx);
        super::super::show_fields(true, cx);
        mat_groups::reveal(vp, group.as_deref(), Some(&id), cx);
    }
}

/// store.ts addMaterial with nothing to start from.
pub(in crate::shell::render_dock) fn add_blank(vp: &Entity<Viewport>, cx: &mut App) {
    let name = material::fresh_name(&material::library(vp.read(cx).doc()), &t_("render.mat.newName"));
    add(vp, None, &name, "render.mat.newTitle", cx);
}

fn add_kind(vp: &Entity<Viewport>, kind: &material_kinds::Kind, cx: &mut App) {
    let base = t_(&format!("render.kind.{}", kind.key));
    let name = material::fresh_name(&material::library(vp.read(cx).doc()), &base);
    add(vp, Some(&material_kinds::seed(kind)), &name, "render.mat.newTitle", cx);
}

/// RenderMaterials.vue addMaterial seeded from `id`, under its name and a copy mark.
pub(super) fn duplicate(vp: &Entity<Viewport>, id: &str, cx: &mut App) {
    let lib = material::library(vp.read(cx).doc());
    let Some(from) = lib.iter().find(|m| material::id_of(m) == Some(id)) else { return };
    let name = tr!("render.mat.copyName", name = material::name_of(from));
    add(vp, Some(from), &name, "render.mat.duplicate", cx);
}

fn remove_now(vp: &Entity<Viewport>, ids: Vec<String>, cx: &mut App) {
    let removed = move |d: &mut Doc| {
        material::remove(d, &ids);
        Ok(())
    };
    if edit(vp, None, "render.mat.delete", removed, cx) {
        set_picks(Rows::default(), cx);
    }
}

/// RenderMaterials.vue deleteSelected: asks first only when something wears one of them, undo brings them back.
pub(super) fn delete(vp: &Entity<Viewport>, ids: Vec<String>, window: &mut Window, cx: &mut App) {
    if ids.is_empty() {
        return;
    }
    if worn_now(vp, &ids, cx).is_empty() {
        return remove_now(vp, ids, cx);
    }
    let choices = vec![Choice::danger(t_("render.mat.delete")).icon("trash"), Choice::plain(t_("common.cancel"))];
    let answer = overlay::confirm(window, cx, tr!("render.mat.deleteAsk", n = ids.len()), choices);
    let opened = vp.read(cx).opened();
    let vp = vp.clone();
    window
        .spawn(cx, async move |cx| {
            if answer.recv().await.ok().flatten() == Some(0) {
                let _ = cx.update(|_, cx| {
                    if vp.read(cx).opened() == opened {
                        remove_now(&vp, ids, cx);
                    }
                });
            }
        })
        .detach();
}

/// Delete on the materials picked, false when the library was not the last thing clicked. With none picked it still
/// takes the key: a held one repeats, and must not go on to a light, a face or a History step picked earlier.
pub(in crate::shell::render_dock) fn delete_picked(vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) -> bool {
    if !has_focus(window, cx) {
        return false;
    }
    let have: Vec<String> =
        material::library(vp.read(cx).doc()).iter().filter_map(material::id_of).map(str::to_string).collect();
    let mut now = picks(cx);
    now.keep(&have);
    delete(vp, now.keys, window, cx);
    true
}

pub(super) fn unassign(vp: &Entity<Viewport>, ids: Vec<String>, cx: &mut App) {
    if !ids.is_empty() {
        edit(
            vp,
            None,
            "render.mat.unassignPicked",
            move |d| {
                material::unassign(d, &ids);
                Ok(())
            },
            cx,
        );
    }
}

/// RenderMaterials.vue newMaterialMenu: a blank one, one like the material picked, or one of a kind of surface.
pub(super) fn new_menu(
    vp: &Entity<Viewport>,
    from: Option<(String, String)>,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let v = vp.clone();
    let mut rows = vec![MenuRow::Item(MenuItem::call(t_("render.mat.blank"), move |_, cx| add_blank(&v, cx)))];
    if let Some((id, name)) = from {
        let v = vp.clone();
        let label = tr!("render.mat.newFrom", name = name);
        rows.push(MenuRow::Item(MenuItem::call(label, move |_, cx| duplicate(&v, &id, cx))));
    }
    rows.push(MenuRow::Separator);
    rows.extend(material_kinds::KINDS.iter().map(|kind| {
        let v = vp.clone();
        MenuRow::Item(MenuItem::call(t_(&format!("render.kind.{}", kind.key)), move |_, cx| add_kind(&v, kind, cx)))
    }));
    overlay::open_menu(window, cx, at, rows);
}

/// RenderMaterials.vue openMenu: a right click on a material not picked picks it alone first.
pub(super) fn tile_menu(vp: &Entity<Viewport>, id: &str, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    // The right press stops short of the pane, which would take the focus.
    if let Some(focus) = cx.try_global::<Pane>().map(|p| p.focus.clone()) {
        focus.focus(window, cx);
    }
    let mut now = picks(cx);
    if !now.has(id) {
        // The Name field shows the new pick before its blur would keep what was typed for the old one.
        commit_name(vp, window, cx);
        now = only(id);
        set_picks(now.clone(), cx);
    }
    let ids = now.keys.clone();
    let n = ids.len();
    let mut rows: Vec<MenuRow> = Vec::new();
    if n == 1 {
        let tg = targets(vp.read(cx), cx);
        let (v, mid) = (vp.clone(), id.to_string());
        let (faces, bodies) = (tg.faces.clone(), tg.bodies.clone());
        let apply = MenuItem::call(tr!("render.mat.applyTo", what = tg.what, n = tg.n), move |_, cx| {
            apply_picks(&v, faces.clone(), bodies.clone(), Some(mid.clone()), cx)
        });
        rows.push(MenuRow::Item(apply.disabled(tg.n == 0)));
        let (v, mid) = (vp.clone(), id.to_string());
        rows.push(MenuRow::Item(MenuItem::call(t_("render.mat.duplicate"), move |_, cx| duplicate(&v, &mid, cx))));
    }
    let worn = worn_now(vp, &ids, cx);
    let v = vp.clone();
    let none_worn = worn.is_empty();
    let off = MenuItem::call(tr!("render.mat.unassign", n = n), move |_, cx| unassign(&v, worn.clone(), cx));
    rows.push(MenuRow::Item(off.disabled(none_worn)));
    rows.push(MenuRow::Submenu {
        label: t_("render.mat.group.moveTo").into(),
        rows: mat_groups::move_rows(vp, &ids, cx),
    });
    let (v, all) = (vp.clone(), ids.clone());
    let out = MenuItem::call(t_("render.mat.export"), move |window, cx| {
        let name = match all.as_slice() {
            [id] => name_now(&v, id, cx).unwrap_or_default(),
            _ => t_("render.mat.libraryLabel"),
        };
        export(&v, Some((all.clone(), name)), window, cx)
    });
    rows.push(MenuRow::Item(out));
    rows.push(MenuRow::Separator);
    let v = vp.clone();
    let del =
        MenuItem::call(tr!("render.mat.deleteMenu", n = n), move |window, cx| delete(&v, ids.clone(), window, cx));
    rows.push(MenuRow::Item(del));
    overlay::open_menu(window, cx, at, rows);
}

struct NameField {
    input: Entity<InputState>,
    _events: Subscription,
    id: Option<String>,
    /// The name last put in the field, so what was typed since is told from a name changed elsewhere.
    shown: String,
    typing: bool,
}

impl Global for NameField {}

/// The Name field's input while it names `id`.
pub fn name_input(id: &str, cx: &App) -> Option<Entity<InputState>> {
    let f = cx.try_global::<NameField>()?;
    (f.id.as_deref() == Some(id)).then(|| f.input.clone())
}

/// Makes the Name field once, it needs a window, and shows the name of `shown` in it. What was typed stays until the
/// field is left, and goes to the material it was typed for when another one is shown.
pub(super) fn ensure_name(vp: &Entity<Viewport>, shown: Option<(String, String)>, window: &mut Window, cx: &mut App) {
    if cx.try_global::<NameField>().is_none() {
        let input = cx.new(|cx| InputState::new(window, cx));
        let viewport = vp.clone();
        let events = window.subscribe(&input, cx, move |_, e: &InputEvent, window, cx| {
            if matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                commit_name(&viewport, window, cx);
            }
        });
        cx.set_global(NameField { input, _events: events, id: None, shown: String::new(), typing: false });
    }
    let field = cx.global::<NameField>();
    let (input, old, was) = (field.input.clone(), field.id.clone(), field.shown.clone());
    let typed = Some(input.read(cx).value().to_string()).filter(|v| *v != was);
    let same = shown.as_ref().is_some_and(|(id, _)| old.as_ref() == Some(id));
    // Note: Blur is heard after the draw that follows it, by then the field may show another material.
    if let (false, Some(old), Some(typed)) = (same, old, typed.clone()) {
        let vp = vp.clone();
        cx.defer(move |cx| rename(&vp, &old, &typed, cx));
    }
    let Some((id, name)) = shown else {
        cx.global_mut::<NameField>().id = None;
        return;
    };
    if !same || (typed.is_none() && was != name) {
        show_name(&input, name, window, cx);
    }
    let typing = input.focus_handle(cx).is_focused(window);
    let field = cx.global_mut::<NameField>();
    field.id = Some(id);
    field.typing = typing;
}

fn show_name(input: &Entity<InputState>, name: String, window: &mut Window, cx: &mut App) {
    cx.global_mut::<NameField>().shown = name.clone();
    if input.read(cx).value() != name.as_str() {
        input.update(cx, |s, cx| s.set_value(name, window, cx));
    }
}

/// Esc in the Name field: it shows the material's name again, so the blur that follows keeps nothing.
pub(super) fn drop_name(window: &mut Window, cx: &mut App) {
    if let Some((input, name)) = cx.try_global::<NameField>().map(|f| (f.input.clone(), f.shown.clone())) {
        show_name(&input, name, window, cx);
    }
}

/// Whether the Name field has the caret.
pub(super) fn typing_name(cx: &App) -> bool {
    cx.try_global::<NameField>().is_some_and(|f| f.typing)
}

/// RenderMaterials.vue set('name'): a blank name is not taken, the field shows the old one again once left.
pub(super) fn commit_name(vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    let Some(f) = cx.try_global::<NameField>() else { return };
    let (Some(id), input, shown) = (f.id.clone(), f.input.clone(), f.shown.clone()) else { return };
    let typed = input.read(cx).value().to_string();
    if typed != shown {
        rename(vp, &id, &typed, cx);
    }
    if let Some(name) = name_now(vp, &id, cx) {
        show_name(&input, name, window, cx);
    }
    cx.refresh_windows();
}

fn name_now(vp: &Entity<Viewport>, id: &str, cx: &App) -> Option<String> {
    let lib = material::library(vp.read(cx).doc());
    lib.iter().find(|m| material::id_of(m) == Some(id)).map(|m| material::name_of(m).to_string())
}

/// Names `id` as typed, nothing for a blank name, the name it has or a material that is gone.
fn rename(vp: &Entity<Viewport>, id: &str, typed: &str, cx: &mut App) {
    let (id, typed) = (id.to_string(), typed.trim().to_string());
    if !typed.is_empty() && name_now(vp, &id, cx).is_some_and(|now| now != typed) {
        edit(vp, None, "render.mat.name", move |d| material::rename(d, &id, &typed), cx);
    }
}

/// `path` ending in the material file suffix, which a save dialog may have left off.
pub fn with_library_ext(path: PathBuf) -> PathBuf {
    let ext = material::LIBRARY_FILE_EXT;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let low = name.to_lowercase();
    if low.ends_with(&format!(".{ext}")) {
        return path;
    }
    let old = [".fcmat.json", ".json"].into_iter().find(|old| low.ends_with(old)).map_or(0, str::len);
    path.with_file_name(format!("{}.{ext}", &name[..name.len() - old]))
}

/// Writes beside `path` first and moves it over, so a failed write leaves the file that was there whole.
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.tmp"));
    std::fs::write(&temp, text).and_then(|_| std::fs::rename(&temp, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// The name a material file is offered under, `name` without what a file name cannot hold.
pub fn export_name(name: &str) -> String {
    let safe: String =
        name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let safe = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    let safe = safe.trim_end_matches('.');
    let stem = if safe.is_empty() { "materials" } else { safe };
    format!("{stem}.{}", material::LIBRARY_FILE_EXT)
}

/// The materials `ids` of `library` and the ones they are mixed from, in its order.
pub fn with_parts(library: &[Value], ids: &[String]) -> Vec<Value> {
    let picked = |m: &&Value| material::id_of(m).is_some_and(|id| ids.iter().any(|x| x == id));
    let mut out: Vec<Value> = library.iter().filter(picked).cloned().collect();
    let parts: Vec<Value> = out.iter().flat_map(|m| blend::parts(m, library)).collect();
    out.extend(parts);
    library.iter().filter(|m| out.iter().any(|o| material::id_of(o) == material::id_of(m))).cloned().collect()
}

/// io/files.ts exportMaterialLibrary: the materials `only` names and what the file is called, or the whole library.
pub(super) fn export(vp: &Entity<Viewport>, only: Option<(Vec<String>, String)>, window: &mut Window, cx: &mut App) {
    let Some(doc) = vp.read(cx).doc() else {
        return overlay::toast(cx, Toast::error(t_("files.openDocumentFirst")));
    };
    let library = material::library(Some(doc));
    let (rows, name) = match only {
        Some((ids, name)) => (with_parts(&library, &ids), name),
        None => {
            let path = crate::files::current(cx).and_then(|f| f.read(cx).path().map(Path::to_path_buf));
            let stem = path.as_deref().and_then(Path::file_stem).map(|s| s.to_string_lossy().to_string());
            (library, stem.unwrap_or_else(|| t_("render.mat.libraryLabel")))
        }
    };
    let text = material::serialize_library(&rows);
    let blobs = vp.read(cx).blob_dir().map(Path::to_path_buf);
    let dialog = file_dialog(window)
        .set_title(t_("render.mat.exportTitle"))
        .add_filter(t_("files.filter.materials"), &[material::LIBRARY_FILE_EXT])
        .set_file_name(export_name(&name));
    let write = async move |cx: &mut AsyncWindowContext| {
        let Some(picked) = dialog.save_file().await else { return };
        let path = with_library_ext(picked.path().to_path_buf());
        if !crate::files::may_replace(picked.path(), &path, cx).await {
            return;
        }
        let at = path.clone();
        let written = cx
            .background_spawn(async move {
                let text = match blobs {
                    Some(dir) => pictures::with_files(text, &dir),
                    None => text,
                };
                write_whole(&at, &text)
            })
            .await;
        if let Err(e) = written {
            let why = tr!("files.writeFailed", path = path.display().to_string(), error = e.to_string());
            let _ = cx.update(|_, cx| overlay::toast(cx, Toast::error(why)));
        }
    };
    window.spawn(cx, write).detach();
}

/// The panel's words for why a library file read short.
pub fn problem_text(p: &Problem) -> String {
    match p {
        Problem::NotJson => t_("render.mat.import.problem.notJson"),
        Problem::NoList => tr!("render.mat.import.problem.noList", shape = "{\"materials\": [...]}"),
        Problem::Skipped { dropped, total } => {
            tr!("render.mat.import.problem.skipped", dropped = *dropped, total = *total)
        }
        Problem::TooMany { total } => {
            tr!("render.mat.import.problem.tooMany", total = *total, limit = material::MAX_IMPORT)
        }
    }
}

/// The toast an import ends with, and whether it is an error: nothing usable was in the file.
pub fn import_said(added: usize, updated: usize, problem: Option<&Problem>) -> (String, bool) {
    let problem = problem.map(problem_text);
    if added + updated == 0 {
        let problem = problem.unwrap_or_else(|| t_("render.mat.import.problem.empty"));
        return (tr!("render.mat.import.nothingProblem", problem = problem), true);
    }
    let said = match problem {
        Some(p) => tr!("render.mat.import.countsProblem", added = added, updated = updated, problem = p),
        None => tr!("render.mat.import.counts", added = added, updated = updated),
    };
    (said, false)
}

/// io/files.ts importMaterialLibrary.
pub(super) fn import(vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    if vp.read(cx).doc().is_none() {
        return overlay::toast(cx, Toast::error(t_("files.openDocumentFirst")));
    }
    let dialog = file_dialog(window)
        .set_title(t_("render.mat.importTitle"))
        // The last is what the files were called before.
        .add_filter(t_("files.filter.materials"), &[material::LIBRARY_FILE_EXT, "json"]);
    let (vp, opened) = (vp.clone(), vp.read(cx).opened());
    cx.spawn(async move |cx| {
        let Some(picked) = dialog.pick_file().await else { return };
        let path = picked.path().to_path_buf();
        let read = cx.update(|cx| (vp.read(cx).opened() == opened).then(|| import_file(&vp, path, cx)));
        if let Some(task) = read {
            task.await;
        }
    })
    .detach();
}

/// Room for a library with a few dozen pictures in it.
const MAX_FILE: u64 = 256 << 20;

enum Read {
    TooBig,
    Rows(Vec<Value>, Option<Problem>),
}

fn read_file(path: &Path, blobs: Option<&Path>, library: &[Value]) -> std::io::Result<Read> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Ok(Read::TooBig);
    }
    let text = String::from_utf8_lossy(&bytes);
    let (rows, problem) = material::parse_library(&text, library);
    if let Some(dir) = blobs.filter(|_| !rows.is_empty()) {
        pictures::take_files(&text, dir);
    }
    Ok(Read::Rows(rows, problem))
}

/// Merges the file's materials into the document's library as one undo step.
pub(in crate::shell) fn import_file(vp: &Entity<Viewport>, path: PathBuf, cx: &mut App) -> Task<()> {
    let vp = vp.clone();
    let opened = vp.read(cx).opened();
    let blobs = vp.read(cx).blob_dir().map(Path::to_path_buf);
    let library = material::library(vp.read(cx).doc());
    cx.spawn(async move |cx| {
        let at = path.clone();
        let read = cx.background_spawn(async move { read_file(&at, blobs.as_deref(), &library) }).await;
        cx.update(|cx| {
            if vp.read(cx).opened() != opened {
                return;
            }
            let (rows, problem) = match read {
                Ok(Read::Rows(rows, problem)) => (rows, problem),
                Ok(Read::TooBig) => {
                    let why = tr!("render.mat.import.tooBig", limit = MAX_FILE >> 20);
                    return overlay::toast(cx, Toast::error(why));
                }
                Err(e) => {
                    let why = tr!("files.readFailed", path = path.display().to_string(), error = e.to_string());
                    return overlay::toast(cx, Toast::error(why));
                }
            };
            take(&vp, &rows, problem, cx);
        })
    })
}

fn take(vp: &Entity<Viewport>, rows: &[Value], problem: Option<Problem>, cx: &mut App) {
    let (materials, updated) = material::placed(&material::library(vp.read(cx).doc()), rows);
    let added = materials.len() - updated;
    if added + updated > 0 {
        let ids: Vec<String> = materials.iter().filter_map(material::id_of).map(str::to_string).collect();
        let first = materials.first().map(|m| material_groups::group_of(m).map(str::to_string));
        let merge = move |d: &mut Doc| {
            material::import(d, &materials);
            Ok(())
        };
        if let Err(why) = try_edit(vp, None, "render.mat.import", merge, cx) {
            return overlay::toast(cx, Toast::error(why));
        }
        // What came in is picked, so it is seen among the ones there were.
        if let Some(group) = first {
            mat_groups::reveal(vp, group.as_deref(), ids.first().map(String::as_str), cx);
        }
        set_picks(Rows { anchor: ids.first().cloned(), keys: ids }, cx);
    }
    let (said, failed) = import_said(added, updated, problem.as_ref());
    overlay::toast(cx, if failed { Toast::error(said) } else { Toast::info(said) });
}
