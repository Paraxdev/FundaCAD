//! The gradient control of the ramp node, the same in the node editor and the Material tab: the bar of its stops, a
//! press on it adds one, a handle drags its stop, and the picked stop's colour, position and removal under it.

#[cfg(test)]
#[path = "ramp_editor_tests.rs"]
mod tests;

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::{curve_editor, shader_editor, value_field};
use crate::i18n::t as t_;
use crate::motion::{hover_wash, Transition, Wash};
use crate::theme::{inner_radius, Rgb, Theme, R_SM, R_XS, S_0, S_1, S_2};
use crate::ui::colour_picker::{self, ColourPicker};
use crate::ui::look::Status;
use crate::ui::tokens::{Fc1Colors as _, BORDER, DISABLED, FIELD_RING, FS_11};
use crate::ui::{field, tooltip};
use crate::viewport::shader_graph::{self, Node};
use crate::viewport::shader_ramp::{self, Stops};
use crate::viewport::Viewport;

/// The rows' height at zoom 1, the node's own row height so both of its rows line up with its others.
pub const ROW: f32 = shader_graph::layout::ROW;
const BAR_H: f32 = 14.0;
const HANDLE: (f32, f32) = (8.0, 18.0);
const HANDLE_RING: f32 = 1.5;
/// How many flat to flat gradients draw the bar, as gpui mixes colours in sRGB and the renderers in linear light.
const STRIPS: usize = 24;
const KEY: &str = "stops";

/// A gradient of one material.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct At {
    pub material: String,
    pub node: String,
}

#[derive(Clone, Debug, Default)]
pub struct Pick {
    pub at: At,
    /// The id of the control that took the press, as the node and the Material tab may both show the gradient.
    pub control: SharedString,
    pub stop: usize,
    pub dragging: bool,
    /// The stops as the drag last left them, so it ends when an undo or another edit changes them.
    seen: Stops,
    /// Whether Delete goes to the picked stop: from a press on the control until one anywhere else.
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

/// The stop shown as picked, the first one until a press picks another.
pub fn picked(pick: Option<&Pick>, at: &At, count: usize) -> usize {
    pick.filter(|p| p.at == *at).map_or(0, |p| p.stop).min(count.saturating_sub(1))
}

/// Whether Delete goes to a stop of `at`, which its handle then shows.
fn holds_keys(pick: Option<&Pick>, at: &At) -> bool {
    pick.is_some_and(|p| p.keys && p.at == *at)
}

/// Gives Delete back to the nodes.
pub fn let_go(cx: &mut App) {
    if cx.try_global::<Pick>().is_some_and(|p| p.keys) {
        cx.global_mut::<Pick>().keys = false;
        cx.refresh_windows();
    }
}

fn stops_of(vp: &Entity<Viewport>, at: &At, cx: &App) -> Option<Stops> {
    let g = shader_graph::of_doc(vp.read(cx).doc(), &at.material)?;
    Some(shader_graph::stops(g.node(&at.node)?.text(KEY)))
}

fn write(vp: &Entity<Viewport>, at: &At, stops: &Stops, cx: &mut App) {
    shader_editor::set_param(vp, &at.material, &at.node, KEY, shader_ramp::text(stops).into(), cx);
}

fn close_step(vp: &Entity<Viewport>, cx: &mut App) {
    vp.update(cx, |v, _| v.close_step());
}

/// Writes `edit` of the gradient as one undo step.
fn step(vp: &Entity<Viewport>, at: &At, edit: impl FnOnce(&Stops) -> Option<(Stops, usize)>, cx: &mut App) {
    let Some((stops, k)) = stops_of(vp, at, cx).and_then(|s| edit(&s)) else { return };
    close_step(vp, cx);
    write(vp, at, &stops, cx);
    close_step(vp, cx);
    let p = cx.default_global::<Pick>();
    (p.at, p.stop) = (at.clone(), k);
    cx.refresh_windows();
}

fn remove_picked(vp: &Entity<Viewport>, at: &At, cx: &mut App) {
    let pick = cx.try_global::<Pick>().cloned();
    step(
        vp,
        at,
        |s| {
            let k = picked(pick.as_ref(), at, s.len());
            Some((shader_ramp::remove(s, k)?, k.min(s.len() - 2)))
        },
        cx,
    );
}

/// The place on the bar `b` a press at `x` lands on, and how much of it half a handle covers.
fn place(b: Bounds<Pixels>, x: Pixels, z: f32) -> Option<(f32, f32)> {
    let w = b.size.width.as_f32();
    (w > 0.0).then(|| (((x - b.origin.x).as_f32() / w).clamp(0.0, 1.0), HANDLE.0 * z * 0.75 / w))
}

fn press(vp: &Entity<Viewport>, at: &At, control: &str, (x, reach): (f32, f32), cx: &mut App) {
    shader_editor::press_in(&at.node, cx);
    curve_editor::let_go(cx);
    let Some(stops) = stops_of(vp, at, cx) else { return };
    close_step(vp, cx);
    let stop = match shader_ramp::grab(&stops, x, reach) {
        Some(k) => k,
        None => match shader_ramp::add(&stops, x) {
            Some((stops, k)) => {
                write(vp, at, &stops, cx);
                k
            }
            None => return,
        },
    };
    let seen = stops_of(vp, at, cx).unwrap_or_default();
    let p = cx.default_global::<Pick>();
    p.seen = seen;
    (p.at, p.control, p.stop, p.dragging, p.keys) = (at.clone(), control.to_string().into(), stop, true, true);
    p.drawn.set(true);
    cx.refresh_windows();
}

/// A press in the row of stop `stop`, which keeps Delete on that stop.
fn press_row(at: &At, control: &str, stop: usize, cx: &mut App) {
    if colour_picker::any_open(cx) {
        return;
    }
    curve_editor::let_go(cx);
    let p = cx.default_global::<Pick>();
    if p.at != *at {
        (p.at, p.stop) = (at.clone(), stop);
    }
    (p.control, p.keys) = (control.to_string().into(), true);
    p.drawn.set(true);
    cx.refresh_windows();
}

fn drag(vp: &Entity<Viewport>, at: &At, x: f32, cx: &mut App) {
    let Some(pick) = cx.try_global::<Pick>().filter(|p| p.dragging && p.at == *at).cloned() else { return };
    let Some(now) = stops_of(vp, at, cx) else { return };
    if now != pick.seen {
        cx.global_mut::<Pick>().dragging = false;
        cx.refresh_windows();
        return;
    }
    let Some((stops, k)) = shader_ramp::shift(&now, pick.stop, x) else { return };
    write(vp, at, &stops, cx);
    let seen = stops_of(vp, at, cx).unwrap_or_default();
    let p = cx.global_mut::<Pick>();
    (p.stop, p.seen) = (k, seen);
}

fn release(vp: &Entity<Viewport>, cx: &mut App) {
    shader_editor::flush(cx);
    close_step(vp, cx);
    cx.default_global::<Pick>().dragging = false;
    cx.refresh_windows();
}

/// Whether Delete and Esc go to a gradient, so the shortcut table lets them through.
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
        "delete" | "backspace" | "x" if colour_picker::any_open(cx) => {}
        "escape" if !colour_picker::any_open(cx) => let_go(cx),
        "delete" | "backspace" | "x" => remove_picked(vp, &pick.at, cx),
        _ => return false,
    }
    true
}

