//! FundaCAD 1's floating value popup (sketch/dimInput.ts, `.dim-input`): one row by the model point a tool acts on,
//! labelled number fields, the tool's switches, a tick and a cross. Tab walks the fields, Enter commits, Esc cancels.
//!
//! A tool builds a `ValuePopup` each frame from its state, renders it with what OK and Cancel do, and passes its
//! window's key presses to `key` first so Tab, Enter and Esc reach the popup wherever focus is.

mod blend;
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

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::tooltip::Tooltip;

use crate::theme::{Theme, R_SM, R_XS, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::{icon, text};

/// `.dim-btn`'s width, the tick and the cross.
const BTN_W: f32 = 26.;
/// The input's floor and cap, it grows with what is typed as FundaCAD 1's sizeToContent.
const INPUT_MIN: f32 = 22.;
const INPUT_MAX: f32 = 140.;
/// The problem line's widest, it wraps past it and at the popup's cap when that is narrower.
const PROBLEM_W: f32 = 264.;
/// Where the popup goes when the tool has no model point yet, from the window's top left.
const FALLBACK: Point<Pixels> = Point { x: px(360.), y: px(140.) };

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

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
}

impl Field {
    pub fn new(label: impl Into<SharedString>, unit: impl Into<SharedString>) -> Self {
        Field { label: label.into(), icon: None, unit: unit.into(), input: None, text: SharedString::default() }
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
    pub on: bool,
    pub tip: Option<SharedString>,
    click: Handler,
    /// Takes the styled chip in place of the click, for one that handles its own presses.
    wrap: Option<Rc<dyn Fn(Stateful<Div>) -> AnyElement>>,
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
    pub fields: Vec<Field>,
    pub chips: Vec<Chip>,
    problem: Option<SharedString>,
}

impl ValuePopup {
    /// `id` names the showing, a new id is a new popup that takes focus again.
    pub fn new(id: impl Into<SharedString>) -> Self {
        ValuePopup { id: id.into(), at: None, beside: None, fields: Vec::new(), chips: Vec::new(), problem: None }
    }

    pub fn id(&self) -> &SharedString {
        &self.id
    }

    /// The window point of the popup's top left, kept inside the window. None puts it at a fixed spot.
    pub fn at(mut self, at: Option<Point<Pixels>>) -> Self {
        self.at = at;
        self
    }

    /// The model point's window x and the box's offset right of it, so the box can flip left of it.
    pub fn beside(mut self, beside: Option<(f32, f32, f32)>) -> Self {
        self.beside = beside;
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
        self.chips.push(Chip { label: label.into(), on, tip: None, click: Rc::new(click), wrap: None });
        self
    }

    /// A switch that handles its own presses, see `profile_chip`.
    pub fn chip_wrapped(
        mut self,
        label: impl Into<SharedString>,
        on: bool,
        wrap: impl Fn(Stateful<Div>) -> AnyElement + 'static,
    ) -> Self {
        let click: Handler = Rc::new(|_, _| {});
        self.chips.push(Chip { label: label.into(), on, tip: None, click, wrap: Some(Rc::new(wrap)) });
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
        let fields: Vec<Div> = self.fields.iter().map(|f| field(t, f, window, cx)).collect();
        let chips = self.chips.iter().enumerate().map(|(n, c)| {
            let click = c.click.clone();
            let chip = button(t, ElementId::Name(format!("{}:chip:{n}", self.id).into()))
                .px(px(S_3))
                .text_size(px(11.))
                .font_weight(W_SEMIBOLD)
                .map(|d| match c.on {
                    true => d.text_color(t.accent_hot).border_color(t.accent).bg(t.accent_tint),
                    false => d.text_color(t.text_dim).hover(|s| s.text_color(t.text)),
                })
                .child(c.label.clone())
                .when_some(c.tip.clone(), |d, tip| {
                    d.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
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
        let tick = button(t, ElementId::Name(format!("{}:ok", self.id).into()))
            .w(px(BTN_W))
            .justify_center()
            .text_color(t.ok)
            .border_color(rgb(0x3f7a48))
            .hover(|s| s.bg(rgba(0x42824e40)))
            .child(icon("check", 13., t.ok))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                ok(window, cx)
            });
        let cross = button(t, ElementId::Name(format!("{}:cancel", self.id).into()))
            .w(px(BTN_W))
            .justify_center()
            .border_color(t.error)
            .hover(|s| s.bg(t.error_tint))
            .child(icon("close", 13., t.error))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                cancel(window, cx)
            });
        let (at, cap) = room::fit(self.at.unwrap_or(FALLBACK), self.beside, S_3);
        let row = div()
            .id(ElementId::Name(format!("value-popup:{}", self.id).into()))
            .flex()
            .gap(px(S_1))
            .when_some(cap, |d, w| d.flex_wrap().max_w(px(w)))
            .occlude()
            .children(fields)
            .children(chips)
            .child(tick)
            .child(cross);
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
                .shadow(t.shadow_2.clone())
                .child(why)
        });
        let measure = canvas(
            move |bounds, window, _| {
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
        deferred(anchored().position(at).snap_to_window_with_margin(px(S_3)).child(row)).into_any_element()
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

fn focus(input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    input.update(cx, |i, cx| {
        i.focus(window, cx);
        i.select_all(window, cx);
    });
}

/// `.dim-btn`: a square cell as tall as the row.
fn button(t: &Theme, id: ElementId) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .rounded(px(R_SM))
        .border_1()
        .border_color(t.line_strong)
        .bg(t.panel)
        .shadow(t.shadow_2.clone())
        .cursor_pointer()
}

/// `.dim-field`: NAME [value] UNIT in one row, 9 px bold caps for the name.
fn field(t: &Theme, f: &Field, window: &Window, cx: &App) -> Div {
    let name = match f.icon {
        Some(name) => div().flex_none().child(icon(name, 11., t.text_mute)),
        None => div().flex_none().child(f.label.to_uppercase()),
    };
    let value = match &f.input {
        Some(input) => {
            let on = input.focus_handle(cx).is_focused(window);
            let chars = input.read(cx).value().chars().count();
            div()
                .w(px(input_w(chars)))
                .px(px(3.))
                .py(px(1.))
                .rounded(px(R_SM))
                .border_1()
                .border_color(transparent_black())
                .when(on, |d| d.border_color(t.accent))
                .child(
                    Input::new(input).appearance(false).bordered(false).focus_bordered(false).text_size(px(12.)).p_0(),
                )
        }
        None => div().px(px(3.)).py(px(2.)).child(f.text.clone()),
    };
    let value = value.text_size(px(12.)).font_weight(W_SEMIBOLD).text_color(t.text);
    let unit = (!f.unit.is_empty()).then(|| {
        div()
            .flex_none()
            .px(px(S_1))
            .py(px(1.))
            .rounded(px(R_XS))
            .border_1()
            .border_color(t.line)
            .bg(t.panel_2)
            .text_color(t.text_dim)
            .child(f.unit.clone())
    });
    text(t, 9.)
        .flex()
        .items_center()
        .gap(px(S_1))
        .px(px(S_1))
        .py(px(3.))
        .font_weight(FontWeight::BOLD)
        .text_color(t.text_mute)
        .bg(t.panel)
        .border_1()
        .border_color(t.line_strong)
        .rounded(px(R_SM))
        .shadow(t.shadow_2.clone())
        .child(name)
        .child(value)
        .children(unit)
        .when(f.unit.is_empty(), |d| d.pr(px(S_2)))
}
