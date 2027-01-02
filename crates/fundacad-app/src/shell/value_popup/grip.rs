//! Keep a tool popup at its model point until the user drags its grip.
//! Placement belongs to the showing, so a new tool starts back at the model.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::aside::{self, Spot, Stage};
use super::{room, ValuePopup};
use crate::motion::{hover_wash, Wash};
use crate::theme::{Theme, S_3};
use crate::viewport::box_press::Handles;
use crate::viewport::Viewport;

#[cfg(test)]
#[path = "grip_tests.rs"]
mod tests;

#[derive(Clone, Copy)]
struct Drag {
    from: Point<Pixels>,
    origin: Point<Pixels>,
    moved: bool,
}

#[derive(Default)]
pub(super) struct Placement {
    pub(super) popup: Bounds<Pixels>,
    pub(super) gesture: std::rc::Rc<super::finger::Gesture>,
    stage: Bounds<Pixels>,
    manual: Option<Point<Pixels>>,
    drag: Option<Drag>,
    /// Beside the handles for a finger, until somebody moves the box, and the width it wraps at there.
    spot: Option<(Spot, Option<f32>)>,
}

impl Placement {
    pub(super) fn press(&mut self, at: Point<Pixels>, reset: bool) {
        if reset {
            self.drag = None;
            self.manual = None;
        } else {
            // The final origin includes wrapping and the window's edge snap.
            self.drag = Some(Drag { from: at, origin: self.popup.origin, moved: false });
        }
    }

    pub(super) fn let_go(&mut self) {
        self.drag = None;
    }

    pub(super) fn moved(&mut self, at: Point<Pixels>) {
        let Some(d) = self.drag.as_mut() else { return };
        let delta = at - d.from;
        if !d.moved && delta.x.abs() < px(3.) && delta.y.abs() < px(3.) {
            return;
        }
        d.moved = true;
        self.manual = Some(d.origin + delta);
    }

    fn stand_aside(&mut self, handles: Option<Handles>, stage: Stage) {
        let Some(handles) = handles else {
            self.spot = None;
            return;
        };
        let size = self.popup.size;
        let drawn = glam::Vec2::new(size.width.as_f32(), size.height.as_f32());
        if handles.held && self.manual.is_some() {
            let at = self.popup.origin;
            let at = glam::Vec2::new(at.x.as_f32(), at.y.as_f32());
            if aside::covers(at, drawn, &handles.lines, aside::KEEP) > 0. {
                self.manual = None;
                self.spot = None;
            }
        }
        let spot = aside::settle(self.spot.map(|s| s.0), (drawn.x > 0.).then_some(drawn), &handles, &stage);
        self.spot = spot.map(|s| (s, room::wrap_at(stage.hi.x - stage.lo.x)));
    }

    /// The stage excludes the toolbars and system insets. Keep the grip
    /// reachable even while a tall error message is wrapping.
    pub(super) fn placed(&self) -> Option<(Point<Pixels>, Option<f32>)> {
        let Some(at) = self.manual else {
            return self.spot.map(|(s, cap)| (aside::point_of(s.at), cap));
        };
        let gap = px(S_3);
        let left = self.stage.left() + gap;
        let top = self.stage.top() + gap;
        let right = (self.stage.right() - gap - self.popup.size.width).max(left);
        let bottom = (self.stage.bottom() - gap - self.popup.size.height).max(top);
        let pos = point(at.x.clamp(left, right), at.y.clamp(top, bottom));
        let width = (self.stage.size.width.as_f32() - 2. * S_3).max(1.);
        Some((pos, room::wrap_at(width)))
    }
}

