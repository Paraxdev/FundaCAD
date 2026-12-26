//! The plot of the Curve node, the same in the node editor and the Material tab, in the gradient control's look: a
//! press on the line adds a point, a handle drags it, and the picked point's numbers and removal sit under the plot.

#[cfg(test)]
#[path = "curve_editor_tests.rs"]
mod tests;

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::{ramp_editor, shader_editor, value_field};
use crate::i18n::t as t_;
use crate::motion::{hover_wash, Wash};
use crate::theme::{Rgb, Theme, R_SM, S_1};
use crate::ui::tokens::{Fc1Colors as _, BORDER, DISABLED, FIELD_RING, FS_11};
use crate::ui::{field, tooltip};
use crate::viewport::shader_curve::{self, Points};
use crate::viewport::shader_graph::{self, layout, Node};
use crate::viewport::Viewport;

const ROW: f32 = layout::ROW;
/// The plot's height at zoom 1, the rows the card holds for it.
pub const PLOT_H: f32 = ROW * layout::PLOT_ROWS as f32;
const DOT: f32 = 9.0;
/// How near a press takes a point rather than adding one.
const REACH: f32 = 8.0;
const LINE_W: f32 = 1.5;
const STEPS: usize = 64;
const KEY: &str = "points";

/// A curve of one material.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct At {
    pub material: String,
    pub node: String,
}

#[derive(Clone, Debug, Default)]
pub struct Pick {
    pub at: At,
    /// The id of the control that took the press, as the node and the Material tab may both show the curve.
    pub control: SharedString,
    pub point: usize,
    pub dragging: bool,
    /// The points as the drag last left them, so it ends when an undo or another edit changes them.
    seen: Points,
    /// Whether Delete goes to the picked point: from a press on the control until one anywhere else.
    pub keys: bool,
    /// Whether the control was drawn since the last [`sweep`], a closed panel's must not keep the keys.
    drawn: Rc<Cell<bool>>,
}

impl Global for Pick {}

impl Pick {
    fn is_on(&self, at: &At, control: &str) -> bool {
        self.at == *at && self.control == control
    }
}

pub fn picked(pick: Option<&Pick>, at: &At, count: usize) -> usize {
    pick.filter(|p| p.at == *at).map_or(0, |p| p.point).min(count.saturating_sub(1))
}

/// Gives Delete back to the nodes.
pub fn let_go(cx: &mut App) {
    if cx.try_global::<Pick>().is_some_and(|p| p.keys) {
        cx.global_mut::<Pick>().keys = false;
        cx.refresh_windows();
    }
}

fn points_of(vp: &Entity<Viewport>, at: &At, cx: &App) -> Option<Points> {
    let g = shader_graph::of_doc(vp.read(cx).doc(), &at.material)?;
    Some(shader_curve::points(g.node(&at.node)?.text(KEY)))
}

fn write(vp: &Entity<Viewport>, at: &At, points: &Points, cx: &mut App) {
    shader_editor::set_param(vp, &at.material, &at.node, KEY, shader_curve::text(points).into(), cx);
}

fn close_step(vp: &Entity<Viewport>, cx: &mut App) {
    vp.update(cx, |v, _| v.close_step());
}

/// Writes `edit` of the curve as one undo step.
fn step(vp: &Entity<Viewport>, at: &At, edit: impl FnOnce(&Points) -> Option<(Points, usize)>, cx: &mut App) {
    let Some((points, k)) = points_of(vp, at, cx).and_then(|p| edit(&p)) else { return };
    close_step(vp, cx);
    write(vp, at, &points, cx);
    close_step(vp, cx);
    let p = cx.default_global::<Pick>();
    (p.at, p.point) = (at.clone(), k);
    cx.refresh_windows();
}

fn remove_picked(vp: &Entity<Viewport>, at: &At, cx: &mut App) {
    let pick = cx.try_global::<Pick>().cloned();
    step(
        vp,
        at,
        |p| {
            let k = picked(pick.as_ref(), at, p.len());
            Some((shader_curve::remove(p, k)?, k.min(p.len() - 2)))
        },
        cx,
    );
}

