//! FC1's `<input type="color">`: a swatch that opens a saturation and value square, a hue strip and a hex field.

#[cfg(test)]
#[path = "colour_picker_tests.rs"]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};

use super::colour::{hsv_to_rgb, parse_hex, rehue, rgb_to_hsv, to_hex, Hsv};
use super::field::Field;
use super::look::child_id;
use super::popover::Popover;
use super::tokens::*;
use crate::theme::{ActiveTheme, Theme};

const SWATCH: f32 = 22.;
const SQUARE_H: f32 = 132.;
const HUE_H: f32 = 12.;
const KNOB: f32 = 12.;

/// Called with the colour and whether the pick is finished: false while a drag goes on, true when it lets go or a
/// typed hex is committed.
pub type Change = Rc<dyn Fn(u32, bool, &mut App)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Square,
    Hue,
}

thread_local! {
    /// The part a press started on, which keeps following the pointer past its edges until the button is let go.
    static DRAG: Cell<Option<Part>> = const { Cell::new(None) };
    static OPEN: RefCell<Option<WeakEntity<Pick>>> = const { RefCell::new(None) };
}

struct Pick {
    open: bool,
    /// Held while open, as a grey or black colour has no hue of its own to read back.
    hsv: Hsv,
    shown: u32,
    hex: Entity<InputState>,
    change: Option<Change>,
    _events: Subscription,
}

impl Pick {
    fn set(&mut self, hsv: Hsv, done: bool, cx: &mut App) {
        self.hsv = hsv;
        let rgb = hsv_to_rgb(hsv);
        let moved = rgb != self.shown;
        self.shown = rgb;
        if let Some(change) = self.change.clone().filter(|_| moved || done) {
            change(rgb, done, cx);
        }
    }
}

pub fn any_open(cx: &App) -> bool {
    OPEN.with(|o| o.borrow().as_ref().and_then(|w| w.upgrade())).is_some_and(|p| p.read(cx).open)
}

/// Closes the open picker, if any, for a window's Esc, as [`super::select::close_open`].
pub fn close_open(cx: &mut App) -> bool {
    let Some(open) = OPEN.with(|o| o.borrow_mut().take()).and_then(|w| w.upgrade()) else { return false };
    open.update(cx, |p, cx| {
        let was = p.open;
        p.open = false;
        cx.notify();
        was
    })
}

#[derive(IntoElement)]
pub struct ColourPicker {
    id: ElementId,
    value: u32,
    change: Option<Change>,
    /// The swatch's width, height and corner radius.
    swatch: (f32, f32, f32),
}

impl ColourPicker {
    pub fn new(id: impl Into<ElementId>, value: u32) -> Self {
        ColourPicker { id: id.into(), value, change: None, swatch: (SWATCH, SWATCH, R_SM) }
    }
    /// A swatch of another size, for a field that scales with its canvas.
    pub fn swatch(mut self, w: f32, h: f32, radius: f32) -> Self {
        self.swatch = (w, h, radius);
        self
    }
    pub fn on_change(mut self, f: impl Fn(u32, bool, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(f));
        self
    }
}

fn frac(b: Bounds<Pixels>, p: Point<Pixels>) -> Option<(f32, f32)> {
    (b.size.width > px(0.) && b.size.height > px(0.)).then(|| {
        (((p.x - b.origin.x) / b.size.width).clamp(0., 1.), ((p.y - b.origin.y) / b.size.height).clamp(0., 1.))
    })
}

fn at(part: Part, held: Hsv, (x, y): (f32, f32)) -> Hsv {
    match part {
        Part::Square => [held[0], x, 1. - y],
        Part::Hue => [x * 360., held[1], held[2]],
    }
}

/// The square or the strip: a press sets the colour under it, a drag from there follows the pointer.
fn area(part: Part, state: &Entity<Pick>, look: Div) -> Div {
    let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let follow = state.clone();
    let track = canvas(
        {
            let bounds = bounds.clone();
            move |b, _, _| bounds.set(b)
        },
        move |b, _, window, _| {
            let moved = follow.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble || DRAG.get() != Some(part) {
                    return;
                }
                let done = e.pressed_button != Some(MouseButton::Left);
                if done {
                    DRAG.set(None);
                }
                let Some(f) = frac(b, e.position) else { return };
                moved.update(cx, |p, cx| {
                    let hsv = if done { p.hsv } else { at(part, p.hsv, f) };
                    p.set(hsv, done, cx);
                });
            });
            let up = follow.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                if DRAG.get() == Some(part) {
                    DRAG.set(None);
                    up.update(cx, |p, cx| p.set(p.hsv, true, cx));
                }
            });
        },
    )
    .absolute()
    .size_full();
    let press = state.clone();
    look.relative().cursor_pointer().child(track).on_mouse_down(MouseButton::Left, move |e, _, cx| {
        if let Some(f) = frac(bounds.get(), e.position) {
            DRAG.set(Some(part));
            press.update(cx, |p, cx| p.set(at(part, p.hsv, f), false, cx));
        }
    })
}

fn knob(fill: u32) -> Div {
    div()
        .absolute()
        .size(px(KNOB))
        .ml(px(-KNOB / 2.))
        .mt(px(-KNOB / 2.))
        .rounded(px(R_PILL))
        .border_2()
        .border_color(white())
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., 0.45),
            offset: point(px(0.), px(0.)),
            blur_radius: px(1.),
            spread_radius: px(0.5),
            inset: false,
        }])
        .bg(rgb(fill))
}