/// As `attach`, for a box by the handles of `view`. Under a finger it stands aside of them, lets a held one through and
/// is moved by a drag on it.
pub(super) fn attach_by(
    popup: &mut ValuePopup,
    view: &Entity<Viewport>,
    grip: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let by_finger = crate::ui::for_fingers(cx) || crate::ui::touch_prompt();
    if by_finger {
        popup.following = false;
    }
    if grip {
        attach(popup, window, cx);
    }
    popup.grip = popup.placement.is_some();
    if !by_finger {
        if let Some(state) = &popup.placement {
            state.update(cx, |p, _| p.spot = None);
        }
        return;
    }
    let state = popup.placement.clone().unwrap_or_else(|| {
        let key = ElementId::Name(format!("popup-placement:{}", popup.id()).into());
        window.use_keyed_state(key, cx, |_, _| Placement::default())
    });
    let (handles, bounds) = view.update(cx, |v, _| (v.value_handles(), v.win.bounds));
    popup.following = handles.as_ref().is_some_and(|h| h.held);
    state.update(cx, |p, _| p.stand_aside(handles, Stage::of(bounds, S_3)));
    popup.placement = Some(state);
    popup.by_finger = Some(view.downgrade());
}

fn attach(popup: &mut ValuePopup, window: &mut Window, cx: &mut App) {
    let key = ElementId::Name(format!("popup-placement:{}", popup.id()).into());
    let state = window.use_keyed_state(key, cx, |_, _| Placement::default());
    let layout = crate::ui::compact::now();
    if !popup.following && (!layout.on || layout.w.min(layout.h) >= 480.) {
        popup.placement = Some(state);
    }
}

pub(super) fn in_stage(state: Entity<Placement>, popup: AnyElement) -> AnyElement {
    let stage = canvas(
        move |bounds, _, cx| {
            state.update(cx, |p, cx| {
                if p.stage != bounds {
                    p.stage = bounds;
                    if p.manual.is_some() {
                        cx.notify();
                    }
                }
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full();
    div().absolute().inset_0().child(stage).child(popup).into_any_element()
}

pub(super) fn handle(t: &Theme, state: &Entity<Placement>, size: f32, fingers: bool, cx: &App) -> impl IntoElement {
    let held = state.read(cx).drag.is_some();
    let press = state.clone();
    let watch = state.clone();
    let events = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            // Claim just the handle, leaving swipes over the viewport alone.
            window.on_mouse_event(move |ev: &TouchDragEvent, phase, window, _| {
                if phase == DispatchPhase::Bubble
                    && ev.phase == TouchPhase::Started
                    && hitbox.is_hovered_at(ev.start_position, window)
                {
                    window.prevent_default();
                }
            });
            let moving = watch.clone();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || moving.read(cx).drag.is_none() {
                    return;
                }
                moving.update(cx, |p, cx| {
                    if ev.pressed_button == Some(MouseButton::Left) {
                        p.moved(window.from_area_at(ev.position));
                    } else {
                        p.drag = None;
                    }
                    cx.notify();
                });
                cx.stop_propagation();
            });
            let release = watch.clone();
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || ev.button != MouseButton::Left || release.read(cx).drag.is_none()
                {
                    return;
                }
                release.update(cx, |p, cx| {
                    p.moved(window.from_area_at(ev.position));
                    p.drag = None;
                    cx.notify();
                });
                cx.stop_propagation();
            });
        },
    )
    .absolute()
    .size_full();
    let grip = div()
        .id("tool-popup-grip")
        .debug_selector(|| "tool-popup-grip".to_string())
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(super::CELL_R))
        .squircle()
        .cursor(if held { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
        .when(!fingers, |d| d.tooltip(crate::ui::tooltip::text(crate::i18n::t("tool.movePanel"))))
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            press.update(cx, |p, cx| {
                p.press(window.from_area_at(ev.position), ev.click_count == 2);
                cx.notify();
            });
        })
        .child(crate::ui::icon("move", if fingers { 20. } else { 14. }, t.text_mute))
        .child(events);
    hover_wash("tool-popup-grip-wash", grip, Wash::bg(t.hover_wash))
}