/// Where a press at `p` lands on the plot `b`, x to the right and y up, and the reach of a point in the same units.
fn place(b: Bounds<Pixels>, p: Point<Pixels>, z: f32) -> Option<((f32, f32), f32)> {
    let (w, h) = (b.size.width.as_f32(), b.size.height.as_f32());
    (w > 0.0 && h > 0.0).then(|| {
        let x = ((p.x - b.origin.x).as_f32() / w).clamp(0.0, 1.0);
        let y = (1.0 - (p.y - b.origin.y).as_f32() / h).clamp(0.0, 1.0);
        ((x, y), REACH * z / w.min(h))
    })
}

fn press(vp: &Entity<Viewport>, at: &At, control: &str, (to, reach): ((f32, f32), f32), cx: &mut App) {
    shader_editor::press_in(&at.node, cx);
    ramp_editor::let_go(cx);
    let Some(points) = points_of(vp, at, cx) else { return };
    close_step(vp, cx);
    let point = match shader_curve::grab(&points, to, reach) {
        Some(k) => k,
        None => match shader_curve::add(&points, to.0).and_then(|(p, k)| shader_curve::shift(&p, k, to)) {
            Some((points, k)) => {
                write(vp, at, &points, cx);
                k
            }
            None => return,
        },
    };
    let seen = points_of(vp, at, cx).unwrap_or_default();
    let p = cx.default_global::<Pick>();
    p.seen = seen;
    (p.at, p.control, p.point, p.dragging, p.keys) = (at.clone(), control.to_string().into(), point, true, true);
    p.drawn.set(true);
    cx.refresh_windows();
}

/// A press in the row of point `point`, which keeps Delete on that point.
fn press_row(at: &At, control: &str, point: usize, cx: &mut App) {
    ramp_editor::let_go(cx);
    let p = cx.default_global::<Pick>();
    if p.at != *at {
        (p.at, p.point) = (at.clone(), point);
    }
    (p.control, p.keys) = (control.to_string().into(), true);
    p.drawn.set(true);
    cx.refresh_windows();
}

fn drag(vp: &Entity<Viewport>, at: &At, to: (f32, f32), cx: &mut App) {
    let Some(pick) = cx.try_global::<Pick>().filter(|p| p.dragging && p.at == *at).cloned() else { return };
    let Some(now) = points_of(vp, at, cx) else { return };
    if now != pick.seen {
        cx.global_mut::<Pick>().dragging = false;
        cx.refresh_windows();
        return;
    }
    let Some((points, k)) = shader_curve::shift(&now, pick.point, to) else { return };
    write(vp, at, &points, cx);
    let seen = points_of(vp, at, cx).unwrap_or_default();
    let p = cx.global_mut::<Pick>();
    (p.point, p.seen) = (k, seen);
}

fn release(vp: &Entity<Viewport>, cx: &mut App) {
    shader_editor::flush(cx);
    close_step(vp, cx);
    cx.default_global::<Pick>().dragging = false;
    cx.refresh_windows();
}

/// Whether Delete and Esc go to a curve, so the shortcut table lets them through.
pub fn wants_keys(cx: &App) -> bool {
    cx.try_global::<Pick>().is_some_and(|p| p.keys || p.dragging)
}

/// Lets go of the keys once the control is no longer drawn.
pub fn sweep(cx: &mut App) {
    if wants_keys(cx) && !cx.global::<Pick>().drawn.replace(false) {
        let p = cx.global_mut::<Pick>();
        (p.keys, p.dragging) = (false, false);
    }
}

pub fn key(ks: &Keystroke, stack: &[KeyContext], vp: &Entity<Viewport>, cx: &mut App) -> bool {
    let m = &ks.modifiers;
    if !wants_keys(cx) || shader_editor::typed_elsewhere(stack) || shader_editor::menu_open(cx) {
        return false;
    }
    let pick = cx.global::<Pick>().clone();
    match ks.key.as_str() {
        _ if m.control || m.alt || m.platform => return false,
        "escape" if pick.dragging => {
            shader_editor::drop_pending();
            vp.update(cx, |v, cx| v.revert_step("graph:", cx));
            release(vp, cx);
        }
        // Used up, or the node editor would act on the node under the drag.
        _ if pick.dragging => {}
        _ if m.modified() => return false,
        "escape" => let_go(cx),
        "delete" | "backspace" | "x" => remove_picked(vp, &pick.at, cx),
        _ => return false,
    }
    true
}

