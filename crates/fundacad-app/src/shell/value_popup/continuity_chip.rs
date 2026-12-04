//! The fillet popup's continuity switch: the chip shows the level in force with its curvature comb glyph, a click opens the
//! three levels as tiles under it, a press outside or Esc closes them.

#[cfg(test)]
#[path = "continuity_chip_tests.rs"]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::tooltip::Tooltip;
use serde_json::{json, Value};

use crate::i18n::{self, tr};
use crate::motion::{hover_wash, Transition, Wash};
use crate::theme::{ActiveTheme, R_SM, S_0, S_1, S_2, S_3};
use crate::ui::tokens::FS_10_5;

pub const LEVELS: [&str; 3] = ["G1", "G2", "G3"];
const CHIP_GLYPH_PX: f32 = 18.0;
const TILE_GLYPH_PX: f32 = 36.0;
const TILE_W: f32 = 64.0;
const PANEL_GAP_PX: f32 = 6.0;

pub type SetContinuity = Rc<dyn Fn(Value, &mut App)>;

#[derive(Default)]
struct State {
    open: Option<SharedString>,
    chip: Option<Bounds<Pixels>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub fn close() -> bool {
    STATE.with_borrow_mut(|s| s.open.take().is_some())
}

pub fn forget() {
    STATE.with_borrow_mut(|s| s.open = None);
}

/// The level as the document writes it, G1 as none.
pub fn level_value(level: &str) -> Value {
    match level {
        "G2" | "G3" => json!(level),
        _ => Value::Null,
    }
}

pub fn level_of(f: &Value) -> &'static str {
    match f.get("continuity").and_then(Value::as_str) {
        Some("G2") => "G2",
        Some("G3") => "G3",
        _ => "G1",
    }
}

fn level_tip(level: &str) -> String {
    i18n::t(match level {
        "G2" => "tool.fillet.continuity.g2",
        "G3" => "tool.fillet.continuity.g3",
        _ => "tool.fillet.continuity.g1",
    })
}

/// The curvature profile of the blend at `u` along it, 0 to 1, peaking at 1: G1 a step, G2 a tent, G3 a smoothstep
/// bell. Off the blend, on the straight legs, it is zero.
pub fn comb(level: &str, u: f32) -> f32 {
    if !(0.0..=1.0).contains(&u) {
        return 0.0;
    }
    let half = 1.0 - (2.0 * u - 1.0).abs();
    match level {
        "G2" => half,
        "G3" => half * half * (3.0 - 2.0 * half),
        _ => 1.0,
    }
}

pub struct Figure {
    pub curve: Vec<(f32, f32)>,
    pub envelope: Vec<(f32, f32)>,
    pub hairs: Vec<((f32, f32), (f32, f32))>,
}

const LEG: f32 = 0.3;
const COMB_H: f32 = 0.5;
const STEPS: usize = 96;

/// A leg, the blend and a leg, integrated from the level's curvature profile so the blend turns a quarter, with its
/// comb on the outer side, fitted into a 24 unit box. Every level peaks at the same curvature, so the smoother ones
/// run longer and one comb scale serves all three.
pub fn figure(level: &str, hairs: usize) -> Figure {
    let ds = 1.0 / STEPS as f32;
    let area: f32 = (0..STEPS).map(|i| comb(level, (i as f32 + 0.5) * ds) * ds).sum();
    let step = ds / area;
    let mut blend = vec![(LEG, 0.0, 0.0)];
    let (mut x, mut y, mut th) = (LEG, 0.0f32, 0.0f32);
    for i in 0..STEPS {
        let turn = std::f32::consts::FRAC_PI_2 * comb(level, (i as f32 + 0.5) * ds) * step;
        x += (th + turn / 2.0).cos() * step;
        y += (th + turn / 2.0).sin() * step;
        th += turn;
        blend.push((x, y, th));
    }
    let tip = |(x, y, th): (f32, f32, f32), f: f32| (x + th.sin() * COMB_H * f, y - th.cos() * COMB_H * f);
    let (ex, ey, _) = blend[STEPS];
    let mut curve = vec![(0.0, 0.0)];
    curve.extend(blend.iter().map(|&(x, y, _)| (x, y)));
    curve.push((ex, ey + LEG));
    let mut envelope = vec![(LEG, 0.0)];
    envelope.extend(blend.iter().enumerate().map(|(i, &p)| tip(p, comb(level, i as f32 * ds))));
    envelope.push((ex, ey));
    let hairs: Vec<_> = (0..=hairs)
        .map(|i| {
            let j = i * STEPS / hairs;
            let p = blend[j];
            ((p.0, p.1), tip(p, comb(level, j as f32 * ds)))
        })
        .filter(|(a, b)| a != b)
        .collect();
    let all = curve.iter().chain(&envelope);
    let (lo_x, lo_y, hi_x, hi_y) = all.fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |(a, b, c, d), &(x, y)| {
        (a.min(x), b.min(y), c.max(x), d.max(y))
    });
    let k = 20.0 / (hi_x - lo_x).max(hi_y - lo_y);
    let (ox, oy) = (12.0 - k * (lo_x + hi_x) / 2.0, 12.0 - k * (lo_y + hi_y) / 2.0);
    let fit = |(x, y): (f32, f32)| (ox + k * x, oy + k * y);
    Figure {
        curve: curve.into_iter().map(fit).collect(),
        envelope: envelope.into_iter().map(fit).collect(),
        hairs: hairs.into_iter().map(|(a, b)| (fit(a), fit(b))).collect(),
    }
}

