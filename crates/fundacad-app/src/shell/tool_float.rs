//! Floating settings for the running tool. Positions are local to the model area, pointer events are in window space.

use std::{cell::Cell, rc::Rc};

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::value_popup::room::{self, Side};
use super::Shell;
use crate::theme::{Theme, FLOAT_GAP, R_XS, S_1, S_2};
use crate::ui::{compact, icon, tooltip};

#[derive(Default)]
pub(super) struct Float {
    // Keep the preferred position through a resize, or when a taller tool needs to move up.
    preferred: Cell<Option<Point<Pixels>>>,
    bounds: Cell<Bounds<Pixels>>,
    displayed: Cell<Point<Pixels>>,
    from: Cell<Option<Point<Pixels>>>,
}

fn place(view: Size<Pixels>, panel: Size<Pixels>, rail: Pixels, saved: Option<Point<Pixels>>) -> Point<Pixels> {
    let gap = px(FLOAT_GAP);
    // Leave room for the tool rail and the bottom readout. A narrow stage still keeps the grip reachable.
    let right = (view.width - panel.width - gap).max(gap);
    let left = (rail + gap).min(right).max(gap);
    let bottom = (view.height - panel.height - gap - px(24.)).max(gap);
    let start = saved.unwrap_or_else(|| {
        let x = ((view.width - panel.width) * 0.21).max(left + px(36.));
        point(x, view.height * 0.19)
    });
    point(start.x.clamp(left, right), start.y.clamp(gap, bottom))
}

impl Float {
    pub(super) fn hide(&self) {
        self.from.set(None);
        room::set_box("tool-float", Side::Left, None);
    }

    fn listen(&self, ev: &MouseMoveEvent, w: &mut Window) {
        let Some(grab) = self.from.get() else { return };
        if ev.pressed_button == Some(MouseButton::Left) {
            self.preferred.set(Some(ev.position - grab));
            w.refresh();
        } else {
            self.from.set(None);
        }
    }
}

impl Shell {
    pub(super) fn tool_header(&self, t: &Theme, title: Div) -> AnyElement {
        if compact::on() {
            return title.into_any_element();
        }
        let state = self.tool_float.clone();
        let dragging = state.from.get().is_some();
        let grip = div()
            .size(px(24.))
            .flex_none()
            .flex()
            .justify_center()
            .items_center()
            .rounded(px(R_XS))
            .squircle()
            .bg(t.accent_tint_2)
            .child(icon("move", 15., t.accent_hot));
        div()
            .id("tool-settings-handle")
            .debug_selector(|| "tool-settings-handle".into())
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(S_2))
            .min_h(px(32.))
            .pb(px(S_1))
            .border_b_1()
            .border_color(t.line)
            .cursor(if dragging { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
            .tooltip(tooltip::text(crate::i18n::t("tool.movePanel")))
            .child(grip)
            .child(title.flex_1().min_w_0())
            .child(
                canvas(
                    |b, w, _| w.insert_hitbox(b, HitboxBehavior::Normal),
                    |_, hit, w, _| {
                        w.on_mouse_event(move |e: &TouchDragEvent, phase, w, _| {
                            if phase == DispatchPhase::Bubble
                                && e.phase == TouchPhase::Started
                                && hit.is_hovered_at(e.start_position, w)
                            {
                                w.prevent_default();
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                if ev.click_count >= 2 {
                    state.preferred.set(None);
                    state.from.set(None);
                } else {
                    state.from.set(Some(ev.position - state.displayed.get()));
                }
                w.refresh();
            })
            .into_any_element()
    }

    pub(super) fn floating_tool(&self, card: Div, cx: &App) -> AnyElement {
        let view = self.viewport.read(cx).win.bounds;
        let rail = self.rail.right_edge().unwrap_or(view.left() + px(50.)) - view.left();
        let state = &self.tool_float;
        let mut size = state.bounds.get().size;
        size.width = px(super::items::WIDTH);
        let at = place(view.size, size, rail, state.preferred.get());
        // The drag offset is relative to the stage position we actually rendered.
        // Measuring a child after the rows would also count their height.
        state.displayed.set(at);
        let measure = Rc::clone(state);
        let events = Rc::clone(state);
        let footprint = canvas(
            move |b, w, _| {
                let side = if b.center().x < view.center().x { Side::Left } else { Side::Right };
                let changed = measure.bounds.replace(b) != b;
                if room::set_box("tool-float", side, Some(b)) || changed {
                    w.refresh();
                }
            },
            move |_, _, w, _| {
                let exited = events.clone();
                w.on_mouse_event(move |_: &MouseExitEvent, _, w, _| {
                    if exited.from.take().is_some() {
                        w.refresh();
                    }
                });
                let up = events.clone();
                w.on_mouse_event(move |e: &MouseUpEvent, phase, w, _| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left && up.from.take().is_some() {
                        w.refresh();
                    }
                });
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, _| {
                    if phase == DispatchPhase::Capture {
                        events.listen(e, w);
                    }
                });
            },
        );
        div()
            .id("tool-settings")
            .debug_selector(|| "tool-settings".into())
            .absolute()
            .left(at.x)
            .top(at.y)
            .w(size.width)
            .max_h((view.size.height - px(2. * FLOAT_GAP)).max(px(64.)))
            .when(size.height >= view.size.height - px(2. * FLOAT_GAP), |d| d.overflow_y_scroll())
            .child(card)
            .child(footprint.absolute().inset_0())
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "tool_float_tests.rs"]
mod tests;
