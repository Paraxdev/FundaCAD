//! The edges of a panel that change its size, by a drag, by the arrow keys, and back by a double click.

use std::cell::Cell;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::{change, column_of, host, now, place, zoom, Area, Layout, Part, Place, LEAST_H, LIVE};
use crate::commands::TYPES_AHEAD;
use crate::i18n::tr;
use crate::theme::{ActiveTheme as _, FLOAT_GAP, FLOAT_RADIUS, R_PILL, S_1};
use crate::ui::reach::{self, OWNS_ESC};
use crate::ui::tooltip;

/// What one press of an arrow key moves an edge by, and with Shift.
const STEP: f32 = 8.;
const FAR: f32 = 40.;
const LINE: f32 = 3.;
const GRIP_H: f32 = 44.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Left,
    Right,
    /// Both edges of a centered panel, which grows to both sides.
    Centered(bool),
    /// The height of a floating panel.
    Bottom,
    /// Both sizes of a floating panel.
    Corner,
}

impl Edge {
    fn name(self) -> &'static str {
        match self {
            Edge::Left | Edge::Centered(true) => "left",
            Edge::Right | Edge::Centered(false) => "right",
            Edge::Bottom => "bottom",
            Edge::Corner => "corner",
        }
    }

    fn cursor(self) -> CursorStyle {
        match self {
            Edge::Bottom => CursorStyle::ResizeUpDown,
            Edge::Corner => CursorStyle::ResizeUpLeftDownRight,
            _ => CursorStyle::ResizeLeftRight,
        }
    }

    fn at_left(self) -> bool {
        matches!(self, Edge::Left | Edge::Centered(true))
    }

    /// What moving the pointer to the right adds to the width.
    fn sign(self) -> f32 {
        let sign = if self.at_left() { -1. } else { 1. };
        if matches!(self, Edge::Centered(_)) {
            2. * sign
        } else {
            sign
        }
    }
}

#[derive(Clone, Copy)]
struct Held {
    part: Part,
    edge: Edge,
    /// In the window's pixels, the sizes in those of the panels.
    from: Point<Pixels>,
    width: f32,
    most: f32,
    /// The corner of a floating panel and its height, as the drag started.
    corner: (f32, f32),
    height: f32,
}

impl Held {
    fn new(part: Part, edge: Edge, from: Point<Pixels>, width: f32, most: f32) -> Self {
        let (corner, height) = match place(part) {
            Some(Place::Float) => host::floating(part),
            _ => Default::default(),
        };
        Self { part, edge, from, width, most, corner, height }
    }

    /// The panel's sizes in `l` once the pointer went `by` in the pixels of the panels.
    fn size(&self, l: &mut Layout, by: Point<Pixels>) {
        let (x, y) = (by.x.as_f32(), by.y.as_f32());
        if matches!(self.edge, Edge::Bottom | Edge::Corner) {
            l.spots[self.part.seat() as usize].height = Some((self.height + y).round().max(LEAST_H));
            l.spots[self.part.seat() as usize].at = Some(self.corner);
        }
        if self.edge == Edge::Bottom {
            return;
        }
        let width = (self.width + x * self.edge.sign()).min(self.most);
        for p in column_of(self.part) {
            l.set_width(p, width);
        }
        if place(self.part) == Some(Place::Float) {
            let now = l.spots[self.part as usize].width.unwrap_or(self.part.default_width());
            let left = if self.edge == Edge::Left { self.width - now } else { 0. };
            l.spots[self.part.seat() as usize].at = Some((self.corner.0 + left * zoom(Area::Panels), self.corner.1));
        }
    }
}

thread_local! {
    static HELD: Cell<Option<Held>> = const { Cell::new(None) };
}

/// Puts the size `edge` changes back to its default.
fn reset(part: Part, edge: Edge) {
    let parts = column_of(part);
    change(|l| {
        if matches!(edge, Edge::Bottom | Edge::Corner) {
            l.spots[part.seat() as usize].height = None;
        }
        if edge != Edge::Bottom {
            parts.iter().for_each(|p| l.spots[*p as usize].width = None);
        }
    });
}