fn polyline(pts: &[(f32, f32)], at: impl Fn((f32, f32)) -> Point<Pixels>, w: f32) -> Option<Path> {
    let mut p = PathBuilder::stroke(px(w));
    p.move_to(at(*pts.first()?));
    for q in &pts[1..] {
        p.line_to(at(*q));
    }
    p.build().ok()
}

fn glyph(level: &'static str, size: f32, color: Hsla) -> impl IntoElement {
    let fig = figure(level, if size < 24.0 { 6 } else { 10 });
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let k = size / 24.0;
            let at = |(x, y): (f32, f32)| point(b.origin.x + px(x * k), b.origin.y + px(y * k));
            let tint = color.opacity(0.55);
            let mut hairs = PathBuilder::stroke(px(1.0));
            for &(a, z) in &fig.hairs {
                hairs.move_to(at(a));
                hairs.line_to(at(z));
            }
            if let Ok(path) = hairs.build() {
                window.paint_path(path, tint);
            }
            if let Some(path) = polyline(&fig.envelope, at, 1.25) {
                window.paint_path(path, tint);
            }
            if let Some(path) = polyline(&fig.curve, at, 1.5) {
                window.paint_path(path, color);
            }
        },
    )
    .flex_none()
    .size(px(size))
}

/// The chip `d` for the popup `id` on a fillet at `level`. On a `flat` profile the build is a chamfer whatever the
/// level, so the chip is greyed and opens nothing.
pub fn wrap(
    id: SharedString,
    level: &'static str,
    flat: bool,
    set: SetContinuity,
) -> impl Fn(Transition<Stateful<Div>>) -> AnyElement {
    move |d| Chip { d, id: id.clone(), level, flat, set: set.clone() }.into_any_element()
}

#[derive(IntoElement)]
struct Chip {
    d: Transition<Stateful<Div>>,
    id: SharedString,
    level: &'static str,
    flat: bool,
    set: SetContinuity,
}

impl RenderOnce for Chip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Chip { d, id, level, flat, set } = self;
        let t = cx.theme().clone();
        let open = !flat && STATE.with_borrow(|s| s.open.as_ref() == Some(&id));
        let color = match (flat, level != "G1", open) {
            (true, _, _) => t.text_mute,
            (_, true, _) => t.accent_hot,
            (_, false, true) => t.text,
            (_, false, false) => t.text_dim,
        };
        let tip: SharedString = match flat {
            true => i18n::t("tool.fillet.continuity.flatTip"),
            false => tr!("tool.fillet.continuity.chipTip", level = level_tip(level)),
        }
        .into();
        let toggle_id = id.clone();
        let d = d
            .pl(px(S_1))
            .pr(px(S_2))
            .gap(px(S_1))
            .text_size(px(FS_10_5))
            .text_color(color)
            .when(open, |d| d.bg(t.accent.mix(0.24, t.panel)))
            .child(glyph(level, CHIP_GLYPH_PX, Hsla::from(color)))
            .child(level)
            .child(super::corner_caret(color))
            .when(flat, |d| d.opacity(0.5).cursor_default())
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                if flat {
                    return;
                }
                if !close() {
                    STATE.with_borrow_mut(|s| s.open = Some(toggle_id.clone()));
                }
                window.refresh();
            });
        let spot = canvas(|bounds, _, _| STATE.with_borrow_mut(|s| s.chip = Some(bounds)), |_, _, _, _| {})
            .absolute()
            .size_full();
        let at = STATE.with_borrow(|s| s.chip).map(|b| {
            let mid = b.left() + b.size.width / 2.0;
            point(mid - px(TILE_W * 1.5 + S_1 + S_3), b.bottom() + px(PANEL_GAP_PX))
        });
        div()
            .relative()
            .flex_none()
            .flex()
            .child(d.relative().child(spot))
            .when_some(at.filter(|_| open), |w, at| w.child(Panel { level, at, set }))
    }
}

#[derive(IntoElement)]
struct Panel {
    level: &'static str,
    at: Point<Pixels>,
    set: SetContinuity,
}

impl RenderOnce for Panel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Panel { level, at, set } = self;
        let t = cx.theme().clone();
        let tiles = LEVELS.iter().map(|&l| {
            let set = set.clone();
            let on = l == level;
            let color = if on { t.accent_hot } else { t.text_dim };
            let tip: SharedString = level_tip(l).into();
            let wash = if on { Wash::default() } else { Wash::bg(t.hover_wash).fg(t.text) };
            let tile = div().id(ElementId::Name(format!("continuity:{l}").into()));
            hover_wash(ElementId::Name(format!("continuity-wash:{l}").into()), tile, wash)
                .w(px(TILE_W))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(S_0))
                .pt(px(S_1))
                .pb(px(S_1))
                .rounded(px(R_SM))
                .cursor_pointer()
                .text_size(px(FS_10_5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .when(on, |d| d.bg(t.accent.mix(0.24, t.panel)))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .child(glyph(l, TILE_GLYPH_PX, Hsla::from(color)))
                .child(l)
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    close();
                    set(level_value(l), cx);
                    window.refresh();
                })
        });
        let title = i18n::t("field.continuity").to_uppercase();
        let body = div()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .on_mouse_down_out(|e, window, _| {
                let on_chip = STATE.with_borrow(|s| s.chip.is_some_and(|b| b.contains(&e.position)));
                if !on_chip && close() {
                    window.refresh();
                }
            })
            .child(div().text_size(px(FS_10_5)).font_weight(FontWeight::BOLD).text_color(t.text_mute).child(title))
            .child(div().flex().gap(px(S_1)).children(tiles));
        crate::ui::popover::Popover::new("continuity-panel").at(at).child(body)
    }
}
