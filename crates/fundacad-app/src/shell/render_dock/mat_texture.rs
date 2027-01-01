//! The Material tab's Texture section: how large the material's patterns are and how they lie on the part.

#[cfg(test)]
#[path = "mat_texture_tests.rs"]
mod tests;

use std::rc::Rc;
use std::sync::Arc;

use glam::{Mat3, Quat, Vec3};
use gpui::*;
use serde_json::Value;

use super::mat_fields::{grid, slide, static_id, value_box, Fold, Setter};
use super::{mat_library, mat_state, mat_target, Targets};
use crate::i18n::{t as t_, t_with};
use crate::overlay::{toast, Toast};
use crate::shell::render_dock::{chip, chips, hint, shader_editor, slider_frac, slider_value};
use crate::theme::Theme;
use crate::viewport::long_side;
use crate::viewport::placement::{self, Placement, Refused, Row};
use crate::viewport::scene::{bodies_box, Body};
use crate::viewport::shader_graph::{Graph, Node};
use crate::viewport::{material, Viewport};

const KEY: &str = "texture";
/// What the Size slider spans, a typed one takes all the node does.
const SIZES: (f32, f32) = (0.1, 10.0);

fn label(row: Row) -> String {
    t_(match row {
        Row::Size => "field.size",
        Row::Turn => "render.rotation",
        Row::Tilt => "shader.param.tilt",
        Row::Roll => "render.texture.roll",
        Row::MoveX => "shader.param.moveX",
        Row::MoveY => "shader.param.moveY",
        Row::MoveZ => "shader.param.moveZ",
    })
}

fn shown(row: Row, now: Option<f32>) -> String {
    match (now, row) {
        (None, _) => t_("prefs.pad.mixed"),
        (Some(v), Row::Size) => format!("{v:.2}×"),
        (Some(v), _) if row.turns() => format!("{v:.0}°"),
        (Some(v), _) => format!("{v:.1} mm"),
    }
}

/// Size runs by factors, so its middle is the size the pattern was made in.
fn frac_of(row: Row, v: f32) -> f32 {
    let (lo, hi) = if row == Row::Size { SIZES } else { row.range() };
    if row == Row::Size {
        slider_frac(lo.ln(), hi.ln(), v.max(1e-3).ln())
    } else {
        slider_frac(lo, hi, v)
    }
}

fn value_at(row: Row, frac: f32) -> f32 {
    let (lo, hi) = row.range();
    match row {
        Row::Size => {
            let v = SIZES.0 * (SIZES.1 / SIZES.0).powf(frac.clamp(0., 1.));
            (v * 100.).round() / 100.
        }
        _ => slider_value(lo, hi, 1., frac),
    }
}

fn write(vp: &Entity<Viewport>, id: &str, row: Row, v: f32, done: bool, cx: &mut App) {
    mat_state::hold_open(KEY, cx);
    let Some(g) = material::entry(vp.read(cx).doc(), id).map(|m| Graph::of_material(&m)) else { return };
    let Some(stored) = taken(placement::with(&g, row, v), cx) else { return };
    let (step, id) = (format!("material:{id}:{}", row.key()), id.to_string());
    let edit = move |d: &mut material::Doc| material::set_graph(d, &id, stored.clone());
    let done = vp.update(cx, |vp, cx| {
        let edited = vp.edit_step(Some(step), Some(t_("render.tab.material")), edit, cx);
        if done {
            vp.close_step();
        }
        edited
    });
    if let Err(why) = done {
        toast(cx, Toast::error(why));
    }
}

/// How far off an axis the grain may run and still light its chip, as a cosine.
const ON_AXIS: f32 = 0.9999;

fn sides(body: Option<&Arc<Body>>) -> Vec3 {
    body.and_then(|b| bodies_box([&**b])).map_or(Vec3::ONE, |(lo, hi)| hi - lo)
}

/// The one body picked, when it wears `id`.
fn wearer(v: &Viewport, target: &Targets, id: &str) -> Option<Arc<Body>> {
    let [one] = &target.bodies[..] else { return None };
    let worn = target.faces.is_empty() && material::body_material(v.doc()?, one).as_deref() == Some(id);
    v.bodies().iter().find(|b| worn && b.id == *one).cloned()
}

fn lay_along(vp: &Entity<Viewport>, id: &str, axis: Vec3, cx: &mut App) {
    mat_state::hold_open(KEY, cx);
    let v = vp.read(cx);
    let Some(g) = material::entry(v.doc(), id).map(|m| Graph::of_material(&m)) else { return };
    let sides = sides(wearer(v, &super::targets(v, cx), id).as_ref());
    let frame = Mat3::from_quat(Quat::from_rotation_arc(Vec3::X, axis));
    let Some(stored) = taken(placement::along(&g, frame, sides), cx) else { return };
    let id = id.to_string();
    let edit = move |d: &mut material::Doc| material::set_graph(d, &id, stored.clone());
    mat_library::edit(vp, None, "render.tab.material", edit, cx);
}

/// The graph as the document keeps it, or a message that says why there is none.
fn taken(g: Result<Graph, Refused>, cx: &mut App) -> Option<Option<Value>> {
    match g {
        Ok(next) => return Some(next.stored()),
        Err(Refused::TooBig(inputs)) => toast(cx, Toast::error(shader_editor::too_big(&inputs))),
        Err(Refused::Other(why)) => log::warn!("texture: {why}"),
    }
    None
}

