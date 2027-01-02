//! The floating value popup: one pill by the model point a tool acts on, holding its named values, its switches, OK
//! and Cancel. Tab walks the values, Enter commits, Esc cancels.
//!
//! A tool builds a `ValuePopup` each frame from its state, renders it with what OK and Cancel do, and passes its
//! window's key presses to `key` first so Tab, Enter and Esc reach the popup wherever focus is.

mod aside;
mod blend;
pub mod continuity_chip;
mod finger;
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

use super::layout::{self, Area};
use crate::motion::{hover_wash, Transition, Wash};
use crate::theme::{
    inner_radius, Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_MICRO, FS_SMALL, FS_TITLE, R_SM, S_0, S_1, S_2, S_3, W_MEDIUM,
    W_SEMIBOLD,
};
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

/// Every value, switch and end is this high, under a pointer and under a finger.
const CELL: f32 = 28.;
const FINGER: f32 = 44.;
pub(crate) const PILL_PAD: f32 = 4.;
pub(crate) const CELL_R: f32 = inner_radius(FLOAT_CHIP_RADIUS, PILL_PAD);
/// A value's floor and cap, it is as wide as its text between them.
const VALUE_MIN: f32 = 10.;
const VALUE_MAX: f32 = 180.;
/// Note: a left aligned input keeps 10 px free after its text and scrolls once less is left, so its box runs that far
/// under the unit.
const INPUT_TAIL: f32 = 10.;
const CARET_W: f32 = 1.5;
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