fn strips(stops: &[(f32, u32)], z: f32) -> impl Iterator<Item = Div> + '_ {
    let at = |k: usize| Rgb::hex(shader_ramp::colour_at(stops, k as f32 / STRIPS as f32));
    (0..STRIPS).map(move |k| {
        let (a, b) = (linear_color_stop(at(k), 0.), linear_color_stop(at(k + 1), 1.));
        let radius = inner_radius(R_SM * z, BORDER);
        crate::ui::band_end(div().h_full().flex_1().bg(linear_gradient(90., a, b)), k, STRIPS, radius)
    })
}

fn handle(
    t: &Theme,
    z: f32,
    id: &str,
    k: usize,
    (at, rgb): (f32, u32),
    on: bool,
    keys: bool,
) -> Transition<Stateful<Div>> {
    let ring = if on { t.accent } else { t.text };
    let el = div()
        .id(SharedString::from(format!("{id}-handle-{k}")))
        .absolute()
        .top(px((ROW - HANDLE.1) / 2.0 * z))
        .left(relative(at.clamp(0.0, 1.0)))
        .ml(px(HANDLE.0 / -2.0 * z))
        .w(px(HANDLE.0 * z))
        .h(px(HANDLE.1 * z))
        .rounded(px(R_XS * z))
        .squircle()
        .bg(Rgb::hex(rgb))
        .border(px((HANDLE_RING * z).max(BORDER)))
        .border_color(ring)
        .shadow(vec![crate::ui::tokens::css_shadow(0., 0., 0., BORDER, t.viewport_bg)])
        .when(on && keys, |d| d.shadow(vec![crate::ui::tokens::css_shadow(0., 0., 0., FIELD_RING, t.accent_mix(0.3))]))
        .cursor_ew_resize();
    let wash = Wash { edge: Some(t.accent_hot), ..Wash::default() };
    hover_wash(SharedString::from(format!("{id}-handle-wash-{k}")), el, wash)
}

