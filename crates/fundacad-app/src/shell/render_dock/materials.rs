//! RenderMaterials.vue: the materials on the model, the library's tiles, the picked material's fields and Apply for
//! the selected faces or bodies.

#[cfg(test)]
#[path = "materials_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "dispose_tests.rs"]
mod dispose_tests;
#[path = "mat_library.rs"]
pub(super) mod mat_library;

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use fundacad_tracer::PageMaterial;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::Value;

use super::curve_editor;
use super::custom_env::own_step;
use super::previews::{self, key::appearance_key, Scope, Shown};
use super::ramp_editor;
use super::{
    chip, edit, field_row, head, hint, material_parts, pane, row, shader_editor, slider, slider_frac, slider_value,
    tile_wash, value_field, Shell,
};
use crate::i18n::{t as t_, t_with};
use crate::motion;
use crate::overlay::{self, MenuItem, MenuRow};
use crate::selection::Pick;
use crate::shell::view_controls::widgets;
use crate::theme::{
    Theme, FLOAT_CHIP_RADIUS, FLOAT_TILE_RADIUS, FS_MICRO, FS_SMALL, R_PILL, R_SM, S_0, S_1, S_2, S_3, S_4, S_6, S_7,
};
use crate::timeline::rows::Rows;
use crate::ui::colour_picker::ColourPicker;
use crate::ui::look::Control as _;
use crate::ui::{button::Button, icon, text};
use crate::viewport::material::{self, Colour, Finish, TINT_DEPTH_RANGE};
use crate::viewport::material_drop::{self, MaterialCarried};
use crate::viewport::shader_graph::{self, Edit, Graph, Node, Param, Socket, Store};
use crate::viewport::shader_guide;
use crate::viewport::shader_program;
use crate::viewport::studio::{LAYER_HEIGHT_STEP, MAX_LAYER_HEIGHT, MIN_LAYER_HEIGHT};
use crate::viewport::trace::feed::page_material;
use crate::viewport::Viewport;
use gpui_kit::component::input::{Input, InputEvent, InputState};

