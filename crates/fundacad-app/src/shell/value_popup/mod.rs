//! FundaCAD 1's floating value popup (sketch/dimInput.ts, `.dim-input`): one row by the model point a tool acts on,
//! labelled number fields, the tool's switches, a tick and a cross. Tab walks the fields, Enter commits, Esc cancels.
//!
//! A tool builds a `ValuePopup` each frame from its state, renders it with what OK and Cancel do, and passes its
//! window's key presses to `key` first so Tab, Enter and Esc reach the popup wherever focus is.

mod blend;
pub mod continuity_chip;
mod grip;
mod host;
pub mod profile_chip;
pub mod room;
pub(super) use host::install;
pub use host::popup_type;
pub(in crate::shell) use host::{keys_reach, popup_blend};
pub mod tools;

#[cfg(test)]
#[path = "value_popup_tests.rs"]
mod tests;

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Input, InputState};

use crate::motion::{hover_wash, Transition, Wash};
use crate::theme::{inner_radius, Theme, FLOAT_CHIP_RADIUS, R_SM, S_0, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::{for_fingers, icon, text};

/// The caret in a chip's lower right corner that says a click opens a menu.
pub(crate) fn corner_caret(color: impl Into<Hsla>) -> impl IntoElement {
    div().absolute().right(px(1.)).bottom(px(1.)).child(icon("caretDown", 7., color))
}

pub(in crate::shell) fn take_ends() -> Option<Ends> {
    ENDS.take()
}

/// Any open chip panel closed, true when one was.
pub fn close_panels() -> bool {
    profile_chip::close() | continuity_chip::close()
}

/// `.dim-btn`: every option, the tick and the cross are a 24 px square.
const BTN_W: f32 = 24.;
/// `.dim-field`'s height and its input's, a pixel inside it.
const FIELD_H: f32 = 24.;
const INPUT_H: f32 = 22.;
/// Every button and field under a finger.
const FINGER: f32 = 44.;
/// `.dim-opts` and `.dim-end` stand this far off what comes before them.
const GROUP_GAP: f32 = 4.;
// FC1 .dim-input: chip padding 3, field and button radius 7, field padding 0 3 0 5, option label 11.
const CHIP_PAD: f32 = 3.;
const BTN_R: f32 = inner_radius(FLOAT_CHIP_RADIUS, CHIP_PAD);
const FIELD_PL: f32 = 5.;
const OPT_TEXT: f32 = 11.;
/// The input's floor and cap, it grows with what is typed as FundaCAD 1's sizeToContent.
const INPUT_MIN: f32 = 22.;
const INPUT_MAX: f32 = 140.;
/// The problem line's widest, it wraps past it and at the popup's cap when that is narrower.
const PROBLEM_W: f32 = 264.;
/// Where the popup goes when the tool has no model point yet, from the window's top left.
const FALLBACK: Point<Pixels> = Point { x: px(360.), y: px(140.) };

pub(in crate::shell) type Handler = Rc<dyn Fn(&mut Window, &mut App)>;
/// OK, and Cancel where the popup has one.
pub(in crate::shell) type Ends = (Handler, Option<Handler>);

thread_local! {
    /// What the popup drawn this frame does on its tick and its cross, for the compact shell's own buttons.
    static ENDS: std::cell::RefCell<Option<Ends>> = const { std::cell::RefCell::new(None) };
    /// A field of the popup shown was tapped, so the on screen keyboard may stay for the fields that replace it.
    static TAPPED: Cell<bool> = const { Cell::new(false) };
}

/// One labelled number: NAME [value] UNIT.
#[derive(Clone)]
pub struct Field {
    pub label: SharedString,
    /// Drawn in place of the label, which is then its tooltip, as "angle" for ∠.
    pub icon: Option<&'static str>,
    /// "mm", "°", empty for a count.
    pub unit: SharedString,
    /// Where typing goes. None shows `text` read only, a value bound to an expression.
    pub input: Option<Entity<InputState>>,
    pub text: SharedString,
    /// Typed by its owner's own keys (the sketch, the edge drag), drawn as an input cell.
    pub keyed: bool,
    /// The keyed field the owner's keys type into, outlined in the accent.
    pub active: bool,
    /// False while the value only follows the cursor, drawn muted.
    pub held: bool,
    /// What a press on a field its owner types does.
    tap: Option<Handler>,
    numeric: bool,
}

impl Field {
    pub fn new(label: impl Into<SharedString>, unit: impl Into<SharedString>) -> Self {
        Field {
            label: label.into(),
            icon: None,
            unit: unit.into(),
            input: None,
            text: SharedString::default(),
            keyed: false,
            active: false,
            held: true,
            tap: None,
            numeric: true,
        }
    }

    fn free_text(mut self) -> Self {
        self.numeric = false;
        self
    }

    pub fn keyed(mut self, keyed: bool) -> Self {
        self.keyed = keyed;
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn held(mut self, held: bool) -> Self {
        self.held = held;
        self
    }

    pub fn on_tap(mut self, tap: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.tap = Some(Rc::new(tap));
        self
    }

    pub fn icon(mut self, icon: Option<&'static str>) -> Self {
        self.icon = icon;
        self
    }

    pub fn input(mut self, input: Entity<InputState>) -> Self {
        self.input = Some(input);
        self
    }

    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = text.into();
        self
    }
}

/// A switch ahead of the tick, `.dim-toggle`: Extrude's Symmetric, Push/Pull's operation.
#[derive(Clone)]
pub struct Chip {
    pub label: SharedString,
    /// Drawn alone with the label as its tooltip, as `.dim-btn` shows an option that has an icon.
    pub icon: Option<&'static str>,
    pub on: bool,
    pub tip: Option<SharedString>,
    click: Handler,
    /// Takes the styled chip in place of the click, for one that handles its own presses.
    wrap: Option<Rc<dyn Fn(Transition<Stateful<Div>>) -> AnyElement>>,
}

/// What a key did to the popup, for the host to act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Tab or Shift-Tab moved to another field, nothing more to do.
    Walked,
    Commit,
    Cancel,
}