fn panel(t: &Theme, id: &ElementId, state: &Entity<Pick>, cx: &App) -> Popover {
    let p = state.read(cx);
    let [h, s, v] = p.hsv;
    let pure = hsv_to_rgb([h, 1., 1.]);
    let square = div()
        .w_full()
        .h(px(SQUARE_H))
        .rounded(px(R_SM))
        .squircle()
        .bg(linear_gradient(90., linear_color_stop(white(), 0.), linear_color_stop(rgb(pure), 1.)))
        .child(div().absolute().inset_0().rounded(px(R_SM)).squircle().bg(linear_gradient(
            180.,
            linear_color_stop(black().opacity(0.), 0.),
            linear_color_stop(black(), 1.),
        )))
        .child(knob(p.shown).left(relative(s)).top(relative(1. - v)));
    // Six two stop bands, as a gradient here takes only two stops.
    let bands = (0..6).map(|i| {
        let (a, b) = (hsv_to_rgb([i as f32 * 60., 1., 1.]), hsv_to_rgb([(i + 1) as f32 * 60., 1., 1.]));
        let band = div().flex_1().h_full().bg(linear_gradient(
            90.,
            linear_color_stop(rgb(a), 0.),
            linear_color_stop(rgb(b), 1.),
        ));
        super::band_end(band, i, 6, R_PILL)
    });
    let hue = div()
        .w_full()
        .h(px(HUE_H))
        .flex()
        .rounded(px(R_PILL))
        .child(div().size_full().flex().rounded(px(R_PILL)).overflow_hidden().children(bands))
        .child(knob(pure).left(relative(h / 360.)).top(relative(0.5)));
    let hex_row = div()
        .flex()
        .items_center()
        .gap(px(S_2))
        .child(
            div()
                .size(px(SWATCH))
                .flex_none()
                .rounded(px(R_SM))
                .squircle()
                .border_1()
                .border_color(t.line)
                .bg(rgb(p.shown)),
        )
        .child(Field::new(child_id(id, 3)).input(p.hex.clone()));
    Popover::new(child_id(id, 2))
        .child(div().flex().flex_col().gap(px(S_3)).child(area(Part::Square, state, square)).child(area(
            Part::Hue,
            state,
            hue,
        )))
        .child(div().mt(px(S_3)).child(hex_row))
}

impl RenderOnce for ColourPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let ColourPicker { id, value, change, swatch: (w, h, radius) } = self;
        let state = window.use_keyed_state(child_id(&id, 0), cx, |window, cx| {
            let hex = cx.new(|cx| InputState::new(window, cx).default_value(to_hex(value)));
            let events = cx.subscribe_in(&hex, window, |p: &mut Pick, input, e: &InputEvent, window, cx| {
                if !matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    return;
                }
                if let Some(rgb) = parse_hex(&input.read(cx).value()) {
                    p.set(rehue(rgb, p.hsv), true, cx);
                }
                let text = to_hex(p.shown);
                input.update(cx, |i, cx| i.set_value(text, window, cx));
            });
            Pick { open: false, hsv: rgb_to_hsv(value), shown: value, hex, change: None, _events: events }
        });
        let hex = state.update(cx, |p, _| {
            if p.shown != value {
                p.hsv = rehue(value, p.hsv);
                p.shown = value;
            }
            p.change = change.clone();
            p.hex.clone()
        });
        let typing = hex.read(cx).focus_handle(cx).is_focused(window);
        if !typing && parse_hex(&hex.read(cx).value()) != Some(value) {
            hex.update(cx, |i, cx| i.set_value(to_hex(value), window, cx));
        }
        let open = state.read(cx).open && change.is_some();
        let toggle = state.clone();
        let trigger = div()
            .id(id.clone())
            .w(px(w))
            .h(px(h))
            .flex_none()
            .rounded(px(radius))
            .squircle()
            .border_1()
            .border_color(if open { t.accent } else { t.line_strong })
            .bg(rgb(value));
        let ring = t.accent;
        let trigger = match change {
            None => trigger.opacity(DISABLED),
            Some(_) => trigger.tab_index(0).focus_visible(move |s| s.border_color(ring)).cursor_pointer().on_click(
                move |_, _, cx| {
                    let opening = !toggle.read(cx).open;
                    if opening {
                        close_open(cx);
                        OPEN.with(|o| *o.borrow_mut() = Some(toggle.downgrade()));
                    }
                    toggle.update(cx, |p, cx| {
                        p.open = opening;
                        cx.notify();
                    });
                },
            ),
        };
        let pop =
            open.then(|| {
                let shut = state.clone();
                // A press elsewhere only closes the picker, so it neither reopens it from the swatch nor reaches what
                // is under it, as Select's list.
                let pop = div().child(panel(&t, &id, &state, cx)).on_mouse_down_out(move |_, _, cx| {
                    cx.stop_propagation();
                    shut.update(cx, |p, cx| {
                        p.open = false;
                        cx.notify();
                    })
                });
                div().absolute().top_full().left_0().mt(px(S_1)).child(
                    deferred(anchored().snap_to_window_with_margin(px(S_2)).child(pop)).with_priority(Z_MODAL + 1),
                )
            });
        div().relative().flex_none().child(trigger).children(pop)
    }
}