/// The grid and the line, drawn over the whole of `b`.
fn paint(b: Bounds<Pixels>, points: &[(f32, f32)], z: f32, (grid, line): (Rgb, Rgb), window: &mut Window) {
    let spot = |x: f32, y: f32| point(b.origin.x + b.size.width * x, b.origin.y + b.size.height * (1.0 - y));
    let mut stroke = |from: &[Point<Pixels>], width: f32, color: Rgb| {
        let mut path = PathBuilder::stroke(px(width));
        path.move_to(from[0]);
        from[1..].iter().for_each(|p| path.line_to(*p));
        if let Ok(path) = path.build() {
            window.paint_path(path, Hsla::from(color));
        }
    };
    for k in 1..4 {
        let at = k as f32 / 4.0;
        stroke(&[spot(at, 0.0), spot(at, 1.0)], BORDER, grid);
        stroke(&[spot(0.0, at), spot(1.0, at)], BORDER, grid);
    }
    let samples: Vec<_> = (0..=STEPS)
        .map(|k| k as f32 / STEPS as f32)
        .map(|x| spot(x, shader_curve::at(points, x).clamp(0.0, 1.0)))
        .collect();
    stroke(&samples, (LINE_W * z).max(BORDER), line);
}

/// The plot and its handles, as wide as its row.
pub fn plot(t: &Theme, z: f32, id: &str, vp: &Entity<Viewport>, material: &str, n: &Node, cx: &App) -> Stateful<Div> {
    let at = At { material: material.into(), node: n.id.clone() };
    let points = shader_curve::points(n.text(KEY));
    let pick = cx.try_global::<Pick>();
    if let Some(p) = pick.filter(|p| p.is_on(&at, id)) {
        p.drawn.set(true);
    }
    let on = picked(pick, &at, points.len());
    let keys = pick.is_some_and(|p| p.keys && p.at == at);
    let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let colors = (t.line, t.accent);
    let track = canvas(
        {
            let bounds = bounds.clone();
            move |b, _, _| bounds.set(b)
        },
        {
            let (vp, at, id, points) = (vp.clone(), at.clone(), id.to_string(), points.clone());
            move |b, _, window, cx| {
                paint(b, &points, z, colors, window);
                if !cx.try_global::<Pick>().is_some_and(|p| p.dragging && p.is_on(&at, &id)) {
                    return;
                }
                let (vm, am, vu) = (vp.clone(), at.clone(), vp.clone());
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    let live = cx.try_global::<Pick>().is_some_and(|p| p.dragging);
                    if phase != DispatchPhase::Bubble || !live {
                        return;
                    }
                    if e.pressed_button != Some(MouseButton::Left) {
                        return release(&vm, cx);
                    }
                    let Some((to, _)) = place(b, e.position, z) else { return };
                    let (vp, at) = (vm.clone(), am.clone());
                    shader_editor::coalesce(window, cx, move |cx| drag(&vp, &at, to, cx));
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && cx.try_global::<Pick>().is_some_and(|p| p.dragging) {
                        release(&vu, cx);
                    }
                });
            }
        },
    )
    .absolute()
    .size_full();
    let full = points.len() >= shader_curve::MAX_POINTS;
    let tip = t_(if full { "shader.curve.full" } else { "shader.curve.tip" });
    let handles = points.iter().enumerate().map(|(k, (x, y))| {
        let chosen = k == on;
        let el = div()
            .id(SharedString::from(format!("{id}-point-{k}")))
            .absolute()
            .left(relative(*x))
            .top(relative(1.0 - *y))
            .ml(px(DOT / -2.0 * z))
            .mt(px(DOT / -2.0 * z))
            .size(px(DOT * z))
            .rounded_full()
            .bg(if chosen { t.accent } else { t.text })
            .border(px(BORDER))
            .border_color(t.viewport_bg)
            .when(chosen && keys, |d| {
                d.shadow(vec![crate::ui::tokens::css_shadow(0., 0., 0., FIELD_RING, t.accent_mix(0.3))])
            })
            .cursor_pointer();
        let wash = Wash { edge: Some(t.accent_hot), ..Wash::default() };
        hover_wash(SharedString::from(format!("{id}-point-wash-{k}")), el, wash)
    });
    let vp = vp.clone();
    div()
        .id(SharedString::from(format!("{id}-plot")))
        .flex_1()
        .h(px(PLOT_H * z))
        .p(px(DOT / 2.0 * z))
        .rounded(px(R_SM * z))
        .squircle()
        .border(px(BORDER))
        .border_color(field::look(t, field::Kind::Param, field::Check::Fine, crate::ui::look::Status::REST).edge)
        .tooltip(tooltip::text(tip))
        .on_mouse_down_out({
            let (at, id) = (at.clone(), id.to_string());
            move |_, _, cx| {
                if cx.try_global::<Pick>().is_some_and(|p| p.keys && !p.dragging && p.is_on(&at, &id)) {
                    let_go(cx);
                }
            }
        })
        .on_mouse_down(MouseButton::Left, {
            let id = id.to_string();
            move |e, _, cx| {
                cx.stop_propagation();
                value_field::commit(cx);
                if let Some(to) = place(bounds.get(), e.position, z) {
                    press(&vp, &at, &id, to, cx);
                }
            }
        })
        .child(div().debug_selector(|| format!("{id}-plot")).relative().size_full().child(track).children(handles))
}

