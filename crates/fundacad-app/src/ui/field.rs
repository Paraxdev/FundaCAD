//! Text and number fields: a sunken well without an outline, washed in the accent while typed into.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Input, InputState};

use super::look::*;
use super::reach;
use super::tokens::*;
use crate::theme::{ActiveTheme, Rgb, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Text,
    Param,
    Pref,
}

/// Whether the value stands: a rejected expression, or a stale cached one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Check {
    #[default]
    Fine,
    Error,
    Stale,
}

pub const PREF_NUMBER_W: f32 = 96.;
/// How strongly a field is washed in its accent while typed into, and in its warning.
const LIT: f32 = 0.12;

/// The well's fill and outline.
pub fn well(t: &Theme, check: Check, lit: f32) -> (Rgb, Rgb) {
    let c = match check {
        Check::Fine => {
            return (lerp(t.field_bg, t.accent.mix(LIT, t.field_bg), lit), lerp(t.field_edge, t.accent, lit))
        }
        Check::Error => t.error,
        Check::Stale => t.warn,
    };
    (c.mix(LIT, t.field_bg), lerp(t.field_edge, c, lit))
}

/// Paints a caller's own bordered box as a field, for `motion::toggle` with whether it is typed into.
pub fn paint<E: Styled>(t: &Theme, check: Check) -> impl Fn(E, crate::motion::Motion) -> E + 'static {
    let t = t.clone();
    move |d, m| {
        let (bg, edge) = well(&t, check, m.on);
        d.bg(bg).border_color(edge)
    }
}

pub fn look(t: &Theme, kind: Kind, check: Check, s: Status) -> Look {
    let mut l = Look::new(t);
    l.edge_w = BORDER;
    l.radius = R_LG;
    l.squircle = true;
    l.pad = Pad::yx(S_2, S_3);
    l.text = match kind {
        Kind::Text => FS_11,
        Kind::Param => FS_12,
        Kind::Pref => FS_13,
    };
    if kind == Kind::Pref {
        l.w = Some(PREF_NUMBER_W);
        l.h = Some(t.hit(PREF_CONTROL));
        l.pad = Pad::yx(0., S_3);
    }
    (l.bg, l.edge) = well(t, check, if s.focus { 1. } else { 0. });
    if !s.focus {
        l.bg = lerp(l.bg, t.hover_wash.mix(0.5, l.bg), s.hot());
    }
    if s.disabled {
        l.opacity = DISABLED_SELECT;
    }
    l
}

/// A field: an editable `input` when given, else the value drawn as text.
#[derive(IntoElement)]
pub struct Field {
    ctl: Ctl,
    kind: Kind,
    check: Check,
    input: Option<Entity<InputState>>,
    value: SharedString,
    placeholder: bool,
    unit: Option<SharedString>,
}

impl Field {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Field {
            ctl: Ctl::new(id),
            kind: Kind::Text,
            check: Check::Fine,
            input: None,
            value: SharedString::default(),
            placeholder: false,
            unit: None,
        }
    }
    /// The number field of an inspector row.
    pub fn number(id: impl Into<ElementId>) -> Self {
        Field { kind: Kind::Param, ..Field::new(id) }
    }
    pub fn kind(mut self, k: Kind) -> Self {
        self.kind = k;
        self
    }
    pub fn check(mut self, c: Check) -> Self {
        self.check = c;
        self
    }
    pub fn input(mut self, input: Entity<InputState>) -> Self {
        self.input = Some(input);
        self
    }
    pub fn value(mut self, v: impl Into<SharedString>) -> Self {
        self.value = v.into();
        self
    }
    /// Draws the value as a placeholder, in `--text-mute`.
    pub fn placeholder(mut self, v: impl Into<SharedString>) -> Self {
        self.value = v.into();
        self.placeholder = true;
        self
    }
    /// The unit, muted at the end of the field.
    pub fn unit(mut self, u: impl Into<SharedString>) -> Self {
        self.unit = Some(u.into());
        self
    }
}

impl Control for Field {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for Field {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let Field { mut ctl, kind, check, input, value, placeholder, unit } = self;
        let focus = input.as_ref().filter(|_| reach::active()).map(|i| i.focus_handle(cx));
        ctl.status.focus |= focus.as_ref().is_some_and(|f| f.is_focused(window));
        let el = ctl
            .root()
            .children(focus.and_then(|f| reach::probe(&f)))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .overflow_hidden();
        let el = match (&input, kind) {
            (Some(i), Kind::Param | Kind::Pref) => {
                let unit = unit.as_ref().map_or("", |u| u.as_ref());
                crate::shell::numpad::bind(el, i, crate::shell::numpad::kind(unit))
            }
            _ => el,
        };
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let l = look(&t, kind, check, s);
            let d = l.apply(d);
            let unit = unit.clone().map(|u| div().flex_none().text_color(t.text_mute).child(u));
            match &input {
                // The input pads itself, the field's own padding would double it.
                Some(i) => d
                    .p_0()
                    .when(unit.is_some(), |d| d.pr(px(S_3)))
                    .child(Input::new(i).appearance(false).bordered(false).focus_bordered(false).text_size(px(l.text))),
                None => d.whitespace_nowrap().child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(if placeholder { t.text_mute } else { t.text })
                        .child(value.clone()),
                ),
            }
            .children(unit)
        })
    }
}

/// A kit input that draws its own box, as the fields do.
pub fn boxed(t: &Theme, input: &Entity<InputState>) -> Input {
    Input::new(input).text_size(px(FS_11)).rounded(px(R_LG)).squircle().bg(t.field_bg).border_color(t.field_edge)
}

/// The field's frame only, for a caller that lays its own input inside, as the home search does.
pub fn frame(t: &Theme, kind: Kind, s: Status) -> Div {
    look(t, kind, Check::Fine, s).apply(div()).flex().items_center().min_w_0()
}

#[cfg(test)]
#[path = "field_tests.rs"]
mod tests;
