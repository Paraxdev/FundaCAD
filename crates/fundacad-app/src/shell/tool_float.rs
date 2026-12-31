//! Floating settings for the running tool. Positions are local to the model area, pointer events are in window space.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::layout::{self, Area, RailAt};
use super::tool_place::{choose, Ask, Steady, MODEL_COST};
use super::value_popup::room::{self, Side};
use super::Shell;
use crate::settings;
use crate::theme::{Theme, FLOAT_GAP, R_XS, S_1, S_2};
use crate::ui::{compact, icon, icon_button, tooltip};

const FOLDED: &str = "tool.cardFolded";
const SHOWN: &str = "tool.cardShown";
/// The readout line at the bottom of the view.
const READOUT: f32 = 24.;
/// Covering the value being typed or another card is worse than covering a part of a large face.
const CARD_COST: f32 = 20.;
/// Without room for all, the view cube goes under before the value box and the picked face do,
const CUBE_COST: f32 = 0.15;
/// and so does a line of help.
const HELP_COST: f32 = 0.25;

#[derive(Default)]
pub(super) struct Float {
    // Keep the preferred position through a resize, or when a taller tool needs to move up.
    preferred: Cell<Option<Point<Pixels>>>,
    /// The window width class `preferred` was read for.
    class: Cell<Option<&'static str>>,
    /// Where it stands without the user's say.
    auto: Cell<Option<Point<Pixels>>>,
    /// The running feature, and the height of the rail tile that started it.
    run: RefCell<Option<String>>,
    tile: Cell<Option<Pixels>>,
    /// The card on screen laid out, so `bounds` is its own and not the last tool's.
    measured: Cell<bool>,
    /// A button is down somewhere in the window, the card does not walk off under a drag.
    pressed: Cell<bool>,
    bounds: Cell<Bounds<Pixels>>,
    displayed: Cell<Point<Pixels>>,
    steady: Steady,
    from: Cell<Option<Point<Pixels>>>,
    /// The held title really moved, a plain click on it leaves the saved place alone.
    moved: Cell<bool>,
}

/// The place the user dragged it to, held in the view.
fn place(view: Size<Pixels>, panel: Size<Pixels>, rail: Pixels, saved: Point<Pixels>) -> Point<Pixels> {
    let (from, to) = stage(view, panel, rail, view.width);
    let (right, bottom) = ((to.x - panel.width).max(from.x), (to.y - panel.height).max(from.y));
    point(saved.x.clamp(from.x, right), saved.y.clamp(from.y, bottom))
}

/// The corners of the free part between the tool rail and `right`, over the bottom readout. A narrow stage still keeps
/// the grip reachable.
fn stage(view: Size<Pixels>, panel: Size<Pixels>, rail: Pixels, right: Pixels) -> (Point<Pixels>, Point<Pixels>) {
    let gap = px(FLOAT_GAP);
    let to = point(right - gap, view.height - gap - px(READOUT));
    (point((rail + gap).min(to.x - panel.width).max(gap), gap), to)
}

/// A place kept for a laptop's window is not where the card belongs on a wide screen.
fn class(width: Pixels) -> &'static str {
    match width.as_f32() {
        w if w < 1000. => "tool.cardPlace.small",
        w if w < 1600. => "tool.cardPlace.medium",
        _ => "tool.cardPlace.large",
    }
}

pub(super) fn saved_place(key: &str) -> Option<Point<Pixels>> {
    let [x, y] = settings::read::<[f32; 2]>(key)?;
    Some(point(px(x), px(y)))
}

pub(super) fn save_place(key: &str, at: Option<Point<Pixels>>) {
    settings::write(key, &at.map(|p| [p.x.as_f32(), p.y.as_f32()]));
}

/// Only the title of the card shows, and its buttons. The compact shell puts a whole sheet away instead.
pub(super) fn folded() -> bool {
    !compact::on() && settings::read(FOLDED).unwrap_or(false)
}

/// Whether a tool with a value popup has its card up too. In the compact shell the bar's switch decides.
pub(super) fn shown() -> bool {
    compact::on() || settings::read(SHOWN).unwrap_or(true)
}

pub(super) fn toggle_shown() {
    settings::write(SHOWN, &!shown());
}

impl Float {
    pub(super) fn hide(&self) {
        self.from.set(None);
        self.auto.set(None);
        self.measured.set(false);
        self.pressed.set(false);
        room::set_box("tool-float", Side::Left, None);
    }

    /// `tile` is asked for once per run, as the tool starts.
    pub(super) fn follow(&self, run: Option<&str>, tile: impl FnOnce() -> Option<Pixels>) {
        if self.run.borrow().as_deref() != run {
            self.run.replace(run.map(str::to_string));
            self.tile.set(tile());
            self.auto.set(None);
            self.measured.set(false);
            self.steady.reset();
        }
    }

    fn listen(&self, ev: &MouseMoveEvent, w: &mut Window) {
        if ev.pressed_button.is_none() && self.pressed.replace(false) {
            w.refresh();
        }
        let Some(grab) = self.from.get() else { return };
        if ev.pressed_button == Some(MouseButton::Left) {
            let at = ev.position - grab;
            if self.moved.get() || at != self.displayed.get() {
                self.moved.set(true);
                self.preferred.set(Some(at));
                w.refresh();
            }
        } else {
            self.drop_held();
        }
    }

    fn drop_held(&self) -> bool {
        let held = self.from.take().is_some();
        let moved = self.moved.take();
        if let Some(key) = self.class.get().filter(|_| held && moved) {
            // What it was held to, a drag past the edge does not come back from there.
            save_place(key, Some(self.displayed.get()));
        }
        held
    }

