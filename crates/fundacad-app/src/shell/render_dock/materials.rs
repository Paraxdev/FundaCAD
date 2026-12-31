//! RenderMaterials.vue: the materials on the model, the library's tiles, the picked material's fields and Apply for
//! the selected faces or bodies.

#[cfg(test)]
#[path = "materials_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "dispose_tests.rs"]
mod dispose_tests;
#[path = "mat_fields.rs"]
pub(super) mod mat_fields;
#[path = "mat_foot.rs"]
mod mat_foot;
#[path = "mat_groups.rs"]
pub(super) mod mat_groups;
#[path = "mat_head.rs"]
pub(super) mod mat_head;
#[path = "mat_library.rs"]
pub(super) mod mat_library;
#[path = "mat_source.rs"]
mod mat_source;
#[path = "mat_state.rs"]
pub(super) mod mat_state;
#[path = "mat_target.rs"]
mod mat_target;
#[path = "mat_texture.rs"]
mod mat_texture;
#[path = "mat_tiles.rs"]
pub(super) mod mat_tiles;
#[path = "mat_wear.rs"]
mod mat_wear;

use std::collections::{HashMap, HashSet};

use fundacad_tracer::PageMaterial;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::Value;

use super::previews::{
    self,
    key::{appearance_key, wide},
    Scope, Slot,
};
use super::{faded, hint, material_parts, pane, show_fields, source_picker, DockState, Shell, FADE_H};
use crate::i18n::{t as t_, t_with};
use crate::selection::Pick;
use crate::theme::{Theme, S_0, S_2, S_3};
use crate::timeline::rows::Rows;
use crate::ui::compact;
use crate::ui::controls::Segmented;
use crate::viewport::material::{self, Colour, Finish};
use crate::viewport::material_drop;
use crate::viewport::material_groups;
use crate::viewport::shader_graph::Graph;
use crate::viewport::trace::feed::page_material;
use crate::viewport::Viewport;
use gpui_kit::component::input::{InputEvent, InputState};

struct Search(Entity<InputState>, #[allow(dead_code)] Subscription, String);

impl Global for Search {}

/// Makes the search box and the Name field once, they need a window, and keeps them in step with the language and
/// the material shown.
pub(in crate::shell) fn ensure_search(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    let library = material::library(viewport.read(cx).doc());
    let shown = {
        let (_, picked, _) = focus(viewport.read(cx), &library, cx);
        let m = picked.and_then(|id| library.iter().find(|m| material::id_of(m) == Some(id.as_str())));
        m.and_then(|m| Some((material::id_of(m)?.to_string(), material::name_of(m).to_string())))
    };
    mat_groups::prune(&library, cx);
    let id = shown.as_ref().map(|s| s.0.as_str());
    if mat_state::ensure(id, window, cx) {
        mat_groups::keep_in_sight(&library, id.unwrap_or_default(), cx);
    }
    mat_library::ensure_name(viewport, shown, window, cx);
    mat_library::ensure_pane(cx);
    let language = crate::i18n::language();
    if let Some(s) = cx.try_global::<Search>() {
        if s.2 != language {
            let input = s.0.clone();
            input.update(cx, |i, cx| i.set_placeholder(t_("render.mat.search"), window, cx));
            cx.global_mut::<Search>().2 = language;
        }
        return;
    }
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(t_("render.mat.search")));
    let sub = cx.subscribe(&input, |_, e: &InputEvent, cx| {
        if matches!(e, InputEvent::Change) {
            cx.refresh_windows();
        }
    });
    cx.set_global(Search(input, sub, language));
}

pub(super) fn forget_document(cx: &mut App) {
    mat_library::forget_document(cx);
}

fn query(cx: &App) -> String {
    cx.try_global::<Search>().map(|s| s.0.read(cx).value().to_string()).unwrap_or_default()
}

/// RenderMaterials.vue matches: the query, trimmed and in any case, anywhere in the name, the finish or the colour.
pub fn matches(query: &str, name: &str, words: &str, color: u32) -> bool {
    let q = query.trim().to_lowercase();
    let text = format!("{name} {words} #{color:06x}").to_lowercase();
    text.contains(&q) || american(&text).contains(&american(&q))
}