struct Search(Entity<InputState>, #[allow(dead_code)] Subscription, String);

impl Global for Search {}

/// Makes the search box and the Name field once, they need a window, and keeps them in step with the language and
/// the material shown.
pub(in crate::shell) fn ensure_search(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    let shown = {
        let v = viewport.read(cx);
        let library = material::library(v.doc());
        let (_, picked, _) = focus(v, &library, cx);
        let m = picked.and_then(|id| library.iter().find(|m| material::id_of(m) == Some(id.as_str())));
        m.and_then(|m| Some((material::id_of(m)?.to_string(), material::name_of(m).to_string())))
    };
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
    q.is_empty() || format!("{name} {words} #{color:06x}").to_lowercase().contains(&q)
}

/// The tiles picked, those gone from the library left out, the one material the fields edit, the picked one or what
/// the selection wears while none is, and what the selection wears.
fn focus(v: &Viewport, library: &[Value], cx: &App) -> (Rows, Option<String>, Option<String>) {
    let have: Vec<String> = library.iter().filter_map(material::id_of).map(str::to_string).collect();
    let mut picks = mat_library::picks(cx);
    picks.keep(&have);
    let (bodies, faces) = (selected_bodies(&v.selection().picks), selected_faces(&v.selection().picks));
    let worn = if faces.is_empty() { worn_by(v.doc(), &bodies) } else { worn_by_faces(v.doc(), &faces) };
    let one = match picks.keys.len() {
        0 => worn.clone(),
        _ => picks.sole().map(str::to_string),
    };
    (picks, one, worn)
}

/// What Apply dresses: the picked faces when there are any, else the picked bodies, with the words its label takes.
pub(super) struct Targets {
    pub faces: Vec<(String, u32)>,
    pub bodies: Vec<String>,
    pub what: &'static str,
    pub n: usize,
}

pub(super) fn targets(v: &Viewport) -> Targets {
    let (bodies, faces) = (selected_bodies(&v.selection().picks), selected_faces(&v.selection().picks));
    let (what, n) = match (faces.len(), bodies.len()) {
        (0, 0) => ("selection", 0),
        (0, n) => ("body", n),
        (_, _) => ("face", face_targets(v, &faces).len()),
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
    for p in picks {
        if let Pick::Face { body, face, .. } = p {
            if !out.iter().any(|(b, f)| b == body && f == face) {
                out.push((body.clone(), *face));
            }
        }
    }
    out
}

/// The material every selected face wears, its own or else its body's, None when they differ or wear none.
pub fn worn_by_faces(doc: Option<&material::Doc>, faces: &[(String, u32)]) -> Option<String> {
    let doc = doc?;
    let wears =
        |(b, f): &(String, u32)| material::face_material(doc, b, *f).or_else(|| material::body_material(doc, b));
    let first = wears(faces.first()?)?;
    faces.iter().all(|x| wears(x).as_deref() == Some(first.as_str())).then_some(first)
}

/// Bodies and faces wearing each material, two facts: six bodies is the part's plastic, two faces a dressed detail.
pub fn usage<'a>(
    doc: Option<&material::Doc>,
    bodies: impl IntoIterator<Item = &'a str>,
) -> HashMap<String, (usize, usize)> {
    let mut out: HashMap<String, (usize, usize)> = HashMap::new();
    let Some(doc) = doc else { return out };
    for b in bodies {
        if let Some(m) = material::body_material(doc, b) {
            out.entry(m).or_default().0 += 1;
        }
    }
    let faces = doc.get(material::FACE_KEY).and_then(Value::as_object).into_iter().flatten();
    for (key, id) in faces {
        let (Some((b, f)), Some(_)) = (material::parse_face_key(key), id.as_str()) else { continue };
        if let Some(m) = material::face_material(doc, b, f) {
            out.entry(m).or_default().1 += 1;
        }
    }
    out
}

/// The faces of the selection a material lands on, each through the run the engine found to be one surface, so a
/// cylinder the kernel split in two is dressed whole.
fn face_targets(v: &Viewport, faces: &[(String, u32)]) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    for (body, face) in faces {
        let band = match v.bodies().iter().find(|b| &b.id == body) {
            Some(b) => material_drop::face_band(&b.fields, *face),
            None => vec![*face],
        };
        for f in band {
            if !out.iter().any(|(b, x)| b == body && *x == f) {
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
        let edited = v.edit_step(
            None,
            Some(t_("render.tab.material")),
            move |d| {
                material::assign_faces(d, &faces, id.as_deref());
                Ok(())
            },
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: not applied to faces: {e}");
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
    let doc = doc?;
    let first = material::body_material(doc, bodies.first()?)?;
    bodies.iter().all(|b| material::body_material(doc, b).as_deref() == Some(first.as_str())).then_some(first)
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

fn apply(viewport: &Entity<Viewport>, bodies: Vec<String>, id: Option<String>, cx: &mut App) {
    if bodies.is_empty() {
        return;
    }
    viewport.update(cx, |v, cx| {
        let edited = v.edit_step(
            None,
            Some(t_("render.tab.material")),
            move |d| {
                material::assign(d, &bodies, id.as_deref());
                Ok(())
            },
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: not applied: {e}");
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

/// The tint depth slider's write for a press at `frac`, None when it lands on the depth shown.
pub fn depth_write(stored: f32, frac: f32) -> Option<f32> {
    let (lo, hi) = TINT_DEPTH_RANGE;
    let v = slider_value(lo, hi, 1.0, frac);
    ((v - stored.clamp(lo, hi)).abs() > 1e-4).then_some(v)
}

fn ball(color: u32, size: f32) -> Div {
    div().size(px(size)).flex_none().rounded(px(R_PILL)).bg(rgb(color))
}

pub(super) fn preview(shown: Shown<Arc<RenderImage>>, color: u32, side: f32, dot: f32) -> Div {
    let frame = div().size(px(side)).flex_none().flex().items_center().justify_center();
    match shown {
        Shown::Image(i) | Shown::Held(i) => frame
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .overflow_hidden()
            .child(img(i).size_full().rounded(px(FLOAT_CHIP_RADIUS)).object_fit(ObjectFit::Cover)),
        Shown::Dot => frame.child(ball(color, dot)),
    }
}

/// As FC1's library tile, the preview fills the tile's width; without a render it is a flat colour square, not an
/// empty box that reads as a failed image.
fn tile_preview(shown: Shown<Arc<RenderImage>>, color: u32, t: &Theme) -> Div {
    let frame = div().w_full().aspect_square().flex_none().rounded(px(R_SM)).squircle().overflow_hidden();
    match shown {
        Shown::Image(i) | Shown::Held(i) => {
            frame.bg(rgb(BALL_BACKDROP)).child(img(i).size_full().rounded(px(R_SM)).object_fit(ObjectFit::Cover))
        }
        Shown::Dot => frame.border_1().border_color(t.line).bg(rgb(color)),
    }
}

const BALL_BACKDROP: u32 = 0x24272b;

impl Shell {
    /// The library and the picked material's fields scroll apart, so a pick deep in the library shows its fields.
    pub(super) fn material_tab(&self, t: &Theme, cx: &App) -> Vec<AnyElement> {
        let v = self.viewport.read(cx);
        let doc = v.doc();
        let library = material::library(doc);
        let (picks, picked, worn) = focus(v, &library, cx);
        let many = picks.keys.len() > 1;
        let usage = usage(doc, v.bodies().iter().map(|b| b.id.as_str()));
        let bloom_on = v.display().trace.bloom > 0.0;
        let scope: Scope = (self.viewport.entity_id().as_u64(), v.opened());
        let mut looks: Vec<(String, String, PageMaterial)> = library
            .iter()
            .filter_map(|m| {
                let f = material::finish_in(m, &library)?;
                let page = page_material(Some(&f));
                Some((material::id_of(m)?.to_string(), appearance_key(&page), page))
            })
            .collect();
        let picked_entry = picked.as_ref().and_then(|id| library.iter().find(|m| material::id_of(m) == Some(id)));
        let sides = picked_entry.map(|m| {
            let (id, own) = (material::id_of(m).unwrap_or_default(), material::own_finish(m));
            own.map_or_else(Vec::new, |own| material_parts::sides(id, &Graph::of_material(m), &own, &library))
        });
        let sides = sides.unwrap_or_default();
        for side in &sides {
            let page = page_material(Some(&side.look));
            let id = material_parts::side_id(picked.as_deref().unwrap_or_default(), side.key);
            looks.push((id, appearance_key(&page), page));
        }
        let picked_first = looks.iter().filter(|l| picked.as_deref() == Some(l.0.as_str()));
        let others = looks.iter().filter(|l| picked.as_deref() != Some(l.0.as_str()));
        previews::want(picked_first.chain(others).map(|l| (l.1.clone(), l.2.clone())).collect(), cx);
        let lit = |id: &str| if many { picks.has(id) } else { picked.as_deref() == Some(id) };

        let q = query(cx);
        let shows = |m: &Value| {
            material::finish_in(m, &library)
                .is_some_and(|f| matches(&q, material::name_of(m), &finish_words(&f), f.base_color))
        };
        let search = div()
            .flex()
            .items_center()
            .gap(px(S_1))
            .px(px(S_2))
            .border_1()
            .border_color(t.line)
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .bg(t.panel_2)
            .child(icon("search", S_4, t.text_mute))
            .children(cx.try_global::<Search>().map(|s| {
                div().flex_1().min_w_0().child(
                    Input::new(&s.0).appearance(false).bordered(false).focus_bordered(false).text_size(px(FS_SMALL)),
                )
            }));

        let key_of = |id: &str| looks.iter().find(|l| l.0 == id).map(|l| l.1.as_str()).unwrap_or_default();
        let shown_ids: Rc<Vec<String>> =
            Rc::new(library.iter().filter(|m| shows(m)).filter_map(material::id_of).map(str::to_string).collect());
        let used_ids: Rc<Vec<String>> =
            Rc::new(shown_ids.iter().filter(|id| usage.contains_key(*id)).cloned().collect());
        let target = targets(v);
        let tiles = library.iter().filter(|m| shows(m)).filter_map(|m| {
            let id = material::id_of(m)?.to_string();
            let f = material::finish_in(m, &library)?;
            let shown = previews::shown(scope, &id, key_of(&id), cx);
            let name = material::name_of(m).to_string();
            let words = finish_words(&f);
            let on = lit(&id);
            let is_worn = worn.as_deref() == Some(id.as_str());
            let (vp, apply_to, apply_faces_to) = (self.viewport.clone(), target.bodies.clone(), target.faces.clone());
            let carried = MaterialCarried { id: id.clone(), name: name.clone().into(), color: f.base_color };
            let (menu_vp, menu_id, order) = (self.viewport.clone(), id.clone(), shown_ids.clone());
            let tile_id = SharedString::from(format!("rd-mat-{id}"));
            Some(motion::hover_wash(
                tile_id.clone(),
                div()
                    .id(tile_id)
                    .debug_selector(|| format!("rd-mat-{id}"))
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(S_0))
                    .p(px(S_1))
                    .border_1()
                    .rounded(px(FLOAT_TILE_RADIUS))
                    .squircle()
                    .border_color(if on { t.accent } else { t.line })
                    .bg(if on { t.accent_tint_2 } else { t.panel_2 })
                    .cursor_pointer()
                    .child(tile_preview(shown, f.base_color, t))
                    .child(text(t, FS_MICRO).w_full().truncate().text_color(t.text_mute).child(words))
                    .child(text(t, FS_SMALL).w_full().truncate().child(name))
                    .when(is_worn, |d| {
                        d.child(div().absolute().top(px(S_2)).right(px(S_2)).child(icon(
                            "check",
                            S_2 + S_1,
                            t.accent_hot,
                        )))
                    })
                    .on_drag(carried, |c, _, _, cx| material_drop::ghost(c, cx))
                    .tooltip(crate::ui::tooltip::text(t_("render.mat.tileDrag")))
                    .on_mouse_down(MouseButton::Right, move |e, window, cx| {
                        cx.stop_propagation();
                        mat_library::tile_menu(&menu_vp, &menu_id, e.position, window, cx)
                    })
                    .on_click(move |e, _, cx| {
                        if e.click_count() >= 2 {
                            mat_library::set_picks(mat_library::only(&id), cx);
                            apply_picks(&vp, apply_faces_to.clone(), apply_to.clone(), Some(id.clone()), cx);
                        } else {
                            mat_library::click(&order, &id, e, cx);
                        }
                    }),
                tile_wash(t, on),
            ))
        });
        let grid = div().grid().grid_cols(2).gap(px(S_2)).children(tiles);
        let vp = self.viewport.clone();
        let like = picked.as_ref().filter(|_| !many).and_then(|id| {
            let m = library.iter().find(|m| material::id_of(m) == Some(id.as_str()))?;
            Some((id.clone(), material::name_of(m).to_string()))
        });
        let new = chip(t, "rd-mat-new", format!("+ {}", t_("render.mat.new")), false, true)
            .tooltip(crate::ui::tooltip::text(t_("render.mat.newTitle")))
            .on_click(move |e, window, cx| mat_library::new_menu(&vp, like.clone(), e.position(), window, cx));
        let lib_head = div()
            .flex()
            .items_start()
            .justify_between()
            .child(head(t, format!("{} {}", t_("render.mat.library"), library.len())))
            .child(new);
        let used: Vec<AnyElement> = library
            .iter()
            .filter(|m| shows(m))
            .filter_map(|m| {
                let id = material::id_of(m)?.to_string();
                let &(n_bodies, n_faces) = usage.get(&id)?;
                let f = material::finish_in(m, &library)?;
                let on = lit(&id);
                let mut counts = div().flex().flex_col().items_end().flex_none().text_color(t.text_mute);
                if n_bodies > 0 {
                    counts = counts.child(t_with("render.mat.usedBodies", &[("n", n_bodies.into())]));
                }
                if n_faces > 0 {
                    counts = counts.child(t_with("render.mat.usedFaces", &[("n", n_faces.into())]));
                }
                let carried = MaterialCarried {
                    id: id.clone(),
                    name: material::name_of(m).to_string().into(),
                    color: f.base_color,
                };
                let shown = previews::shown(scope, &id, key_of(&id), cx);
                let text_col = div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(text(t, FS_SMALL).truncate().child(material::name_of(m).to_string()))
                    .child(text(t, FS_MICRO).truncate().text_color(t.text_mute).child(finish_words(&f)));
                let (menu_vp, menu_id, order) = (self.viewport.clone(), id.clone(), used_ids.clone());
                let row_id = SharedString::from(format!("rd-used-{id}"));
                Some(
                    motion::hover_wash(
                        row_id.clone(),
                        div()
                            .id(row_id)
                            .flex()
                            .items_center()
                            .gap(px(S_2))
                            .px(px(S_1))
                            .py(px(S_0))
                            .rounded(px(FLOAT_CHIP_RADIUS))
                            .squircle()
                            .when(on, |d| d.bg(t.accent_tint_2))
                            .cursor_pointer()
                            .child(preview(shown, f.base_color, S_7, S_4))
                            .child(text_col)
                            .child(text(t, FS_MICRO).child(counts))
                            .on_drag(carried, |c, _, _, cx| material_drop::ghost(c, cx))
                            .on_mouse_down(MouseButton::Right, move |e, window, cx| {
                                cx.stop_propagation();
                                mat_library::tile_menu(&menu_vp, &menu_id, e.position, window, cx)
                            })
                            .on_click(move |e, _, cx| mat_library::click(&order, &id, e, cx)),
                        tile_wash(t, on),
                    )
                    .into_any_element(),
                )
            })
            .collect();
        let mut out = vec![search.into_any_element()];
        if !used.is_empty() {
            let used_head = head(t, format!("{} {}", t_("render.mat.inDocument"), used.len()));
            out.push(div().flex().flex_col().gap(px(S_0)).child(used_head).children(used).into_any_element());
        }
        out.push(div().flex().flex_col().child(lib_head).child(grid).into_any_element());
        if shown_ids.is_empty() {
            let empty = if q.trim().is_empty() { "render.mat.none" } else { "render.mat.noMatch" };
            out.push(hint(t, t_(empty)).into_any_element());
        }
        let library_pane = pane("rd-library")
            .when_some(cx.try_global::<mat_library::Pane>(), |d, p| d.track_scroll(&p.scroll).track_focus(&p.focus))
            .children(out)
            .into_any_element();

        let mut out = Vec::new();
        if many {
            out.push(self.picked_section(&picks.keys, &usage, t).into_any_element());
        } else if picked.is_none() {
            out.push(hint(t, t_("render.mat.howto")).into_any_element());
        }
        if let Some((m, f)) = picked.as_ref().and_then(|id| {
            let m = library.iter().find(|m| material::id_of(m) == Some(id.as_str()))?;
            Some((m, material::own_finish(m)?))
        }) {
            let id = material::id_of(m).unwrap_or_default();
            let shown = previews::shown(scope, id, key_of(id), cx);
            out.push(
                {
                    let parts = sides.iter().map(|side| {
                        let at = material_parts::side_id(id, side.key);
                        let shown = previews::shown(scope, &at, key_of(&at), cx);
                        material_parts::side_row(t, &self.viewport, id, side, &library, shown)
                    });
                    let parts = parts.collect();
                    self.material_fields(t, m, &f, shown, (parts, &library), bloom_on, cx)
                }
                .into_any_element(),
            );
        }

        let Targets { faces, bodies, what, n } = target;
        let vp = self.viewport.clone();
        let chosen = picked.clone();
        let (apply_to, apply_faces_to) = (bodies.clone(), faces.clone());
        let mut apply_button =
            Button::new("rd-mat-apply", t_with("render.mat.applyTo", &[("what", what.into()), ("n", n.into())]))
                .primary()
                .full_width();
        apply_button = if n > 0 && chosen.is_some() {
            apply_button.on_click(move |_, _, cx| {
                apply_picks(&vp, apply_faces_to.clone(), apply_to.clone(), chosen.clone(), cx)
            })
        } else {
            apply_button.disabled(true)
        };
        let vp = self.viewport.clone();
        let (clear_from, clear_faces) = (bodies.clone(), faces.clone());
        let mut clear = Button::new("rd-mat-clear", t_("render.mat.clearSelection"));
        let clearable = match doc {
            Some(d) if !faces.is_empty() => faces.iter().any(|(b, f)| material::face_material(d, b, *f).is_some()),
            Some(d) => bodies.iter().any(|b| material::body_material(d, b).is_some()),
            None => false,
        };
        clear = if clearable {
            clear.on_click(move |_, _, cx| apply_picks(&vp, clear_faces.clone(), clear_from.clone(), None, cx))
        } else {
            clear.disabled(true)
        };
        // Always there, a row that grew at a pick would move the tile under the pointer.
        let mut delete = Button::new("rd-mat-delete", t_("render.mat.delete"));
        delete = match picked.clone() {
            Some(id) => {
                let vp = self.viewport.clone();
                delete.on_click(move |_, window, cx| mat_library::delete(&vp, vec![id.clone()], window, cx))
            }
            None => delete.disabled(true),
        };
        let apply_row = div()
            .debug_selector(|| "rd-apply".into())
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(S_1))
            .p(px(S_3))
            .border_t_1()
            .border_color(t.line)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(S_1))
                    .child(div().flex_auto().child(apply_button))
                    .child(clear)
                    .child(delete),
            )
            .children(apply_reason(n, picked.is_some()).map(|key| hint(t, t_(key))));
        let (vp_in, vp_out) = (self.viewport.clone(), self.viewport.clone());
        out.push(
            div()
                .flex()
                .gap(px(S_1))
                .child(
                    Button::new("rd-mat-import", t_("render.mat.import"))
                        .on_click(move |_, _, cx| mat_library::import(&vp_in, cx)),
                )
                .child(
                    Button::new("rd-mat-export", t_("render.mat.export"))
                        .on_click(move |_, _, cx| mat_library::export(&vp_out, cx)),
                )
                .into_any_element(),
        );
        out.push(self.printed_section(t, cx));
        // Named by the material, so another one's fields start at their top.
        let details = pane(format!("rd-details-{}", picked.as_deref().unwrap_or_default()))
            .debug_selector(|| "rd-details".into())
            .border_t_1()
            .border_color(t.line)
            .children(out);
        vec![library_pane, details.into_any_element(), apply_row.into_any_element()]
    }

    /// RenderMaterials.vue's "N materials picked": what can be done to several at once.
    fn picked_section(&self, ids: &[String], usage: &HashMap<String, (usize, usize)>, t: &Theme) -> Div {
        let worn = mat_library::worn_among(usage, ids);
        let (vp, all) = (self.viewport.clone(), ids.to_vec());
        let mut off = Button::new("rd-mat-unassign", t_("render.mat.unassignPicked"));
        off = if worn.is_empty() {
            off.disabled(true)
        } else {
            off.on_click(move |_, _, cx| mat_library::unassign(&vp, worn.clone(), cx))
        };
        let vp = self.viewport.clone();
        let delete = Button::new("rd-mat-delete-picked", t_("render.mat.delete"))
            .on_click(move |_, window, cx| mat_library::delete(&vp, all.clone(), window, cx));
        let deselect = Button::new("rd-mat-deselect", t_("render.mat.deselect"))
            .on_click(|_, _, cx| mat_library::set_picks(Rows::default(), cx));
        div()
            .flex()
            .flex_col()
            .child(head(t, t_with("render.mat.picked", &[("n", ids.len().into())])))
            .child(div().flex().flex_wrap().gap(px(S_1)).child(off).child(delete).child(deselect))
    }

    /// The Printed look: the switch and its layer height.
    fn printed_section(&self, t: &Theme, cx: &App) -> AnyElement {
        let studio = self.viewport.read(cx).display().studio;
        let vp = self.viewport.clone();
        let toggle = widgets::toggle(t, "rd-printed", t_("render.printed.toggle"), studio.printed, true)
            .mx(-px(S_2))
            .on_click(move |_, _, cx| edit(&vp, cx, |d| d.studio.printed = !d.studio.printed));
        let vp = self.viewport.clone();
        let set_height: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
            let h = slider_value(MIN_LAYER_HEIGHT, MAX_LAYER_HEIGHT, LAYER_HEIGHT_STEP, f);
            if (vp.read(cx).display().studio.layer_height - h).abs() > 1e-4 {
                edit(&vp, cx, |d| d.studio.layer_height = h);
            }
        });
        let frac = slider_frac(MIN_LAYER_HEIGHT, MAX_LAYER_HEIGHT, studio.layer_height);
        let height = row(
            t,
            t_("toolbox.field.layerHeight"),
            slider(t, "rd-layer-height", frac, studio.printed.then_some(set_height)),
            Some(format!("{:.2} mm", studio.layer_height)),
        );
        div()
            .flex()
            .flex_col()
            .child(head(t, t_("render.printed.title")))
            .child(toggle)
            .child(height)
            .child(hint(t, t_("render.printed.hint")))
            .into_any_element()
    }

    fn picker(&self, id: &str, which: Colour, value: u32) -> ColourPicker {
        let (vp, id) = (self.viewport.clone(), id.to_string());
        ColourPicker::new(SharedString::from(format!("rd-mat-{}-{id}", which.key())), value)
            .on_change(move |rgb, done, cx| set_colour(&vp, id.clone(), which, Some(rgb), done, cx))
    }

    #[allow(clippy::too_many_arguments)]
    fn material_fields(
        &self,
        t: &Theme,
        m: &Value,
        f: &Finish,
        shown: Shown<Arc<RenderImage>>,
        (mut parts, library): (Vec<AnyElement>, &[Value]),
        bloom_on: bool,
        cx: &App,
    ) -> Div {
        let id = material::id_of(m).unwrap_or_default().to_string();
        let name = mat_library::name_input(&id, cx).map(|input| {
            let field =
                div().border_1().border_color(t.line).rounded(px(FLOAT_CHIP_RADIUS)).squircle().bg(t.panel_2).child(
                    Input::new(&input).appearance(false).bordered(false).focus_bordered(false).text_size(px(FS_SMALL)),
                );
            row(t, t_("render.mat.name"), field, None)
        });
        let graph = Graph::of_material(m);
        let bsdf = graph.principled().map(|p| p.id.clone()).unwrap_or_default();
        let inputs = shader_graph::spec(shader_graph::PRINCIPLED).map(|s| s.inputs).unwrap_or_default();
        if let Some(mix) = material_parts::made_of(&graph).filter(|n| n.kind == shader_graph::MIX_MATERIALS) {
            let label = shader_editor::input_label("t");
            let plug = self.plug_chip(t, &id, &mix.id, "t", Socket::Float);
            let fed = mix.links.get("t").and_then(|from| graph.source_node(from)).filter(|n| !n.muted);
            parts.push(match fed {
                Some(src) => self.linked_input(t, &id, (&mix.id, "t", label), (&graph, src), plug, cx),
                None => {
                    let now = mix.number("t", 0.5);
                    let (vp, mid, nid) = (self.viewport.clone(), id.clone(), mix.id.clone());
                    let set: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |frac, cx| {
                        let v = (frac * 100.).round() / 100.;
                        shader_editor::set_param(&vp, &mid, &nid, "t", shader_graph::rounded(v), cx);
                    });
                    let value = self.value_field(t, (&id, &mix.id, "t"), (0., 1.), now, format!("{now:.2}"), cx);
                    let bar = own_step(&self.viewport, slider(t, "rd-mat-mix-amount", now, Some(set)));
                    let bar = div().flex_1().min_w_0().child(bar);
                    field_row(t, label, div().flex().items_center().gap(px(S_1)).child(bar).child(plug), value)
                }
            });
        }
        let inputs = if material_parts::uses_own(&graph) { inputs } else { &[] };
        let rows = inputs.iter().map(|input| {
            let label = shader_editor::input_label(input.key);
            let plug = self.plug_chip(t, &id, &bsdf, input.key, input.socket);
            if let Some(src) = graph.source_of(input.key) {
                return self.linked_input(t, &id, (&bsdf, input.key, label), (&graph, src), plug, cx);
            }
            let (control, value) = self.input_control(t, &id, &bsdf, m, f, shown.clone(), input, cx);
            let control = div().flex().items_center().gap(px(S_1)).child(div().flex_1().min_w_0().child(control));
            let el = match value {
                Some(value) => field_row(t, label, control.child(plug), value),
                None => row(t, label, control.child(plug), None),
            };
            match input.key {
                "emission" if f.emission_strength > 0.0 && !bloom_on => {
                    div().flex().flex_col().child(el).child(hint(t, t_("render.mat.emissionBloom"))).into_any_element()
                }
                _ => el,
            }
        });
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(S_1))
                    .child(div().flex_1().min_w_0().child(head(t, material::name_of(m).to_string())))
                    .child(material_parts::mix_chip(t, &self.viewport, &id))
                    .child(chip(t, "rd-mat-edit-nodes", t_("render.mat.editNodes"), false, true).on_click({
                        let id = id.clone();
                        move |_, _, cx| shader_editor::open(id.clone(), cx)
                    })),
            )
            .children(name)
            .children(parts)
            .children(rows.collect::<Vec<_>>())
            .children(shader_editor::not_drawn(&id, &graph, f, library).map(|line| hint(t, line)))
    }

    /// The control of an unlinked Material node input, the same one its row on the node holds, and its value field.
    #[allow(clippy::too_many_arguments)]
    fn input_control(
        &self,
        t: &Theme,
        id: &str,
        bsdf: &str,
        m: &Value,
        f: &Finish,
        shown: Shown<Arc<RenderImage>>,
        input: &shader_graph::Input,
        cx: &App,
    ) -> (AnyElement, Option<AnyElement>) {
        let key = input.key;
        match (input.socket, shader_graph::principled_store(key)) {
            (Socket::Float, Some(store)) => {
                let (lo, hi) = (input.lo, input.hi);
                let now = shader_graph::principled_value(key, f);
                let (vp, mid) = (self.viewport.clone(), id.to_string());
                let set: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |frac, cx| {
                    let v = match store {
                        Store::TintDepth => depth_write(now, frac),
                        _ => Some(slider_value(lo, hi, 0.01, frac)).filter(|v| (v - now).abs() > 1e-4),
                    };
                    if let Some(v) = v {
                        shader_editor::set_principled(&vp, &mid, key, v, cx);
                    }
                });
                let readout = match store {
                    Store::TintDepth => format!("{now:.0} mm"),
                    _ => format!("{now:.2}"),
                };
                let frac = slider_frac(lo, hi, now);
                let sid = static_id(format!("rd-mat-{key}"));
                let value = self.value_field(t, (id, bsdf, key), (lo, hi), now, readout, cx);
                (own_step(&self.viewport, slider(t, sid, frac, Some(set))).into_any_element(), Some(value))
            }
            (Socket::Color, Some(Store::Colour(Colour::Base))) => {
                let el = div()
                    .flex()
                    .items_center()
                    .gap(px(S_2))
                    .child(preview(shown, f.base_color, 2. * S_6, S_7 + S_2))
                    .child(self.picker(id, Colour::Base, f.base_color))
                    .child(text(t, FS_MICRO).text_color(t.text_mute).child(format!("#{:06x}", f.base_color)));
                (el.into_any_element(), None)
            }
            (Socket::Color, Some(Store::Colour(Colour::Scatter))) => {
                let now = material::scatter_colour(f);
                let el = div()
                    .flex()
                    .items_center()
                    .gap(px(S_2))
                    .child(self.picker(id, Colour::Scatter, now))
                    .child(text(t, FS_MICRO).text_color(t.text_mute).child(format!("#{now:06x}")));
                (el.into_any_element(), None)
            }
            (Socket::Color, Some(Store::Colour(Colour::Tint))) => {
                let tinted = material::has_tint(m);
                let (vp, mid) = (self.viewport.clone(), id.to_string());
                let clear = chip(t, "rd-mat-tint-clear", t_("render.mat.clearColour"), false, true)
                    .on_click(move |_, _, cx| set_colour(&vp, mid.clone(), Colour::Tint, None, true, cx));
                let el = div()
                    .flex()
                    .items_center()
                    .gap(px(S_2))
                    .child(self.picker(id, Colour::Tint, material::shown_tint(m)))
                    .when(tinted, |d| {
                        d.child(text(t, FS_MICRO).text_color(t.text_mute).child(format!("#{:06x}", f.absorption_color)))
                            .child(clear)
                    });
                (el.into_any_element(), None)
            }
            _ => (div().into_any_element(), None),
        }
    }

    /// A row's value field, typing into it sets the node value as one undo step.
    fn value_field(
        &self,
        t: &Theme,
        (material, node, key): (&str, &str, &str),
        range: (f32, f32),
        now: f32,
        shown: String,
        cx: &App,
    ) -> AnyElement {
        let id = format!("rd-val-{node}-{key}");
        let (vp, mid, nid, k) = (self.viewport.clone(), material.to_string(), node.to_string(), key.to_string());
        let field_id = id.clone();
        value_field::field(t, 1.0, &id, shown, (value_field::W, value_field::H), cx)
            .on_click(move |_, _, cx| {
                let (vp, mid, nid, k) = (vp.clone(), mid.clone(), nid.clone(), k.clone());
                let commit = Rc::new(move |v, cx: &mut App| shader_editor::set_typed(&vp, &mid, &nid, &k, v, cx));
                let entry = value_field::Entry::new(field_id.clone(), format!("{now:.2}"), range, commit);
                if !value_field::is_active(cx, &field_id) {
                    value_field::begin(entry, cx);
                }
            })
            .into_any_element()
    }

    /// The chip that plugs a new source node into a Material node input, and its menu of sources. Empty for an input
    /// the renderers cannot draw a link into, the hint under the panel names those once linked.
    fn plug_chip(&self, t: &Theme, material: &str, bsdf: &str, key: &'static str, socket: Socket) -> AnyElement {
        if !shader_program::drawn(key) {
            return div().into_any_element();
        }
        let (vp, mid, to) = (self.viewport.clone(), material.to_string(), bsdf.to_string());
        chip(t, static_id(format!("rd-plug-{key}")), "+".into(), false, true)
            .tooltip(crate::ui::tooltip::text(t_("shader.plug")))
            .on_click(move |e, window, cx| {
                let rows = shader_graph::pluggable(socket)
                    .into_iter()
                    .map(|kind| {
                        let (vp, mid, to) = (vp.clone(), mid.clone(), to.clone());
                        MenuRow::Item(MenuItem::call(shader_editor::node_name(kind), move |_, cx| {
                            let e = Edit::Plug { kind: kind.into(), to: to.clone(), input: key.into() };
                            shader_editor::edit(&vp, &mid, e, None, cx);
                        }))
                    })
                    .collect();
                overlay::open_menu(window, cx, e.position(), rows);
            })
            .into_any_element()
    }

    /// A Material node input fed by a node: its source as a sub panel holding the source's settings, folded by a click.
    fn linked_input(
        &self,
        t: &Theme,
        material: &str,
        (to, input, label): (&str, &str, String),
        (g, src): (&Graph, &Node),
        plug: AnyElement,
        cx: &App,
    ) -> AnyElement {
        let fold_key = format!("{material}:{input}");
        let open = !cx.try_global::<Folded>().is_some_and(|f| f.0.contains(&fold_key));
        let title = format!(
            "{} {label}: {}",
            if open { "\u{25be}" } else { "\u{25b8}" },
            shader_guide::name_of(g, &src.id, shader_editor::node_name)
        );
        let title = text(t, FS_SMALL)
            .id(SharedString::from(format!("rd-sub-{input}")))
            .flex_1()
            .min_w_0()
            .truncate()
            .cursor_pointer()
            .text_color(t.text_dim)
            .child(title)
            .on_click(move |_, _, cx| {
                let f = &mut cx.default_global::<Folded>().0;
                if !f.remove(&fold_key) {
                    f.insert(fold_key.clone());
                }
                cx.refresh_windows();
            });
        let (vp, mid, to, key) = (self.viewport.clone(), material.to_string(), to.to_string(), input.to_string());
        let unplug = chip(t, static_id(format!("rd-unplug-{input}")), "\u{00d7}".into(), false, true)
            .tooltip(crate::ui::tooltip::text(t_("shader.unplug")))
            .on_click(move |_, _, cx| {
                shader_editor::edit(&vp, &mid, Edit::Unlink { to: to.clone(), input: key.clone() }, None, cx);
            });
        let header = div().flex().items_center().gap(px(S_1)).mb(px(S_1)).child(title).child(plug).child(unplug);
        let mut body = div().flex().flex_col().pl(px(S_2)).ml(px(S_1)).border_l_1().border_color(t.line);
        if open {
            let finish = Finish::plain(0);
            for (key, param) in src.spec().map(|s| s.params).unwrap_or_default().iter().filter(|p| src.shows(p.0)) {
                let label = t_(&format!("shader.param.{key}"));
                let (vp, mid, nid) = (self.viewport.clone(), material.to_string(), src.id.clone());
                let el = match *param {
                    Param::Float { lo, hi, .. } | Param::Whole { lo, hi, .. } => {
                        let now = src.value(key, &finish);
                        let step = if src.whole(key) { 1. } else { 100. };
                        let set: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |frac, cx| {
                            let v = ((lo + frac * (hi - lo)) * step).round() / step;
                            shader_editor::set_param(&vp, &mid, &nid, key, shader_graph::rounded(v), cx);
                        });
                        let sid = static_id(format!("rd-sub-{input}-{key}"));
                        let text = shader_editor::shown(src, key, now);
                        let value = self.value_field(t, (material, &src.id, key), (lo, hi), now, text, cx);
                        let track = slider(t, sid, slider_frac(lo, hi, now), Some(set));
                        field_row(t, label, own_step(&self.viewport, track), value)
                    }
                    Param::Colour(default) => {
                        let now = shader_graph::colour_param(src, key, default);
                        let picker = ColourPicker::new(SharedString::from(format!("rd-sub-{input}-{key}")), now)
                            .on_change(move |rgb, done, cx| {
                                shader_editor::set_param(&vp, &mid, &nid, key, shader_graph::hex(rgb), cx);
                                if done {
                                    vp.update(cx, |v, _| v.close_step());
                                }
                            });
                        row(t, label, picker, None)
                    }
                    Param::Choice(options) => {
                        let now = src.text(key).and_then(|v| options.iter().position(|o| *o == v)).unwrap_or(0);
                        let next = options[(now + 1) % options.len()];
                        let c = chip(
                            t,
                            static_id(format!("rd-sub-{input}-{key}")),
                            t_(&format!("shader.op.{}", options[now])),
                            false,
                            true,
                        )
                        .on_click(move |_, _, cx| {
                            shader_editor::set_param(&vp, &mid, &nid, key, Value::from(next), cx);
                            vp.update(cx, |v, _| v.close_step());
                        });
                        row(t, label, c, None)
                    }
                    Param::Picture => {
                        let file = super::picture_node::file_row(src);
                        let c = chip(t, static_id(format!("rd-sub-{input}-{key}")), file.text, file.warns, true)
                            .when_some(file.note, |d, note| d.tooltip(crate::ui::tooltip::text(note)))
                            .on_click(move |_, _, cx| super::picture_node::choose(&vp, &mid, &nid, cx));
                        row(t, label, c, None)
                    }
                    // No Library material node gives what an input here takes.
                    Param::Material => continue,
                    Param::Stops => {
                        let id = format!("rd-sub-{input}-{key}");
                        let bar = ramp_editor::bar(t, 1.0, &id, &self.viewport, material, src, cx);
                        let stop = ramp_editor::stop_row(t, 1.0, &id, &self.viewport, material, src, cx);
                        div()
                            .flex()
                            .flex_col()
                            .mb(px(S_1))
                            .child(div().flex().child(bar))
                            .child(div().flex().child(stop))
                            .into_any_element()
                    }
                    Param::Curve => {
                        let id = format!("rd-sub-{input}-{key}");
                        let plot = curve_editor::plot(t, 1.0, &id, &self.viewport, material, src, cx);
                        let point = curve_editor::point_row(t, 1.0, &id, &self.viewport, material, src, cx);
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(S_1))
                            .mb(px(S_1))
                            .child(div().flex().child(plot))
                            .child(div().flex().child(point))
                            .into_any_element()
                    }
                };
                body = body.child(el);
            }
            for (k, from) in src.links.iter().filter(|(k, _)| src.input(k).is_some()) {
                let Some(from) = g.source_node(from) else { continue };
                let line = format!(
                    "{}: {}",
                    shader_editor::input_label(k),
                    shader_guide::name_of(g, &from.id, shader_editor::node_name)
                );
                body = body.child(hint(t, line));
            }
        }
        div().flex().flex_col().mb(px(S_1)).child(header).when(open, |d| d.child(body)).into_any_element()
    }
}

#[derive(Default)]
struct Folded(std::collections::HashSet<String>);

impl Global for Folded {}

/// Slider ids are static, these few (input times param) are made once.
fn static_id(id: String) -> &'static str {
    thread_local! {
        static IDS: std::cell::RefCell<std::collections::HashSet<&'static str>> = Default::default();
    }
    IDS.with(|ids| {
        let mut ids = ids.borrow_mut();
        if let Some(found) = ids.get(id.as_str()) {
            return *found;
        }
        let leaked: &'static str = Box::leak(id.into_boxed_str());
        ids.insert(leaked);
        leaked
    })
}