#[derive(Clone)]
pub struct ValuePopup {
    id: SharedString,
    at: Option<Point<Pixels>>,
    beside: Option<(f32, f32, f32)>,
    docked: bool,
    pub fields: Vec<Field>,
    pub chips: Vec<Chip>,
    problem: Option<SharedString>,
    following: bool,
    placement: Option<Entity<grip::Placement>>,
}

impl ValuePopup {
    /// `id` names the showing, a new id is a new popup that takes focus again.
    pub fn new(id: impl Into<SharedString>) -> Self {
        ValuePopup {
            id: id.into(),
            at: None,
            beside: None,
            docked: false,
            fields: Vec::new(),
            chips: Vec::new(),
            problem: None,
            following: false,
            placement: None,
        }
    }

    pub fn id(&self) -> &SharedString {
        &self.id
    }

    /// The window point of the popup's top left, kept inside the window. None puts it at a fixed spot.
    pub fn at(mut self, at: Option<Point<Pixels>>) -> Self {
        self.at = at;
        self
    }

    /// Riding along with a drag's cursor, so the chip lets the drag's moves through when the cursor runs onto it.
    pub fn following(mut self, following: bool) -> Self {
        self.following = following;
        self
    }

    /// The model point's window x and the box's offset right of it, so the box can flip left of it.
    pub fn beside(mut self, beside: Option<(f32, f32, f32)>) -> Self {
        self.beside = beside;
        self
    }

    /// Standing at a fixed spot, `at` is then its top right, so its tick stays put whatever the fields hold.
    pub fn docked(mut self, at: Point<Pixels>) -> Self {
        (self.at, self.beside, self.docked) = (Some(at), None, true);
        self
    }

    pub fn field(mut self, field: Field) -> Self {
        self.fields.push(field);
        self
    }

    pub fn chip(
        mut self,
        label: impl Into<SharedString>,
        on: bool,
        click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.chips.push(Chip { label: label.into(), icon: None, on, tip: None, click: Rc::new(click), wrap: None });
        self
    }

    /// The last chip's icon, which then stands for its word.
    pub fn chip_icon(mut self, icon: &'static str) -> Self {
        if let Some(c) = self.chips.last_mut() {
            c.icon = Some(icon);
        }
        self
    }

    /// A switch that handles its own presses, see `profile_chip`.
    pub fn chip_wrapped(
        mut self,
        label: impl Into<SharedString>,
        on: bool,
        wrap: impl Fn(Transition<Stateful<Div>>) -> AnyElement + 'static,
    ) -> Self {
        let click: Handler = Rc::new(|_, _| {});
        self.chips.push(Chip { label: label.into(), icon: None, on, tip: None, click, wrap: Some(Rc::new(wrap)) });
        self
    }