/// Lays the grip on an edge of its parent, a card of `part` now `width` wide that may grow to `most`. The parent must
/// be `relative` and must not clip.
pub(crate) fn edge(part: Part, edge: Edge, width: f32, most: f32, cx: &App) -> AnyElement {
    let t = cx.theme();
    let held = HELD.get().is_some_and(|h| h.part == part && h.edge == edge);
    let fingers = crate::ui::for_fingers(cx);
    let group = SharedString::from(format!("edge-{}-{}", part.key(), edge.name()));
    let (id, selector) = (ElementId::Name(group.clone()), group.to_string());
    let ink = if held { t.accent_hot } else { t.accent };
    let inset = px((FLOAT_GAP - LINE) / 2.);
    let line = div()
        .absolute()
        .map(|d| match edge {
            Edge::Bottom => d.left(px(FLOAT_RADIUS)).right(px(FLOAT_RADIUS)).top(inset).h(px(LINE)),
            Edge::Corner => d.left(inset).top(inset).size(px(2. * LINE)),
            _ => d.top(px(FLOAT_RADIUS)).bottom(px(FLOAT_RADIUS)).left(inset).w(px(LINE)),
        })
        .rounded(px(R_PILL))
        .bg(ink)
        .when(!held, |d| d.invisible().group_hover(group.clone(), |s| s.visible()));
    let grip = (fingers && edge != Edge::Corner).then(|| {
        div().absolute().inset_0().flex().items_center().justify_center().child(
            div()
                .map(|d| match edge {
                    Edge::Bottom => d.h(px(S_1)).w(px(GRIP_H)),
                    _ => d.w(px(S_1)).h(px(GRIP_H)),
                })
                .rounded(px(R_PILL))
                .bg(if held { t.accent_hot } else { t.control_edge }),
        )
    });
    let mut keys = KeyContext::default();
    keys.add(TYPES_AHEAD);
    keys.add(OWNS_ESC);
    let el = div()
        .id(id.clone())
        .group(group)
        .debug_selector(move || selector)
        .absolute()
        .map(|d| match edge {
            Edge::Bottom => d.left_0().right_0().bottom(px(-FLOAT_GAP)).h(px(FLOAT_GAP)),
            Edge::Corner => d.right(px(-FLOAT_GAP)).bottom(px(-FLOAT_GAP)).size(px(2. * FLOAT_GAP)),
            _ if edge.at_left() => d.top_0().bottom_0().w(px(FLOAT_GAP)).left(px(-FLOAT_GAP)),
            _ => d.top_0().bottom_0().w(px(FLOAT_GAP)).right(px(-FLOAT_GAP)),
        })
        .rounded(px(R_PILL))
        .occlude()
        .cursor(edge.cursor())
        .role(Role::Splitter)
        .aria_label(match edge {
            Edge::Bottom => tr!("layout.edge.height", name = part.name()),
            _ => tr!("layout.edge", name = part.name()),
        })
        .when(edge != Edge::Bottom, |d| d.aria_numeric_value(width.into()))
        .tooltip(tooltip::text(crate::i18n::t(match edge {
            Edge::Bottom | Edge::Corner => "layout.edge.sizeTip",
            _ => "layout.edge.tip",
        })))
        .key_context(keys)
        .child(line)
        .children(grip)
        .child(super::super::tool_float::touch_drag())
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            if ev.click_count >= 2 {
                HELD.set(None);
                reset(part, edge);
            } else {
                HELD.set(Some(Held::new(part, edge, window.from_area_at(ev.position), width, most)));
            }
            window.refresh();
        });
    if edge == Edge::Corner {
        // The edges beside it do the same from the keyboard.
        return el.into_any_element();
    }
    let el = reach::reached(id, el).last().on_key_down(move |e, window, cx| {
        let m = e.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            return;
        }
        let by = if m.shift { FAR } else { STEP };
        let held = Held::new(part, edge, Point::default(), width, most);
        let move_by = |x: f32, y: f32| change(|l| held.size(l, point(px(x), px(y))));
        // The keys move the edge itself, so a centered panel grows by both.
        match (e.keystroke.key.as_str(), edge) {
            ("up", Edge::Bottom) => move_by(0., -by),
            ("down", Edge::Bottom) => move_by(0., by),
            ("left" | "right" | "home" | "end", Edge::Bottom) => return,
            ("left", _) => move_by(-by, 0.),
            ("right", _) => move_by(by, 0.),
            ("home", _) => move_by(-width * edge.sign(), 0.),
            ("end", _) => move_by(most * edge.sign(), 0.),
            ("enter", _) => reset(part, edge),
            ("escape", _) if reach::leave(e, window, cx) => {}
            _ => return,
        }
        cx.stop_propagation();
        window.refresh();
    });
    reach::section(el).into_any_element()
}

/// Puts what is being dragged back, true when something was.
pub(in crate::shell) fn cancel() -> bool {
    HELD.take().is_some() | host::cancel() | LIVE.take().is_some()
}

fn let_go() -> bool {
    let held = HELD.take().is_some();
    if let Some(l) = held.then(|| LIVE.take()).flatten() {
        super::save(l);
    }
    held
}

/// Follows a drag of an edge or a panel anywhere in the window.
pub(in crate::shell) fn listen() -> impl IntoElement {
    let paint = |_, _, window: &mut Window, _: &mut App| {
        if let Some(h) = HELD.get() {
            window.set_window_cursor_style(h.edge.cursor());
        }
        host::follow(window);
        window.on_mouse_event(|e: &MouseMoveEvent, phase, window, cx| {
            let Some(h) = HELD.get().filter(|_| phase == DispatchPhase::Capture) else { return };
            if e.pressed_button == Some(MouseButton::Left) {
                let mut l = now();
                h.size(&mut l, (e.position - h.from).map(|v| v / zoom(Area::Panels)));
                LIVE.set(Some(l));
            } else {
                let_go();
            }
            cx.stop_propagation();
            window.refresh();
        });
        window.on_mouse_event(|e: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && e.button == MouseButton::Left && let_go() {
                cx.stop_propagation();
                window.refresh();
            }
        });
        window.on_mouse_event(|_: &MouseExitEvent, _, window, _| {
            if let_go() {
                window.refresh();
            }
        });
    };
    canvas(|_, _, _| (), paint).absolute().size_0()
}
