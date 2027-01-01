//! The Material tab's Texture section: how large the material's patterns are and how they lie on the part.

#[cfg(test)]
#[path = "mat_texture_tests.rs"]
mod tests;

use std::rc::Rc;

use gpui::*;
use serde_json::Value;

use super::mat_fields::{grid, slide, static_id, value_box, Fold, Setter};
use super::mat_state;
use crate::i18n::t as t_;
use crate::overlay::{toast, Toast};
use crate::shell::render_dock::{hint, shader_editor, slider_frac, slider_value};
use crate::theme::Theme;
use crate::viewport::placement::{self, Placement, Refused, Row};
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
    let stored = match placement::with(&g, row, v) {
        Ok(next) => next.stored(),
        Err(Refused::TooBig(inputs)) => return toast(cx, Toast::error(shader_editor::too_big(&inputs))),
        Err(Refused::Other(why)) => return log::warn!("texture: {why}"),
    };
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
        Row::ALL.map(|row| draw_row(t, vp, id, row, node, cx)).into()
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