/// Both spellings of the starter names as one, stored libraries hold the British ones.
fn american(text: &str) -> String {
    text.replace("aluminium", "aluminum").replace("grey", "gray")
}

/// The tiles picked, those gone from the library left out, the one material the fields edit, the picked one or what
/// the selection wears while none is, and what the selection wears.
fn focus(v: &Viewport, library: &[Value], cx: &App) -> (Rows, Option<String>, Option<String>) {
    let have: Vec<String> = library.iter().filter_map(material::id_of).map(str::to_string).collect();
    let mut picks = mat_library::picks(cx);
    picks.keep(&have);
    let (bodies, faces) = picked(v, cx);
    let worn = if faces.is_empty() { worn_by(v.doc(), &bodies) } else { worn_by_faces(v.doc(), &faces) };
    let one = match picks.keys.len() {
        0 => worn.clone(),
        _ => picks.sole().map(str::to_string),
    };
    (picks, one, worn)
}

/// The bodies and faces selected, as the switch over the tab takes them.
fn picked(v: &Viewport, cx: &App) -> (Vec<String>, Vec<(String, u32)>) {
    let (bodies, faces) = (selected_bodies(&v.selection().picks), selected_faces(&v.selection().picks));
    mat_target::redirect(bodies, faces, v, cx)
}

/// What Apply dresses: the picked faces with their bands when there are any, else the picked bodies, with the words
/// its label takes.
pub(super) struct Targets {
    pub faces: Vec<(String, u32)>,
    pub bodies: Vec<String>,
    pub what: &'static str,
    pub n: usize,
}

pub(super) fn targets(v: &Viewport, cx: &App) -> Targets {
    let (bodies, faces) = picked(v, cx);
    let faces = face_targets(v, &faces);
    let (what, n) = match (faces.len(), bodies.len()) {
        (0, 0) => ("selection", 0),
        (0, n) => ("body", n),
        (n, _) => ("face", n),
    };
    Targets { faces, bodies, what, n }
}

/// The whole bodies the selection holds, as FundaCAD 1's browser.selectedBodyIds.
pub fn selected_bodies(picks: &[Pick]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in picks {
        if let Pick::Body { body } = p {
            if !out.contains(body) {
                out.push(body.clone());
            }
        }
    }
    out
}

/// The faces the selection holds, once each, as FundaCAD 1's viewport.getSelectedFaceIds.
pub fn selected_faces(picks: &[Pick]) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    let mut seen = HashSet::new();
    for p in picks {
        if let Pick::Face { body, face, .. } = p {
            if seen.insert((body.as_str(), *face)) {
                out.push((body.clone(), *face));
            }
        }
    }
    out
}

/// The material every selected face wears, its own or else its body's, None when they differ or wear none.
pub fn worn_by_faces(doc: Option<&material::Doc>, faces: &[(String, u32)]) -> Option<String> {
    let worn = material::Worn::new(doc?);
    let wears = |(b, f): &(String, u32)| worn.face(b, *f).or_else(|| worn.body(b));
    let first = wears(faces.first()?)?;
    faces.iter().all(|x| wears(x) == Some(first)).then(|| first.to_string())
}

/// Bodies and faces wearing each material, two facts: six bodies is the part's plastic, two faces a dressed detail.
pub fn usage<'a>(
    doc: Option<&material::Doc>,
    bodies: impl IntoIterator<Item = &'a str>,
) -> HashMap<String, (usize, usize)> {
    let mut out: HashMap<String, (usize, usize)> = HashMap::new();
    let Some(doc) = doc else { return out };
    let worn = material::Worn::new(doc);
    for b in bodies {
        if let Some(m) = worn.body(b) {
            out.entry(m.to_string()).or_default().0 += 1;
        }
    }
    let faces = doc.get(material::FACE_KEY).and_then(Value::as_object).into_iter().flatten();
    for (key, id) in faces {
        let (Some((b, f)), Some(_)) = (material::parse_face_key(key), id.as_str()) else { continue };
        if let Some(m) = worn.face(b, f) {
            out.entry(m.to_string()).or_default().1 += 1;
        }
    }
    out
}

