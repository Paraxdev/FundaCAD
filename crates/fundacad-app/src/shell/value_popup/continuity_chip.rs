//! The fillet popup's continuity switch: the chip shows the level in force with its section glyph, a click opens the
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
use crate::theme::{ActiveTheme, Theme, R_SM, S_0, S_1, S_2, S_3};
use crate::ui::tokens::FS_10_5;

pub const LEVELS: [&str; 3] = ["G1", "G2", "G3"];
const CHIP_GLYPH_PX: f32 = 18.0;
const TILE_GLYPH_PX: f32 = 30.0;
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

/// The blend's section in a 24 unit box as the corner (20, 4) sees it: G1 a quarter circle, G2 and G3 Bezier curves
/// with three and four control points on each face, so their curvature and its rate fall to zero where they land.
pub fn section(level: &str) -> Vec<(f32, f32)> {
    let ctrl: Vec<(f64, f64)> = match level {
        "G2" => vec![(4.0, 4.0), (9.33, 4.0), (14.67, 4.0), (20.0, 9.33), (20.0, 14.67), (20.0, 20.0)],
        "G3" => vec![
            (4.0, 4.0),
            (8.0, 4.0),
            (12.0, 4.0),
            (16.0, 4.0),
            (20.0, 8.0),
            (20.0, 12.0),
            (20.0, 16.0),
            (20.0, 20.0),
        ],
        _ => {
            let mut out = vec![(1.0, 4.0), (8.0, 4.0)];
            for i in 1..=16 {
                let a = std::f32::consts::FRAC_PI_2 * i as f32 / 16.0;
                out.push((8.0 + 12.0 * a.sin(), 16.0 - 12.0 * a.cos()));
            }
            out.push((20.0, 23.0));
            return out;
        }
    };
    let n = ctrl.len() - 1;
    let mut out = vec![(1.0, 4.0)];
    for i in 0..=20 {
        let t = i as f64 / 20.0;
        let (mut x, mut y) = (0.0, 0.0);
        for (k, (cx, cy)) in ctrl.iter().enumerate() {
            let b = binomial(n, k) * t.powi(k as i32) * (1.0 - t).powi((n - k) as i32);
            x += b * cx;
            y += b * cy;
        }
        out.push((x as f32, y as f32));
    }
    out.push((20.0, 23.0));
    out
}

fn binomial(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |acc, i| acc * (n - i) as f64 / (i + 1) as f64)
}

fn glyph(level: &'static str, size: f32, color: Hsla, t: &Theme) -> impl IntoElement {
    let mute = Hsla::from(t.text_mute);
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let k = size / 24.0;
            let at = |(x, y): (f32, f32)| point(b.origin.x + px(x * k), b.origin.y + px(y * k));
            let pts = section(level);
            let mut corner = PathBuilder::stroke(px(k)).dash_array(&[px(k * 1.5), px(k * 1.5)]);
            corner.move_to(at((4.0, 4.0)));
            corner.line_to(at((20.0, 4.0)));
            corner.line_to(at((20.0, 20.0)));
            if let Ok(path) = corner.build() {
                window.paint_path(path, mute.opacity(0.7));
            }
            let mut edge = PathBuilder::stroke(px(k * 2.0));
            edge.move_to(at(pts[0]));
            for q in &pts[1..] {
                edge.line_to(at(*q));
            }
            if let Ok(path) = edge.build() {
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
) -> impl Fn(Stateful<Div>) -> AnyElement {
    move |d| Chip { d, id: id.clone(), level, flat, set: set.clone() }.into_any_element()
}

#[derive(IntoElement)]
struct Chip {
    d: Stateful<Div>,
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
            .child(glyph(level, CHIP_GLYPH_PX, Hsla::from(color), &t))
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
            div()
                .id(ElementId::Name(format!("continuity:{l}").into()))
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
                .map(|d| match on {
                    true => d.bg(t.accent.mix(0.24, t.panel)),
                    false => d.hover(|s| s.text_color(t.text).bg(t.hover_wash)),
                })
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .child(glyph(l, TILE_GLYPH_PX, Hsla::from(color), &t))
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
