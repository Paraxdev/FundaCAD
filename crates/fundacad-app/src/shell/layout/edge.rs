//! The edge of a panel that makes it wider or narrower, by a drag, by the arrow keys, and back by a double click.

use std::cell::Cell;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::{change, now, Part, LIVE};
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
}

impl Edge {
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
    x: Pixels,
    width: f32,
    most: f32,
}

thread_local! {
    static HELD: Cell<Option<Held>> = const { Cell::new(None) };
}

fn set(part: Part, width: f32, most: f32) {
    change(|l| l.set_width(part, width.min(most)));
}

/// Lays the grip on an edge of its parent, a card of `part` now `width` wide that may grow to `most`. The parent must
/// be `relative` and must not clip.
pub(crate) fn edge(part: Part, edge: Edge, width: f32, most: f32, cx: &App) -> AnyElement {
    let t = cx.theme();
    let held = HELD.get().is_some_and(|h| h.part == part && h.edge == edge);
    let fingers = crate::ui::for_fingers(cx);
    let group = SharedString::from(format!("edge-{}-{}", part.key(), if edge.at_left() { "left" } else { "right" }));
    let (id, selector) = (ElementId::Name(group.clone()), group.to_string());
    let ink = if held { t.accent_hot } else { t.accent };
    let line = div()
        .absolute()
        .top(px(FLOAT_RADIUS))
        .bottom(px(FLOAT_RADIUS))
        .left(px((FLOAT_GAP - LINE) / 2.))
        .w(px(LINE))
        .rounded(px(R_PILL))
        .bg(ink)
        .when(!held, |d| d.invisible().group_hover(group.clone(), |s| s.visible()));
    let grip = fingers.then(|| {
        div().absolute().inset_0().flex().items_center().justify_center().child(
            div().w(px(S_1)).h(px(GRIP_H)).rounded(px(R_PILL)).bg(if held { t.accent_hot } else { t.control_edge }),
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
        .top_0()
        .bottom_0()
        .w(px(FLOAT_GAP))
        .map(|d| if edge.at_left() { d.left(px(-FLOAT_GAP)) } else { d.right(px(-FLOAT_GAP)) })
        .rounded(px(R_PILL))
        .occlude()
        .cursor(CursorStyle::ResizeLeftRight)
        .role(Role::Splitter)
        .aria_label(tr!("layout.edge", name = part.name()))
        .aria_numeric_value(width.into())
        .tooltip(tooltip::text(tr!("layout.edge.tip", name = part.name())))
        .key_context(keys)
        .child(line)
        .children(grip)
        .child(super::super::tool_float::touch_drag())
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            if ev.click_count >= 2 {
                HELD.set(None);
                change(|l| l.spots[part as usize].width = None);
            } else {
                HELD.set(Some(Held { part, edge, x: ev.position.x, width, most }));
            }
            window.refresh();
        });
    let el = reach::reached(id, el).last().on_key_down(move |e, window, cx| {
        let m = e.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            return;
        }
        let by = if m.shift { FAR } else { STEP };
        // The keys move the edge itself, so a centered panel grows by both.
        match e.keystroke.key.as_str() {
            "left" => set(part, width - by * edge.sign(), most),
            "right" => set(part, width + by * edge.sign(), most),
            "home" => set(part, 0., most),
            "end" => set(part, most, most),
            "enter" => change(|l| l.spots[part as usize].width = None),
            "escape" if reach::leave(e, window, cx) => {}
            _ => return,
        }
        cx.stop_propagation();
        window.refresh();
    });
    reach::section(el).into_any_element()
}

/// Puts what is being dragged back, true when something was.
pub(in crate::shell) fn cancel() -> bool {
    HELD.take().is_some() | LIVE.take().is_some()
}

fn let_go() -> bool {
    let held = HELD.take().is_some();
    if let Some(l) = LIVE.take() {
        super::save(l);
    }
    held
}

/// Follows a drag of an edge anywhere in the window.
pub(in crate::shell) fn listen() -> impl IntoElement {
    let paint = |_, _, window: &mut Window, _: &mut App| {
        if HELD.get().is_some() {
            window.set_window_cursor_style(CursorStyle::ResizeLeftRight);
        }
        window.on_mouse_event(|e: &MouseMoveEvent, phase, window, cx| {
            let Some(h) = HELD.get().filter(|_| phase == DispatchPhase::Capture) else { return };
            if e.pressed_button == Some(MouseButton::Left) {
                let mut l = now();
                l.set_width(h.part, (h.width + (e.position.x - h.x).as_f32() * h.edge.sign()).min(h.most));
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