/// The faces of the selection a material lands on, each through the run the engine found to be one surface, so a
/// cylinder the kernel split in two is dressed whole.
fn face_targets(v: &Viewport, faces: &[(String, u32)]) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    let mut seen = HashSet::new();
    for (body, face) in faces {
        let band = match v.bodies().iter().find(|b| &b.id == body) {
            Some(b) => material_drop::face_band(&b.fields, *face),
            None => vec![*face],
        };
        for f in band {
            if seen.insert((body.as_str(), f)) {
                out.push((body.clone(), f));
            }
        }
    }
    out
}

fn apply_faces(viewport: &Entity<Viewport>, faces: Vec<(String, u32)>, id: Option<String>, cx: &mut App) {
    if faces.is_empty() {
        return;
    }
    viewport.update(cx, |v, cx| {
        let faces = face_targets(v, &faces);
        let (on, put) = (faces.clone(), id.clone());
        let edited = v.edit_step(
            None,
            Some(t_("render.tab.material")),
            move |d| {
                material::assign_faces(d, &on, put.as_deref());
                Ok(())
            },
            cx,
        );
        match (edited, id) {
            (Err(e), _) => log::warn!("material: not applied to faces: {e}"),
            (Ok(_), Some(id)) => {
                let selection = Some((v.opened(), v.selection_revision()));
                if v.material_told != selection && v.say_on_faces(&faces, &id, cx) {
                    v.material_told = selection;
                }
            }
            (Ok(_), None) => {}
        }
    });
}

/// Faces when any are picked, else the whole bodies, as FundaCAD 1's applyToSelection.
fn apply_picks(
    viewport: &Entity<Viewport>,
    faces: Vec<(String, u32)>,
    bodies: Vec<String>,
    id: Option<String>,
    cx: &mut App,
) {
    if faces.is_empty() {
        apply(viewport, bodies, id, cx);
    } else {
        apply_faces(viewport, faces, id, cx);
    }
}

/// Why Apply cannot be pressed, None while it can.
pub fn apply_reason(targets: usize, picked: bool) -> Option<&'static str> {
    match (targets, picked) {
        (0, _) => Some("render.mat.applyReason"),
        (_, false) => Some("render.mat.applyPick"),
        _ => None,
    }
}

/// The material every selected body wears, None when they differ or wear none.
pub fn worn_by(doc: Option<&material::Doc>, bodies: &[String]) -> Option<String> {
    let worn = material::Worn::new(doc?);
    let first = worn.body(bodies.first()?)?;
    bodies.iter().all(|b| worn.body(b) == Some(first)).then(|| first.to_string())
}

pub fn finish_words(f: &Finish) -> String {
    let (gloss, kind) = material::finish_label(f);
    let gloss = t_(&format!("render.mat.finish.{gloss}"));
    match kind {
        Some(k) => t_with(
            "render.mat.finish.pair",
            &[("gloss", gloss.into()), ("kind", t_(&format!("render.mat.finish.{k}")).into())],
        ),
        None => gloss,
    }
}

pub fn apply(viewport: &Entity<Viewport>, bodies: Vec<String>, id: Option<String>, cx: &mut App) {
    if bodies.is_empty() {
        return;
    }
    viewport.update(cx, |v, cx| {
        let (on, put) = (bodies.clone(), id.clone());
        let edited = v.edit_step(
            None,
            Some(t_("render.tab.material")),
            move |d| {
                material::assign(d, &on, put.as_deref());
                Ok(())
            },
            cx,
        );
        match (edited, id) {
            (Err(e), _) => log::warn!("material: not applied: {e}"),
            (Ok(_), Some(id)) => v.say_faces_kept(&bodies, &id, cx),
            (Ok(_), None) => {}
        }
    });
}