/// Lays the grain along the longest side of the picked body, which gets a copy of its own when others wear the
/// material too.
fn lay_longest(vp: &Entity<Viewport>, id: &str, cx: &mut App) {
    mat_state::hold_open(KEY, cx);
    let v = vp.read(cx);
    let target = super::targets(v, cx);
    let (Some(m), Some(body)) = (material::entry(v.doc(), id), wearer(v, &target, id)) else { return };
    let Some(frame) = long_side::frame(&body) else {
        return toast(cx, Toast::info(t_("render.texture.noLongest")));
    };
    let copy = mat_target::reach(v, &target, id).is_some().then(|| {
        let base = material::name_of(&m);
        let base = base.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
        let base = if base.is_empty() { material::name_of(&m) } else { base };
        material::new_entry(v.doc(), Some(&m), &material::fresh_name(&material::library(v.doc()), base))
    });
    let called = mat_target::body_words(v, &target.bodies);
    let Some(stored) = taken(placement::along(&Graph::of_material(&m), frame, sides(Some(&body))), cx) else { return };
    let (on, own) = (target.bodies, copy.clone());
    let wears = copy.as_ref().and_then(material::id_of).unwrap_or(id).to_string();
    let to = wears.clone();
    let edit = move |d: &mut material::Doc| {
        if let Some(entry) = &own {
            material::add(d, entry)?;
            material::assign(d, &on, Some(&to));
        }
        material::set_graph(d, &to, stored.clone())
    };
    if !mat_library::edit(vp, None, "render.tab.material", edit, cx) {
        return;
    }
    if let Some(entry) = copy {
        if !mat_library::picks(cx).keys.is_empty() {
            mat_library::set_picks(mat_library::only(&wears), cx);
        }
        let name = material::name_of(&entry).to_string();
        toast(cx, Toast::info(t_with("render.texture.ownCopy", &[("body", called.into()), ("name", name.into())])));
    }
}

fn grain_row(t: &Theme, vp: &Entity<Viewport>, id: &str, g: &Graph, cx: &App) -> Vec<AnyElement> {
    let v = vp.read(cx);
    let body = wearer(v, &super::targets(v, cx), id);
    let runs = placement::runs(g, sides(body.as_ref()));
    let axis = |(name, axis): (&'static str, Vec3)| {
        let on = runs.dot(axis).abs() > ON_AXIS;
        let (vp, id) = (vp.clone(), id.to_string());
        let key = ElementId::from(SharedString::from(format!("rd-tex-grain-{name}")));
        chip(t, key, name.into(), on, true).on_click(move |_, _, cx| lay_along(&vp, &id, axis, cx)).into_any_element()
    };
    let longest = chip(t, "rd-tex-grain-longest", t_("shader.op.longestSide"), false, body.is_some());
    let longest = match &body {
        Some(_) => {
            let (vp, id) = (vp.clone(), id.to_string());
            longest.on_click(move |_, _, cx| lay_longest(&vp, &id, cx))
        }
        None => longest,
    };
    let all = [("X", Vec3::X), ("Y", Vec3::Y), ("Z", Vec3::Z)].map(axis);
    let all = chips(all.into_iter().chain([longest.into_any_element()])).into_any_element();
    let row = grid(t, "tex-grain", t_("render.texture.grain"), 0., None, all, None).into_any_element();
    let why = body.is_none().then(|| hint(t, t_("render.texture.needsBody")).into_any_element());
    std::iter::once(row).chain(why).collect()
}

/// None for a material without a pattern.
pub(super) fn section(t: &Theme, vp: &Entity<Viewport>, m: &Value, g: &Graph, cx: &App) -> Option<AnyElement> {
    let id = material::id_of(m)?;
    let at = placement::of(g)?;
    let node = match &at {
        Placement::Node(id) => g.node(id),
        _ => None,
    };
    let moved = node.is_some_and(|n| Row::ALL.iter().any(|r| r.of(Some(n)) != r.of(None)));
    let summary = match at {
        Placement::Wired => t_("render.mat.nodes"),
        _ => shown(Row::Size, Row::Size.of(node)),
    };
    let fold = Fold { key: KEY, title: t_("render.graph.group.texture"), summary, live: moved };
    Some(fold.draw(t, cx, || {
        if at == Placement::Wired {
            return vec![hint(t, t_("render.texture.byNodes")).into_any_element()];
        }
        let mut rows: Vec<AnyElement> = Row::ALL.map(|row| draw_row(t, vp, id, row, node, cx)).into();
        rows.splice(4..4, grain_row(t, vp, id, g, cx));
        rows
    }))
}

fn draw_row(t: &Theme, vp: &Entity<Viewport>, id: &str, row: Row, node: Option<&Node>, cx: &App) -> AnyElement {
    let now = row.of(node);
    let set: Setter = Rc::new({
        let (vp, id) = (vp.clone(), id.to_string());
        move |frac, cx| {
            let v = value_at(row, frac);
            let near = if row == Row::Size { 5e-3 } else { 0.05 };
            if now.is_none_or(|now| (v - now).abs() > near) {
                write(&vp, &id, row, v, false, cx);
            }
        }
    });
    let track = slide(t, vp, static_id(format!("rd-tex-{}", row.key())), frac_of(row, now.unwrap_or(1.)), set);
    let commit = Rc::new({
        let (vp, id) = (vp.clone(), id.to_string());
        move |v, cx: &mut App| {
            vp.update(cx, |v, _| v.close_step());
            write(&vp, &id, row, v, true, cx);
        }
    });
    let field = format!("rd-val-tex-{}", row.key());
    let value = value_box(t, field.clone(), field, row.range(), now.unwrap_or(1.), shown(row, now), commit, cx);
    grid(t, &format!("tex-{}", row.key()), label(row), 0., None, track, Some(value)).into_any_element()
}