    fn reset(&self) {
        (self.from.set(None), self.auto.set(None), self.preferred.set(None));
        if let Some(key) = self.class.get() {
            save_place(key, None);
        }
    }
}

/// A cover over its parent that keeps a finger's drag on it a drag, which would scroll otherwise.
pub(super) fn touch_drag() -> impl IntoElement {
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
    .size_full()
}

impl Shell {
    pub(super) fn tool_header(&self, t: &Theme, title: Div) -> AnyElement {
        if compact::on() {
            return title.into_any_element();
        }
        let state = self.tool_float.clone();
        let dragging = state.from.get().is_some();
        let folded = folded();
        let (glyph, tip) = if folded { ("caretRight", "tool.unfoldPanel") } else { ("caretDown", "tool.foldPanel") };
        let fold = icon_button(t, "tool-settings-fold", glyph, 24., 12., t.text_dim)
            .debug_selector(|| "tool-settings-fold".into())
            .tooltip(tooltip::text(crate::i18n::t(tip)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, w, _| {
                settings::write(FOLDED, &!folded);
                w.refresh();
            });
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
            .when(!folded, |d| d.pb(px(S_1)).border_b_1().border_color(t.line))
            .cursor(if dragging { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
            .tooltip(tooltip::text(crate::i18n::t("tool.movePanel")))
            .child(grip)
            .child(title.flex_1().min_w_0())
            .child(fold)
            .child(touch_drag())
            .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                if ev.click_count >= 2 {
                    state.reset();
                } else {
                    state.from.set(Some(w.from_area_at(ev.position) - state.displayed.get()));
                    state.moved.set(false);
                }
                w.refresh();
            })
            .into_any_element()
    }

    pub(super) fn floating_tool(&self, card: Div, cx: &App) -> AnyElement {
        let v = self.viewport.read(cx);
        let view = v.win.bounds;
        let rail = match layout::rail() {
            RailAt::Left => self.rail.right_edge().unwrap_or(view.left() + px(50.)),
            _ => px(room::panel_right()),
        } - view.left();
        let state = &self.tool_float;
        let key = class(view.size.width);
        if state.from.get().is_none() && state.class.replace(Some(key)) != Some(key) {
            state.preferred.set(saved_place(key));
        }
        let mut size = state.bounds.get().size;
        size.width = px(super::items::WIDTH * layout::zoom(Area::Panels));
        let mut rest = true;
        let at = match (state.preferred.get(), state.auto.get()) {
            (Some(p), _) => place(view.size, size, rail, p),
            (None, Some(p)) if state.pressed.get() => p,
            (None, now) => {
                let right = room::rail_left().map_or(view.size.width, |x| px(x) - view.left());
                let (from, to) = stage(view.size, size, rail, right);
                let local = |b: Bounds<Pixels>| Bounds::new(b.origin - view.origin, b.size);
                let (focus, model) = (v.tool_focus(), v.tool_model());
                let mut avoid: Vec<_> = focus.iter().map(|b| (local(*b), 1.)).collect();
                avoid.extend(model.map(|b| (local(b), MODEL_COST)));
                avoid.extend(room::cards().into_iter().map(|b| (local(b), CARD_COST)));
                avoid.extend(room::cube().map(|b| (local(b), CUBE_COST)));
                avoid.extend(room::boxes(Side::Middle).into_iter().map(|b| (local(b), HELP_COST)));
                rest = state.steady.rest(focus.into_iter().chain(model).collect(), cx.background_executor().now());
                let y = state.tile.get().map_or(view.size.height * 0.19, |y| y - view.top());
                match now.filter(|_| !rest) {
                    Some(p) => place(view.size, size, rail, p),
                    None => {
                        let at = choose(&Ask { panel: size, from, to, home: point(from.x, y), avoid: &avoid, now });
                        if state.measured.get() {
                            state.auto.set(Some(at));
                        }
                        at
                    }
                }
            }
        };
        // The drag offset is relative to the stage position we actually rendered.
        // Measuring a child after the rows would also count their height.
        state.displayed.set(at);
        let measure = Rc::clone(state);
        let events = Rc::clone(state);
        let footprint = canvas(
            move |b, w, _| {
                let side = if b.center().x < view.center().x { Side::Left } else { Side::Right };
                let changed = !measure.measured.replace(true) | (measure.bounds.replace(b) != b);
                // A refresh asked for while drawing is dropped.
                if room::set_box("tool-float", side, Some(b)) || changed || !rest {
                    w.on_next_frame(|w, _| w.refresh());
                }
            },
            move |_, _, w, _| {
                let exited = events.clone();
                w.on_mouse_event(move |_: &MouseExitEvent, _, w, _| {
                    if exited.drop_held() | exited.pressed.replace(false) {
                        w.refresh();
                    }
                });
                let down = events.clone();
                w.on_mouse_event(move |_: &MouseDownEvent, phase, _, _| {
                    if phase == DispatchPhase::Capture {
                        down.pressed.set(true);
                    }
                });
                let up = events.clone();
                w.on_mouse_event(move |e: &MouseUpEvent, phase, w, _| {
                    if phase == DispatchPhase::Capture {
                        let dropped = e.button == MouseButton::Left && up.drop_held();
                        if dropped | up.pressed.replace(false) {
                            w.refresh();
                        }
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
            .child(layout::scaled(Area::Panels, card))
            .child(footprint.absolute().inset_0())
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "tool_float_tests.rs"]
mod tests;