/// One named number with its unit.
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
    /// Typed by its owner's own keys (the sketch, the edge drag).
    pub keyed: bool,
    /// The keyed field the owner's keys type into, washed in the accent. Its text ends in `|` where the caret stands.
    pub active: bool,
    /// False while the value only follows the cursor, drawn muted.
    pub held: bool,
    /// What a press on a field its owner types does.
    tap: Option<Handler>,
    numeric: bool,
    /// The feature field, which a guide points at it with.
    name: Option<&'static str>,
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
            name: None,
        }
    }

    pub fn named(mut self, name: &'static str) -> Self {
        self.name = Some(name);
        self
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

/// A switch ahead of OK: Extrude's Symmetric, Push/Pull's operation.
#[derive(Clone)]
pub struct Chip {
    pub label: SharedString,
    /// Drawn alone with the label as its tooltip.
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
    grip: bool,
    /// The view whose handles the box hangs by, when a finger or a pen works it.
    by_finger: Option<WeakEntity<crate::viewport::Viewport>>,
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
            grip: false,
            by_finger: None,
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

    /// A tooltip on the switch added last.
    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        if let Some(c) = self.chips.last_mut() {
            c.tip = Some(tip.into());
        }
        self
    }

    /// Why the value was refused, hung under the row.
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

    /// The row, held at its spot and inside the window.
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
        let top = self.by_finger.as_ref().map(|_| Rc::new(finger::Top::default()));
        let fingers = for_fingers(cx) || compact;
        let size = if fingers { FINGER } else { CELL };
        let (chip_icon, end_icon) = if fingers { (22., 22.) } else { (18., 16.) };
        let fields = self.fields.iter().enumerate().map(|(i, f)| {
            let name = format!("{}:field:{i}", self.id);
            let spot = f.name.and_then(|n| crate::guide::spots::here(format!("field:{n}"), None));
            field(t, f, window, cx).debug_selector(|| name).when_some(spot, |d, spot| d.relative().child(spot))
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
                        .text_size(px(if fingers { FS_BODY } else { FS_SMALL }))
                        .font_weight(W_MEDIUM),
                })
                .map(|d| d.debug_selector(move || format!("popup-chip-{n}")))
                .map(|d| match c.on {
                    true => d.text_color(t.accent_hot).bg(t.accent_tint_2),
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
                Some(wrap) => wrap(chip.when_some(top.clone(), |d, top| d.relative().child(finger::own(top)))),
                None => chip
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        click(window, cx)
                    })
                    .into_any_element(),
            }
        });
        let opts =
            (!self.chips.is_empty()).then(|| div().flex().items_center().gap(px(S_0)).ml(px(S_1)).children(chips));
        let tick = button(size, ElementId::Name(format!("{}:ok", self.id).into()));
        let tick = hover_wash(ElementId::Name(format!("{}:ok-wash", self.id).into()), tick, Wash::bg(t.accent_hot))
            .w(px(size))
            .ml(px(S_1))
            .bg(t.accent)
            .justify_center()
            // A long press opens a tooltip and does nothing else.
            .when(!fingers, |d| d.tooltip(crate::ui::tooltip::text(crate::i18n::t("dim.confirm"))))
            .debug_selector(|| format!("{}:ok", self.id))
            .child(icon("check", end_icon, t.on_accent))
            .map(|d| on_press(d, fingers, move |window, cx| ok(window, cx)));
        let cross = button(size, ElementId::Name(format!("{}:cancel", self.id).into()));
        let cross =
            hover_wash(ElementId::Name(format!("{}:cancel-wash", self.id).into()), cross, Wash::bg(t.hover_wash))
                .w(px(size))
                .justify_center()
                .when(!fingers, |d| d.tooltip(crate::ui::tooltip::text(crate::i18n::t("common.cancel"))))
                .debug_selector(|| format!("{}:cancel", self.id))
                .child(icon("close", end_icon, t.text_dim))
                .map(|d| on_press(d, fingers, move |window, cx| cancel(window, cx)));
        let (at, cap) = self.placement.as_ref().and_then(|state| state.read(cx).placed()).unwrap_or_else(|| {
            room::fit(self.at.unwrap_or(FALLBACK), self.beside, window.viewport_size().height.as_f32(), S_3)
        });
        // Placed in the window's pixels, drawn in its own.
        let own_cap = cap.map(|c| c / layout::zoom(Area::Values));
        let row = div()
            .id(ElementId::Name(format!("value-popup:{}", self.id).into()))
            .debug_selector(|| "value-popup".into())
            .flex()
            .items_center()
            .gap(px(S_0))
            .p(px(PILL_PAD))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .bg(t.float_chip_bg)
            .shadow(t.float_shadow.clone())
            .when_some(own_cap, |d, w| d.flex_wrap().max_w(px(w)))
            .map(|d| match (self.following, fingers) {
                (true, _) => d,
                (_, true) => d.block_mouse_except_scroll(),
                _ => d.occlude(),
            })
            .when_some(self.placement.as_ref().filter(|_| self.grip), |d, state| {
                d.child(grip::handle(t, state, size, fingers, cx))
            })
            .children(fields)
            .children(opts)
            .when(!compact, |d| d.child(tick).child(cross));
        let problem = self.problem.clone().map(|why| problem_line(t, why, self.id.to_string(), own_cap));
        let measured = self.placement.clone();
        let guard = self.by_finger.clone().zip(self.placement.clone());
        let guard = guard.zip(top.clone()).map(|((view, state), top)| finger::guard(state, view, top));
        let measure = canvas(
            move |bounds, window, cx| {
                if let Some(state) = &measured {
                    state.update(cx, |p, _| p.popup = bounds);
                }
                if let Some(top) = &top {
                    *top.hit.borrow_mut() = Some(window.insert_hitbox(bounds, HitboxBehavior::Normal));
                }
                let sized = room::set_size(bounds.size.width.as_f32(), bounds.size.height.as_f32(), cap.is_some());
                if room::set_popup(bounds) | sized {
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let row = div().flex().flex_col().items_start().gap(px(S_1)).child(row).children(problem);
        let row =
            div().relative().flex().flex_col().children(guard).child(layout::scaled(Area::Values, row)).child(measure);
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

/// Why a value was refused, to hang under the box `id` it was typed into.
pub fn problem_line(t: &Theme, why: SharedString, id: String, cap: Option<f32>) -> Div {
    text(t, FS_MICRO)
        .debug_selector(move || format!("{id}:problem"))
        .max_w(px(cap.map_or(PROBLEM_W, |c| c.min(PROBLEM_W))))
        .px(px(S_2))
        .py(px(S_1))
        .font_weight(W_SEMIBOLD)
        .text_color(t.error)
        .bg(t.error.mix(0.12, t.panel))
        .rounded(px(R_SM))
        .squircle()
        .shadow(t.shadow_2.clone())
        .child(why)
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

/// How wide `said` runs at `size` in a value's weight, between the floor and the cap.
pub fn value_w(said: &str, size: f32, window: &Window) -> f32 {
    let mut face = font(crate::theme::UI_FONT);
    face.weight = W_SEMIBOLD;
    let run = TextRun {
        len: said.len(),
        font: face,
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(said.to_string().into(), px(size), &[run], None);
    (line.width().as_f32() + CARET_W).ceil().clamp(VALUE_MIN, VALUE_MAX)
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

/// The cell of one value its owner's keys type.
pub(crate) fn typed(t: &Theme, name: String, said: &str, window: &Window, cx: &App) -> Div {
    field(t, &Field::new(name, "").text(format!("{said}|")).active(true), window, cx)
}

pub(crate) fn cell_h(cx: &App) -> f32 {
    if for_fingers(cx) || crate::ui::compact::on() {
        FINGER
    } else {
        CELL
    }
}

/// A plain cell on the pill's own fill, washed under the pointer.
fn button(size: f32, id: ElementId) -> Stateful<Div> {
    div().id(id).flex_none().flex().items_center().h(px(size)).rounded(px(CELL_R)).squircle().cursor_pointer()
}

/// One cell of the pill: the name, the value and its unit, all of it a target for the value.
pub(crate) fn field(t: &Theme, f: &Field, window: &Window, cx: &App) -> Div {
    let fingers = for_fingers(cx) || crate::ui::compact::on();
    let (high, size, small) = if fingers { (FINGER, FS_TITLE, FS_SMALL) } else { (CELL, FS_BODY, FS_MICRO) };
    let on = f.active || f.input.as_ref().is_some_and(|i| i.focus_handle(cx).is_focused(window));
    let quiet = if on { t.accent_hot } else { t.text_dim };
    let name = match f.icon {
        Some(name) => Some(div().flex_none().child(icon(name, if fingers { 18. } else { 14. }, quiet))),
        None if f.label.is_empty() => None,
        None => Some(div().flex_none().text_color(quiet).child(f.label.clone())),
    };
    // An angle nobody set is none at all, so its empty input says 0.
    let hint = |said: &str| (said.is_empty() && f.unit.as_ref() == "°").then_some("0");
    let mut tail = 0.;
    let value = match &f.input {
        Some(input) => {
            let said = input.read(cx).value();
            let hint = hint(&said);
            tail = INPUT_TAIL;
            div()
                .relative()
                .w(px(value_w(hint.unwrap_or(&said), size, window) + tail))
                .h(px(high))
                .flex()
                .items_center()
                .children(hint.map(|h| div().absolute().left_0().text_color(t.text_mute).child(h)))
                .child(
                    Input::new(input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .text_size(px(size))
                        .p_0()
                        .when(fingers, |i| i.h(px(high))),
                )
        }
        None => {
            let (said, caret) = match f.text.strip_suffix('|') {
                Some(said) if f.active => (SharedString::from(said.to_string()), true),
                _ => (f.text.clone(), false),
            };
            let caret =
                caret.then(|| div().flex_none().w(px(CARET_W)).h(px(size + 2.)).rounded_full().bg(t.accent_hot));
            div().min_w(px(VALUE_MIN)).flex().items_center().child(said).children(caret)
        }
    };
    let ink = if f.held { t.text } else { t.text_dim };
    let value = value.flex_none().text_size(px(size)).font_weight(W_SEMIBOLD).text_color(ink);
    let gap = if f.unit.as_ref() == "°" { 0. } else { 3. };
    let unit =
        (!f.unit.is_empty()).then(|| div().flex_none().ml(px(gap - tail)).text_color(t.text_dim).child(f.unit.clone()));
    let cell = text(t, small)
        .flex_none()
        .flex()
        .items_center()
        .h(px(high))
        .px(px(if fingers { S_3 } else { S_2 }))
        .rounded(px(CELL_R))
        .squircle()
        .font_weight(W_MEDIUM)
        .when(on, |d| d.bg(t.accent_tint))
        .children(name.map(|n| n.mr(px(S_1 + S_0))))
        .child(value)
        .children(unit);
    let cell = match &f.input {
        Some(input) => {
            let cell = if f.numeric { super::numpad::bind(cell, input, super::numpad::kind(&f.unit)) } else { cell };
            let input = input.clone();
            cell.cursor_text().capture_any_mouse_down(|_, _, _| TAPPED.set(true)).on_mouse_down(
                MouseButton::Left,
                move |_, window, cx| {
                    if !input.focus_handle(cx).is_focused(window) {
                        focus(&input, window, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                },
            )
        }
        None => cell,
    };
    cell.when(f.keyed || f.tap.is_some(), |d| {
        let (raw, unit) = (f.text.clone(), f.unit.clone());
        d.capture_any_mouse_down(move |e, w, cx| {
            if e.button == MouseButton::Left {
                super::numpad::keyed(&raw, &unit, e.position, w, cx)
            }
        })
    })
    .when_some(
        f.tap.clone().filter(|_| for_fingers(cx) || matches!(last_pointer(), PointerKind::Touch | PointerKind::Pen)),
        |d, tap| {
            d.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                tap(window, cx)
            })
        },
    )
}