/// A drag writes under one key so it folds into one undo step, closed when the pick is done so the next is its own.
fn set_colour(viewport: &Entity<Viewport>, id: String, which: Colour, rgb: Option<u32>, done: bool, cx: &mut App) {
    viewport.update(cx, |v, cx| {
        let edited = v.edit_step(
            Some(format!("material:{id}:{}", which.key())),
            Some(t_("render.tab.material")),
            move |d| material::set_colour(d, &id, which, rgb),
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: {} not set: {e}", which.key());
        }
        if done {
            v.close_step();
        }
    });
}

impl Shell {
    /// The library's tiles over the head, the fields and the foot of the picked material. Only the tiles and the
    /// fields scroll, so what is edited and what can be done with it stay in sight.
    pub(super) fn material_tab(&self, t: &Theme, cx: &App) -> Vec<AnyElement> {
        let v = self.viewport.read(cx);
        let library = material::library(v.doc());
        let (picks, picked, worn) = focus(v, &library, cx);
        let usage = usage(v.doc(), v.bodies().iter().map(|b| b.id.as_str()));
        let scope: Scope = (self.viewport.entity_id().as_u64(), v.opened());
        let mut looks: Vec<(String, String, PageMaterial)> = library
            .iter()
            .filter_map(|m| {
                let page = page_material(Some(&material::finish_in(m, &library)?));
                Some((material::id_of(m)?.to_string(), appearance_key(&page), page))
            })
            .collect();
        let entry = library.iter().find(|m| material::id_of(m) == picked.as_deref());
        let sides = entry.and_then(|m| {
            let own = material::own_finish(m)?;
            Some(material_parts::sides(material::id_of(m)?, &Graph::of_material(m), &own, &library))
        });
        let sides = sides.unwrap_or_default();
        for side in &sides {
            let page = page_material(Some(&side.look));
            let id = material_parts::side_id(picked.as_deref().unwrap_or_default(), side.key);
            looks.push((id, appearance_key(&page), page));
        }
        let first = looks.iter().find(|l| picked.as_deref() == Some(l.0.as_str()));
        let wide = first.map(|l| (wide(&l.1), l.2.clone()));
        // A folded group's materials wait until it opens.
        let searched = !query(cx).trim().is_empty();
        let folded: HashSet<&str> = library
            .iter()
            .filter(|m| !searched && !mat_groups::is_open(material_groups::group_of(m), cx))
            .filter_map(material::id_of)
            .filter(|id| !usage.contains_key(*id))
            .collect();
        let others = looks.iter().filter(|l| picked.as_deref() != Some(l.0.as_str()) && !folded.contains(l.0.as_str()));
        let tiles = first.into_iter().chain(others).map(|l| (l.1.clone(), l.2.clone()));
        let trial = entry.and_then(|m| source_picker::trial(m, cx)).and_then(|m| {
            let page = page_material(Some(&material::finish_in(&m, &library)?));
            Some((appearance_key(&page), page))
        });
        let tried = trial.as_ref().map(|(key, page)| (self::wide(key), page.clone()));
        previews::want(Slot::Tab, tried.into_iter().chain(wide).chain(tiles).collect(), cx);

        let trial = trial.map(|t| t.0);
        let target = targets(v, cx);
        let tab = Tab { library: &library, picks, picked, worn, usage, scope, looks: &looks, trial, target };
        if compact::on() && !cx.try_global::<DockState>().is_some_and(|d| d.fields) {
            let scroll = cx.try_global::<mat_library::Pane>().map(|p| p.scroll.clone());
            let library = self.library_part(t, &tab, cx);
            return vec![part_sheet(t, "library", scroll, vec![library]), self.foot(t, &tab, cx)];
        }
        let mut out = Vec::new();
        if !compact::on() {
            out.push(self.library_part(t, &tab, cx));
            out.extend(tab.fields().then(|| mat_state::divider(t)));
        }
        let edited = tab.picked.as_ref().and_then(|id| {
            let m = library.iter().find(|m| material::id_of(m) == Some(id.as_str()))?;
            Some((id, m, material::own_finish(m)?))
        });
        let mut rows = Vec::new();
        if let Some((id, m, f)) = edited {
            out.push(self.editor_head(t, &tab, id, m, &f, cx));
            rows.extend(mat_target::reach_line(v, t, &tab.target, id, material::name_of(m)));
            let parts = sides.iter().map(|side| {
                let at = material_parts::side_id(id, side.key);
                let shown = previews::shown(tab.scope, &at, tab.key_of(&at), cx);
                material_parts::side_row(t, &self.viewport, id, side, &library, shown)
            });
            rows.push(self.material_fields(t, m, &f, (parts.collect(), &library), cx).into_any_element());
        } else if tab.many() {
            rows.push(self.picked_section(&tab.picks.keys, &tab.usage, t).into_any_element());
        } else {
            rows.push(hint(t, t_("render.mat.howto")).into_any_element());
        }
        if compact::on() {
            let scroll = cx.try_global::<mat_state::Fields>().map(|f| f.scroll.clone());
            let gap = px(super::SECTION_GAP);
            out.push(div().px(px(S_3)).flex().flex_col().flex_none().gap(gap).children(rows).into_any_element());
            // Keep the actions reachable after editing without taking space from the short landscape sheet.
            out.push(self.foot(t, &tab, cx));
            return vec![part_sheet(t, "fields", scroll, out)];
        }
        if !tab.fields() {
            out.push(div().flex_none().px(px(S_3)).pt(px(S_2)).children(rows).into_any_element());
            out.push(self.foot(t, &tab, cx));
            return out;
        }
        let details = pane("rd-details")
            .pt(px(S_0))
            .when_some(cx.try_global::<mat_state::Fields>(), |d, f| d.track_scroll(&f.scroll))
            .children(rows);
        out.push(faded(t.float_bg_solid, FADE_H, [details.into_any_element()]).into_any_element());
        out.push(self.foot(t, &tab, cx));
        out
    }
}

