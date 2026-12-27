//! Text and number fields. [`Kind::Text`] is FC1 `.sm-input` in _modals.scss, [`Kind::Param`] is `.param-row input`
//! in _inspector.scss with `.input-error` and `.param-stale`, [`Kind::Pref`] is `.pref-number .sm-input` in
//! _prefs.scss. The unit chip is `.param-value .dim-unit` over `.dim-unit` in _utilities.scss.

use gpui::*;
use gpui_kit::component::input::{Input, InputState};

use super::look::*;
use super::reach;
use super::tokens::*;
use crate::theme::{ActiveTheme, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Text,
    Param,
    Pref,
}

/// Whether the value stands: `.input-error` for a rejected expression, `.param-stale` for a stale cached one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Check {
    #[default]
    Fine,
    Error,
    Stale,
}

/// `.pref-number .sm-input { width: 96px }`.
pub const PREF_NUMBER_W: f32 = 96.;
/// `.param-value .dim-unit`, `padding: 2px 5px`.
pub const UNIT_PAD: (f32, f32) = (2., 5.);

/// The _glass.scss finish on `.sm-input` and `.sm-select`: a squircle on a faint wash, focus in a
/// 60% accent edge and a 14% ring.
pub fn glass_input(t: &Theme, l: &mut Look, s: Status) {
    l.radius = R_LG;
    l.squircle = true;
    l.bg = t.toggle_hover();
    l.edge = lerp(t.kbd_line(), t.edge_hover(), s.hot());
    if s.focus {
        l.edge = t.accent_mix(0.6);
        l.shadow.push(css_shadow(0., 0., 0., FIELD_RING, t.accent_mix(0.14)));
    }
}

pub fn look(t: &Theme, kind: Kind, check: Check, s: Status) -> Look {
    let mut l = Look::new(t);
    l.bg = t.panel_2;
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
    let focus = if s.focus { 1. } else { 0. };
    l.edge = lerp(lerp(t.line_strong, t.edge_hover(), s.hot()), t.accent, focus);
    if kind != Kind::Param {
        glass_input(t, &mut l, s);
    }
    if kind == Kind::Param && s.focus {
        l.bg = t.bg;
        l.shadow.push(css_shadow(0., 0., 0., FIELD_RING, t.accent_tint));
    }
    let flag = match check {
        Check::Fine => None,
        Check::Error => Some((t.error, 0.18)),
        Check::Stale => Some((t.warn, 0.15)),
    };
    if let Some((c, a)) = flag {
        l.edge = c;
        l.shadow = vec![css_shadow(0., 0., 0., FIELD_RING, c.alpha(a))];
    }
    if s.disabled {
        l.opacity = DISABLED_SELECT;
    }
    l
}

/// `.param-value .dim-unit`, and `.static` once an expression pins the unit.
pub fn unit_look(t: &Theme, fixed: bool, s: Status) -> Look {
    let mut l = Look::new(t);
    l.text = FS_12;
    l.pad = Pad::yx(UNIT_PAD.0, UNIT_PAD.1);
    l.radius = R_XS;
    l.squircle = true;
    l.edge_w = BORDER;
    if fixed {
        l.fg = t.text_dim;
        return l;
    }
    l.bg = t.panel_2;
    l.edge = lerp(t.line, t.accent, s.hot());
    l.fg = lerp(t.text_dim, t.accent_hot, s.hot());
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
    unit: Option<(SharedString, bool)>,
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
    /// The unit chip after the field. `fixed` is `.dim-unit.static`, not pressable.
    pub fn unit(mut self, u: impl Into<SharedString>, fixed: bool) -> Self {
        self.unit = Some((u.into(), fixed));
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
                let unit = unit.as_ref().map_or("", |(u, _)| u.as_ref());
                crate::shell::numpad::bind(el, i, crate::shell::numpad::kind(unit))
            }
            _ => el,
        };
        let tf = t.clone();
        let field = stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let l = look(&tf, kind, check, s);
            let d = l.apply(d);
            match &input {
                // The input pads itself, the field's own padding would double it.
                Some(i) => d
                    .p_0()
                    .child(Input::new(i).appearance(false).bordered(false).focus_bordered(false).text_size(px(l.text))),
                None => d
                    .whitespace_nowrap()
                    .text_color(if placeholder { tf.text_mute } else { tf.text })
                    .child(value.clone()),
            }
        });
        let chip = unit.map(|(u, fixed)| {
            let id = child_id(&ctl.id, 0);
            let forced = ctl.forced.map(|_| Status::REST);
            stateful(id.clone(), div().id(id).flex_none(), Status::REST, forced, move |d, s| {
                unit_look(&t, fixed, s).apply(d).child(u.clone())
            })
        });
        div().flex().flex_1().items_center().gap(px(S_1)).min_w_0().child(field).children(chip)
    }
}

/// The field's frame only, for a caller that lays its own input inside, as the home search does.
pub fn frame(t: &Theme, kind: Kind, s: Status) -> Div {
    look(t, kind, Check::Fine, s).apply(div()).flex().items_center().min_w_0()
}

#[cfg(test)]
#[path = "field_tests.rs"]
mod tests;