/// The picked point: its two numbers and the button that removes it.
pub fn point_row(t: &Theme, z: f32, id: &str, vp: &Entity<Viewport>, material: &str, n: &Node, cx: &App) -> Div {
    let at = At { material: material.into(), node: n.id.clone() };
    let points = shader_curve::points(n.text(KEY));
    let k = picked(cx.try_global::<Pick>(), &at, points.len());
    let (x, y) = points[k];
    let height = value_field::H - 2.0;
    let number = |axis: &'static str, shown: f32, x_axis: bool| {
        let fid = format!("{id}-{axis}");
        let (vp, at, field_id) = (vp.clone(), at.clone(), fid.clone());
        value_field::field(t, z, &fid, format!("{shown:.2}"), (value_field::W * 0.8, height), cx).on_click(
            move |_, _, cx| {
                if value_field::is_active(cx, &field_id) {
                    return;
                }
                let (vp, at) = (vp.clone(), at.clone());
                let commit = Rc::new(move |v, cx: &mut App| {
                    let to = if x_axis { (v, y) } else { (x, v) };
                    step(&vp, &at, |p| shader_curve::shift(p, k, to), cx)
                });
                let text = format!("{shown:.2}");
                value_field::begin(value_field::Entry::new(field_id.clone(), text, (0.0, 1.0), commit), cx);
            },
        )
    };
    let label = |key: &str| div().flex_1().min_w_0().truncate().text_color(t.text_dim).child(t_(key));
    let can = points.len() > shader_curve::MIN_POINTS;
    let (vr, ar, row_id) = (vp.clone(), at.clone(), id.to_string());
    let wash = if can { Wash::bg(t.float_line()) } else { Wash::default() };
    let el = div().id(SharedString::from(format!("{id}-remove")));
    let remove = hover_wash(SharedString::from(format!("{id}-remove-wash")), el, wash)
        .debug_selector(|| format!("{id}-remove"))
        .flex_none()
        .size(px(height * z))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(R_SM * z))
        .squircle()
        .tooltip(tooltip::text(t_(if can { "shader.curve.remove" } else { "shader.curve.least" })))
        .child(crate::ui::icon("close", (12.0 * z).max(4.0), t.text_dim))
        .map(|d| match can {
            true => d
                .cursor_pointer()
                .active(|d| d.bg(t.accent_mix(0.2)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| remove_picked(&vr, &ar, cx)),
            false => d.opacity(DISABLED),
        });
    let (xf, yf) = (number("x", x, true), number("y", y, false));
    div()
        .debug_selector(|| format!("{id}-row"))
        .capture_any_mouse_down(move |_, _, cx| press_row(&at, &row_id, k, cx))
        .flex_1()
        .h(px(ROW * z))
        .flex()
        .items_center()
        .gap(px(S_1 * z))
        .text_size(px((FS_11 * z).max(5.0)))
        .child(label("shader.curve.in"))
        .child(xf)
        .child(label("shader.curve.out"))
        .child(yf)
        .child(remove)
}