/// The compact tab's library or fields, scrolled as one with the switch between them.
fn part_sheet(t: &Theme, shown: &'static str, scroll: Option<ScrollHandle>, parts: Vec<AnyElement>) -> AnyElement {
    let switch = Segmented::new("rd-mat-part", shown)
        .option("library", t_("render.mat.library"))
        .icon_last("material")
        .option("fields", t_("tool.properties"))
        .icon_last("properties")
        .full_width()
        .on_change(|v, _, cx| show_fields(v.as_ref() == "fields", cx));
    let body = pane(if shown == "library" { "rd-library" } else { "rd-details" })
        .px_0()
        .gap(px(S_2))
        .when_some(scroll, |d, s| d.track_scroll(&s))
        .child(div().flex_none().px(px(S_3)).child(switch))
        .children(parts);
    faded(t.float_bg_solid, FADE_H, [body.into_any_element()]).into_any_element()
}

/// What a frame of the Material tab is drawn from.
struct Tab<'a> {
    library: &'a [Value],
    picks: Rows,
    picked: Option<String>,
    worn: Option<String>,
    usage: HashMap<String, (usize, usize)>,
    scope: Scope,
    /// Each material's id, the key of its preview and what the tracer is sent for it.
    looks: &'a [(String, String, PageMaterial)],
    /// The preview's key of the picked material with the source the pointer is on in the picker.
    trial: Option<String>,
    target: Targets,
}

impl Tab<'_> {
    /// Whether the panel shows anything of what is picked under the library.
    fn fields(&self) -> bool {
        self.picked.is_some() || self.many()
    }

    fn many(&self) -> bool {
        self.picks.keys.len() > 1
    }

    fn lit(&self, id: &str) -> bool {
        if self.many() {
            self.picks.has(id)
        } else {
            self.picked.as_deref() == Some(id)
        }
    }

    fn key_of(&self, id: &str) -> &str {
        self.looks.iter().find(|l| l.0 == id).map(|l| l.1.as_str()).unwrap_or_default()
    }
}