/// The bar and its handles, as wide as its row but for half a handle at each end.
pub fn bar(t: &Theme, z: f32, id: &str, vp: &Entity<Viewport>, material: &str, n: &Node, cx: &App) -> Stateful<Div> {
    let at = At { material: material.into(), node: n.id.clone() };
    let stops = shader_graph::stops(n.text(KEY));
    let pick = cx.try_global::<Pick>();
    if let Some(p) = pick.filter(|p| p.is_on(&at, id)) {
        p.drawn.set(true);
    }
    let on = picked(pick, &at, stops.len());
    let keys = holds_keys(pick, &at);
    let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let track = canvas(
        {
            let bounds = bounds.clone();
            move |b, _, _| bounds.set(b)
        },
        {
            let (vp, at, id) = (vp.clone(), at.clone(), id.to_string());
            move |b, _, window, cx| {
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
                    let Some((x, _)) = place(b, e.position.x, z) else { return };
                    let (vp, at) = (vm.clone(), am.clone());
                    shader_editor::coalesce(window, cx, move |cx| drag(&vp, &at, x, cx));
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
    let full = stops.len() >= shader_ramp::MAX_STOPS;
    let tip = t_(if full { "shader.ramp.full" } else { "shader.ramp.tip" });
    let vp = vp.clone();
    let handles = stops.iter().enumerate().filter(|(k, _)| *k != on).chain(stops.iter().enumerate().skip(on).take(1));
    div()
        .id(SharedString::from(format!("{id}-bar")))
        .flex_1()
        .h(px(ROW * z))
        .px(px(HANDLE.0 / 2.0 * z))
        .tooltip(tooltip::text(tip))
        .on_mouse_down_out({
            let (at, id) = (at.clone(), id.to_string());
            // Note: while a colour picker is open a press goes to it or only closes it.
            move |_, _, cx| {
                let mine = cx.try_global::<Pick>().is_some_and(|p| p.keys && !p.dragging && p.is_on(&at, &id));
                if mine && !colour_picker::any_open(cx) {
                    let_go(cx);
                }
            }
        })
        .on_mouse_down(MouseButton::Left, {
            let id = id.to_string();
            move |e, _, cx| {
                if colour_picker::any_open(cx) {
                    return;
                }
                cx.stop_propagation();
                value_field::commit(cx);
                if let Some(p) = place(bounds.get(), e.position.x, z) {
                    press(&vp, &at, &id, p, cx);
                }
            }
        })
        .child(
            div()
                .debug_selector(|| format!("{id}-bar"))
                .relative()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px((ROW - BAR_H) / 2.0 * z))
                        .h(px(BAR_H * z))
                        .flex()
                        .rounded(px(R_SM * z))
                        .squircle()
                        .border(px(BORDER))
                        .border_color(field::look(t, field::Kind::Param, field::Check::Fine, Status::REST).edge)
                        .overflow_hidden()
                        .children(strips(&stops, z)),
                )
                .child(track)
                .children(handles.map(|(k, s)| handle(t, z, id, k, *s, k == on, keys))),
        )
}

/// The picked stop: its colour, its position and the button that removes it.
pub fn stop_row(t: &Theme, z: f32, id: &str, vp: &Entity<Viewport>, material: &str, n: &Node, cx: &App) -> Div {
    let at = At { material: material.into(), node: n.id.clone() };
    let stops = shader_graph::stops(n.text(KEY));
    let k = picked(cx.try_global::<Pick>(), &at, stops.len());
    let (pos, rgb) = stops[k];
    let height = value_field::H - 2.0;
    let (vc, ac) = (vp.clone(), at.clone());
    // Note: the index is in the id, so an open picker never carries over to another stop.
    let picker = ColourPicker::new(SharedString::from(format!("{id}-colour-{k}")), rgb)
        .swatch(height * 1.6 * z, height * z, R_SM * z)
        .on_change(move |rgb, done, cx| {
            if let Some(s) = stops_of(&vc, &ac, cx).and_then(|s| shader_ramp::recolour(&s, k, rgb)) {
                write(&vc, &ac, &s, cx);
            }
            if done {
                close_step(&vc, cx);
            }
        });
    let fid = format!("{id}-at");
    let (vf, af, field_id) = (vp.clone(), at.clone(), fid.clone());
    let field =
        value_field::field(t, z, &fid, format!("{pos:.2}"), (value_field::W, height), cx).on_click(move |_, _, cx| {
            if value_field::is_active(cx, &field_id) {
                return;
            }
            let (vp, at) = (vf.clone(), af.clone());
            let commit = Rc::new(move |v, cx: &mut App| step(&vp, &at, |s| shader_ramp::shift(s, k, v), cx));
            value_field::begin(value_field::Entry::new(field_id.clone(), format!("{pos:.2}"), (0.0, 1.0), commit), cx);
        });
    let can = stops.len() > shader_ramp::MIN_STOPS;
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
        .tooltip(tooltip::text(t_(if can { "shader.ramp.remove" } else { "shader.ramp.least" })))
        .child(crate::ui::icon("close", (12.0 * z).max(4.0), t.text_dim))
        .map(|d| match can {
            true => d
                .cursor_pointer()
                .active(|d| d.bg(t.accent_mix(0.2)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| remove_picked(&vr, &ar, cx)),
            false => d.opacity(DISABLED),
        });
    div()
        .debug_selector(|| format!("{id}-row"))
        .capture_any_mouse_down(move |_, _, cx| press_row(&at, &row_id, k, cx))
        .flex_1()
        .h(px(ROW * z))
        .flex()
        .items_center()
        .gap(px(S_1 * z))
        .text_size(px((FS_11 * z).max(5.0)))
        .child(picker)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .pl(px(S_0 * z))
                .pr(px(S_2 * z))
                .text_color(t.text_dim)
                .child(t_("shader.ramp.position")),
        )
        .child(field)
        .child(remove)
}