    /// A tooltip on the switch added last, as a `.dim-toggle`'s title.
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        if let Some(c) = self.chips.last_mut() {
            c.tip = Some(tip.into());
        }
        self
    }

    /// `.dim-problem`: why the value was refused, hung under the row.
    pub fn problem(mut self, why: Option<SharedString>) -> Self {
        self.problem = why;
        self
    }

    fn inputs(&self) -> Vec<&Entity<InputState>> {
        self.fields.iter().filter_map(|f| f.input.as_ref()).collect()
    }

    /// The field holding focus, by its place among the typed fields.
    pub fn focused(&self, window: &Window, cx: &App) -> Option<usize> {
        self.inputs().iter().position(|i| i.focus_handle(cx).is_focused(window))
    }

    /// Puts focus in the first field with its text selected, as DimInput.show does.
    pub fn focus_first(&self, window: &mut Window, cx: &mut App) {
        if let Some(i) = self.inputs().first() {
            focus(i, window, cx);
            if !TAPPED.get() {
                window.dismiss_virtual_keyboard();
            }
        }
    }

    /// Tab and Shift-Tab walk the fields, Enter commits and Esc cancels, from anywhere in the window. None when the
    /// key is not the popup's.
    pub fn key(&self, ks: &Keystroke, window: &mut Window, cx: &mut App) -> Option<Act> {
        let m = ks.modifiers;
        if m.control || m.alt || m.platform {
            return None;
        }
        match ks.key.as_str() {
            "tab" => {
                let inputs = self.inputs();
                let next = walk(inputs.len(), self.focused(window, cx), m.shift)?;
                focus(inputs[next], window, cx);
                if let Some(f) = self.fields.iter().filter(|f| f.input.is_some()).nth(next).filter(|f| f.numeric) {
                    super::numpad::walked(inputs[next], super::numpad::kind(&f.unit), window, cx);
                }
                Some(Act::Walked)
            }
            "enter" if !m.shift => Some(Act::Commit),
            "escape" => Some(Act::Cancel),
            _ => None,
        }
    }

    /// `.dim-input`: the row, held at its spot and inside the window.
    pub fn render(
        self,
        t: &Theme,
        window: &Window,
        cx: &App,
        ok: impl Fn(&mut Window, &mut App) + 'static,
        cancel: impl Fn(&mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let (ok, cancel): (Handler, Handler) = (Rc::new(ok), Rc::new(cancel));
        let compact = crate::ui::compact::on();
        if compact {
            ENDS.set(Some((ok.clone(), (self.id != "section").then(|| cancel.clone()))));
        }
        let fingers = for_fingers(cx) || compact;
        let size = if fingers { FINGER } else { BTN_W };
        let (chip_icon, end_icon) = if fingers { (22., 22.) } else { (16., 15.) };
        let fields = self.fields.iter().enumerate().map(|(i, f)| {
            let name = format!("{}:field:{i}", self.id);
            field(t, f, window, cx).debug_selector(|| name)
        });
        let fields: Vec<Div> = fields.collect();
        let chips = self.chips.iter().enumerate().map(|(n, c)| {
            let click = c.click.clone();
            let wash = if c.on { Wash::default() } else { Wash::bg(t.hover_wash).fg(t.text) };
            let chip = button(size, ElementId::Name(format!("{}:chip:{n}", self.id).into()));
            let chip = hover_wash(ElementId::Name(format!("{}:chip-wash:{n}", self.id).into()), chip, wash)
                .map(|d| match c.icon {
                    Some(_) => d.w(px(size)).justify_center(),
                    None => d
                        .when(fingers, |d| d.min_w(px(size)).justify_center())
                        .px(px(S_2))
                        .text_size(px(OPT_TEXT))
                        .font_weight(W_SEMIBOLD),
                })
                .map(|d| d.debug_selector(move || format!("popup-chip-{n}")))
                .map(|d| match c.on {
                    true => d.text_color(t.accent_hot).bg(t.accent.mix(0.24, t.panel)),
                    false => d.text_color(t.text_dim),
                })
                .map(|d| match c.icon {
                    Some(name) => d.child(icon(name, chip_icon, if c.on { t.accent_hot } else { t.text_dim })),
                    None if c.label.is_empty() => d,
                    None => d.child(c.label.clone()),
                })
                .map(|d| {
                    let tip = c.tip.clone().or_else(|| c.icon.map(|_| c.label.clone()));
                    match tip {
                        Some(tip) => d.tooltip(crate::ui::tooltip::text(tip)),
                        None => d,
                    }
                });
            match &c.wrap {
                Some(wrap) => wrap(chip),
                None => chip
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        click(window, cx)
                    })
                    .into_any_element(),
            }
        });
        let opts = (!self.chips.is_empty())
            .then(|| div().flex().items_center().gap(px(S_0)).ml(px(GROUP_GAP)).children(chips));
        let tick = button(size, ElementId::Name(format!("{}:ok", self.id).into()));
        let tick = hover_wash(
            ElementId::Name(format!("{}:ok-wash", self.id).into()),
            tick,
            Wash::bg(Hsla::from(t.ok).opacity(0.18)),
        )
        .w(px(size))
        .ml(px(GROUP_GAP))
        .justify_center()
        // A long press opens a tooltip and does nothing else.
        .when(!fingers, |d| d.tooltip(crate::ui::tooltip::text(crate::i18n::t("dim.confirm"))))
        .debug_selector(|| format!("{}:ok", self.id))
        .child(icon("check", end_icon, t.ok))
        .map(|d| on_press(d, fingers, move |window, cx| ok(window, cx)));
        let cross = button(size, ElementId::Name(format!("{}:cancel", self.id).into()));
        let cross =
            hover_wash(ElementId::Name(format!("{}:cancel-wash", self.id).into()), cross, Wash::bg(t.error_tint))
                .w(px(size))
                .justify_center()
                .when(!fingers, |d| d.tooltip(crate::ui::tooltip::text(crate::i18n::t("common.cancel"))))
                .debug_selector(|| format!("{}:cancel", self.id))
                .child(icon("close", end_icon, t.error))
                .map(|d| on_press(d, fingers, move |window, cx| cancel(window, cx)));
        let (at, cap) = self
            .placement
            .as_ref()
            .and_then(|state| state.read(cx).placed())
            .unwrap_or_else(|| room::fit(self.at.unwrap_or(FALLBACK), self.beside, S_3));
        // `.dim-input`: one glass chip holding the flat fields, the options and the two ends.
        let row = div()
            .id(ElementId::Name(format!("value-popup:{}", self.id).into()))
            .debug_selector(|| "value-popup".into())
            .flex()
            .items_center()
            .gap(px(S_0))
            .p(px(CHIP_PAD))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .bg(t.float_chip_bg)
            .shadow(t.float_shadow.clone())
            .when_some(cap, |d, w| d.flex_wrap().max_w(px(w)))
            .map(|d| match (self.following, fingers) {
                (true, _) => d,
                (_, true) => d.block_mouse_except_scroll(),
                _ => d.occlude(),
            })
            .when_some(self.placement.as_ref(), |d, state| d.child(grip::handle(t, state, size, fingers, cx)))
            .children(fields)
            .children(opts)
            .when(!compact, |d| d.child(tick).child(cross));
        let problem = self.problem.clone().map(|why| {
            text(t, 10.)
                .max_w(px(cap.map_or(PROBLEM_W, |c| c.min(PROBLEM_W))))
                .px(px(S_2))
                .py(px(S_1))
                .font_weight(W_SEMIBOLD)
                .text_color(t.error)
                .bg(t.panel)
                .border_1()
                .border_color(t.error)
                .rounded(px(R_SM))
                .squircle()
                .shadow(t.shadow_2.clone())
                .child(why)
        });
        let measured = self.placement.clone();
        let measure = canvas(
            move |bounds, window, cx| {
                if let Some(state) = &measured {
                    state.update(cx, |p, _| p.popup = bounds);
                }
                if room::set_size(bounds.size.width.as_f32(), bounds.size.height.as_f32(), cap.is_some()) {
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let row = div().relative().flex().flex_col().items_start().gap(px(S_1)).child(row).children(problem);
        let row = row.child(measure);
        let corner = if self.docked { Anchor::TopRight } else { Anchor::TopLeft };
        let popup = deferred(
            anchored()
                .anchor(corner)
                .position(at)
                .snap_to_window_with_margin(crate::ui::compact::margin(S_3))
                .child(row),
        )
        .into_any_element();
        match self.placement {
            Some(state) => grip::in_stage(state, popup),
            None => popup,
        }
    }
}

/// The field after `from` among `n`, or before it going `back`, wrapping; the first with none focused.
pub fn walk(n: usize, from: Option<usize>, back: bool) -> Option<usize> {
    if n == 0 {
        return None;
    }
    Some(match (from, back) {
        (None, _) => 0,
        (Some(i), false) => (i + 1) % n,
        (Some(i), true) => (i + n - 1) % n,
    })
}

/// The input's width for `chars` characters at 12 px, floored and capped.
pub fn input_w(chars: usize) -> f32 {
    (chars as f32 * 7. + 8.).clamp(INPUT_MIN, INPUT_MAX)
}

/// Focus nobody tapped for: a keyboard with keys types into it, the on screen one waits for a tap on the field.
pub(crate) fn focus_quietly(input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    focus(input, window, cx);
    window.dismiss_virtual_keyboard();
}

fn focus(input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    input.update(cx, |i, cx| {
        i.focus(window, cx);
        i.select_all(window, cx);
    });
}

/// Runs `act` on a press. A finger that rests on the button arrives as the right one and means the same.
fn on_press<E: InteractiveElement + gpui::prelude::FluentBuilder>(
    el: E,
    fingers: bool,
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> E {
    let act: Handler = Rc::new(act);
    let held = act.clone();
    el.on_mouse_down(MouseButton::Left, move |_, window, cx| {
        cx.stop_propagation();
        act(window, cx)
    })
    .when(fingers, |d| {
        d.on_mouse_down(MouseButton::Right, move |_, window, cx| {
            cx.stop_propagation();
            held(window, cx)
        })
    })
}

/// `.dim-btn`: a plain cell on the box's own fill, washed under the pointer.
fn button(size: f32, id: ElementId) -> Stateful<Div> {
    div().id(id).flex_none().flex().items_center().h(px(size)).rounded(px(BTN_R)).squircle().cursor_pointer()
}

/// `.dim-field`: NAME [value] unit, flat on the box's own fill, the name in micro bold.
pub(crate) fn field(t: &Theme, f: &Field, window: &Window, cx: &App) -> Div {
    let (high, input_high, least) = match for_fingers(cx) || crate::ui::compact::on() {
        true => (FINGER, FINGER, FINGER),
        false => (FIELD_H, INPUT_H, INPUT_MIN),
    };
    let name = match f.icon {
        Some(name) => div().flex_none().child(icon(name, 11., t.text_mute)),
        None => div().flex_none().child(f.label.clone()),
    };
    let value = match &f.input {
        Some(input) => {
            let on = input.focus_handle(cx).is_focused(window);
            let chars = input.read(cx).value().chars().count();
            div()
                .w(px(input_w(chars).max(least)))
                .h(px(input_high))
                .flex()
                .items_center()
                .px(px(S_1))
                .rounded(px(inner_radius(BTN_R, 1.)))
                .squircle()
                .bg(t.field_bg)
                .border_1()
                .border_color(transparent_black())
                .when(on, |d| d.border_color(t.accent))
                .when(f.numeric, |d| super::numpad::bind(d, input, super::numpad::kind(&f.unit)))
                .capture_any_mouse_down(|_, _, _| TAPPED.set(true))
                .child(
                    Input::new(input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .text_size(px(12.))
                        .p_0()
                        .when(for_fingers(cx) || crate::ui::compact::on(), |i| i.h(px(input_high))),
                )
        }
        None if f.keyed => div()
            .min_w(px(input_w(f.text.chars().count()).max(least)))
            .h(px(input_high))
            .flex()
            .items_center()
            .px(px(S_1))
            .rounded(px(inner_radius(BTN_R, 1.)))
            .squircle()
            .bg(t.field_bg)
            .border_1()
            .border_color(if f.active { Hsla::from(t.accent) } else { transparent_black() })
            .child(f.text.clone()),
        None => div().px(px(S_1)).child(f.text.clone()),
    };
    let ink = if f.held { t.text } else { t.text_mute };
    let value = value.text_size(px(12.)).font_weight(W_SEMIBOLD).text_color(ink);
    let unit = (!f.unit.is_empty())
        .then(|| div().flex_none().px(px(S_0)).font_weight(W_SEMIBOLD).text_color(t.text_mute).child(f.unit.clone()));
    text(t, 10.)
        .flex()
        .items_center()
        .gap(px(CHIP_PAD))
        .h(px(high))
        .pl(px(FIELD_PL))
        .pr(px(CHIP_PAD))
        .rounded(px(BTN_R))
        .squircle()
        .font_weight(FontWeight::BOLD)
        .text_color(t.text_mute)
        .child(name)
        .child(value)
        .children(unit)
        .when(f.keyed || f.tap.is_some(), |d| {
            let (raw, unit) = (f.text.clone(), f.unit.clone());
            d.capture_any_mouse_down(move |e, w, cx| {
                if e.button == MouseButton::Left {
                    super::numpad::keyed(&raw, &unit, e.position, w, cx)
                }
            })
        })
        .when_some(
            f.tap
                .clone()
                .filter(|_| for_fingers(cx) || matches!(last_pointer(), PointerKind::Touch | PointerKind::Pen)),
            |d, tap| {
                d.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    tap(window, cx)
                })
            },
        )
}
