//! A finger or a pen on the value box: a tap goes to what it lands on, a drag pulls the handle the box lies over or
//! else moves the box.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::*;

use super::grip::Placement;
use crate::viewport::Viewport;

/// A pen that goes this far is dragged, a finger is told apart before its press.
const PEN_SLOP: f32 = 6.;

#[derive(Clone, Copy, PartialEq)]
enum Pull {
    Unsure,
    Handle(Point<Pixels>),
    Box,
}

#[derive(Default)]
pub(super) struct Gesture {
    drag: Cell<Option<Point<Pixels>>>,
    held: Cell<Option<(Point<Pixels>, Pull)>>,
    replay: Cell<bool>,
}

/// Drawn over the box, to tell what lies over it.
#[derive(Default)]
pub(super) struct Top {
    pub hit: RefCell<Option<Hitbox>>,
    chips: RefCell<Vec<Bounds<Pixels>>>,
}

/// Keeps the drag of the chip it covers the chip's own unless a handle lies under it.
pub(super) fn own(top: Rc<Top>) -> impl IntoElement {
    canvas(move |b, window, _| top.chips.borrow_mut().push(window.from_area(b)), |_, _, _, _| {}).absolute().size_full()
}

/// Goes before the box, as its listeners have to hear a press before the fields do.
pub(super) fn guard(state: Entity<Placement>, view: WeakEntity<Viewport>, top: Rc<Top>) -> impl IntoElement {
    let handles = view.clone();
    let on_box = move |at: Point<Pixels>, window: &Window, cx: &mut App| {
        let at = window.press_lands(at);
        top.hit.borrow().as_ref().is_some_and(|h| h.is_hovered_at(at, window))
            && (!top.chips.borrow().iter().any(|b| b.contains(&at))
                || handles.update(cx, |v, _| v.handle_at(at).is_some()).unwrap_or(false))
    };
    canvas(
        |_, _, _| (),
        move |_, _, window, cx| {
            let events = state.read(cx).gesture.clone();
            let drag = events.clone();
            let started = on_box.clone();
            window.on_mouse_event(move |e: &TouchDragEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                match e.phase {
                    TouchPhase::Started if started(e.start_position, window, cx) => {
                        drag.drag.set(Some(e.start_position));
                        window.prevent_default();
                    }
                    TouchPhase::Moved => {}
                    _ => drag.drag.set(None),
                }
            });
            let down_events = events.clone();
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || down_events.replay.get() {
                    return;
                }
                let pen = last_pointer() == PointerKind::Pen && on_box(e.position, window, cx);
                let down = window.pressed_beside().unwrap_or(e.position);
                let from = down_events.drag.take().or(pen.then_some(down)).filter(|_| e.button == MouseButton::Left);
                down_events.held.set(from.map(|at| (at, Pull::Unsure)));
                if from.is_some() {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            });
            let moved = state.clone();
            let moving = events.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                let Some((from, mut pull)) = moving.held.get().filter(|_| phase == DispatchPhase::Capture) else {
                    return;
                };
                if e.pressed_button != Some(MouseButton::Left) {
                    moving.held.set(None);
                    return moved.update(cx, |p, _| p.let_go());
                }
                cx.stop_propagation();
                if pull == Pull::Unsure {
                    let by = e.position - from;
                    if last_pointer() == PointerKind::Pen && by.x.abs().max(by.y.abs()).as_f32() < PEN_SLOP {
                        return;
                    }
                    let offset = view.update(cx, |v, cx| v.take_handle(from, cx)).ok().flatten();
                    pull = offset.map_or(Pull::Box, Pull::Handle);
                    moving.held.set(Some((from, pull)));
                    if offset.is_none() {
                        moved.update(cx, |p, _| p.press(from, false));
                    }
                }
                if let Pull::Handle(offset) = pull {
                    let shifted = MouseMoveEvent { position: e.position + offset, ..e.clone() };
                    let _ = view.update(cx, |v, cx| v.pull_handle(&shifted, cx));
                } else {
                    moved.update(cx, |p, cx| {
                        p.moved(e.position);
                        cx.notify();
                    });
                }
            });
            window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                    return;
                }
                match events.held.take() {
                    Some((at, Pull::Unsure)) => {
                        cx.stop_propagation();
                        give_back(events.clone(), at, e.clone(), window, cx);
                    }
                    Some((_, Pull::Box)) => {
                        cx.stop_propagation();
                        state.update(cx, |p, cx| {
                            p.let_go();
                            cx.notify();
                        });
                    }
                    _ => {}
                }
            });
        },
    )
    .absolute()
    .size_full()
}

/// The press and the release of a tap, which the box was kept from until it was one.
fn give_back(events: Rc<Gesture>, at: Point<Pixels>, up: MouseUpEvent, window: &mut Window, cx: &mut App) {
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: up.modifiers,
        click_count: up.click_count,
        first_mouse: false,
    };
    window.defer(cx, move |window, cx| {
        events.replay.set(true);
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
        events.replay.set(false);
    });
}
