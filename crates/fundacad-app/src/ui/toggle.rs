//! FC1 components/ui/Toggle.vue: `.float-toggle`, `.ft-label`, `.ft-state` and `.ft-switch` in _float.scss, and
//! the inspector's `.param-switch` in _inspector.scss as [`SwitchKind::Param`].

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Rgb, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SwitchKind {
    /// `.ft-switch`, 36 by 20.
    #[default]
    Float,
    /// `.param-switch .track`, 30 by 17 with an edge.
    Param,
}

/// The track, the knob, and the knob's left offset inside the track's border.
pub fn switch_look(t: &Theme, kind: SwitchKind, s: Status) -> (Look, Look, f32) {
    let (mut track, mut knob) = (Look::new(t), Look::new(t));
    track.radius = R_PILL;
    // Note: a knob radius near half its size makes the shader draw a circle, so it stays small to match the track.
    knob.radius = 4.;
    knob.squircle = true;
    let x = match kind {
        SwitchKind::Float => {
            track.w = Some(FT_SWITCH_W);
            track.h = Some(FT_SWITCH_H);
            track.bg = lerp(t.raised_2, lerp(t.accent, t.accent_hot, s.hot()), s.on);
            knob.w = Some(FT_KNOB);
            knob.h = Some(FT_KNOB);
            knob.bg = lerp(t.text, t.on_accent, s.on);
            track = track.focus_ring(t, s.focus);
            (FT_SWITCH_H - FT_KNOB) / 2. + (FT_SWITCH_W - FT_SWITCH_H) * s.on
        }
        SwitchKind::Param => {
            track.w = Some(PARAM_SWITCH_W);
            track.h = Some(PARAM_SWITCH_H);
            track.edge_w = BORDER;
            track.bg = lerp(t.panel_2, t.accent, s.on);
            track.edge = lerp(t.line_strong, t.accent, s.on);
            knob.w = Some(PARAM_KNOB);
            knob.h = Some(PARAM_KNOB);
            knob.bg = lerp(t.text_dim, Rgb::WHITE, s.on);
            if s.focus {
                track.shadow.push(css_shadow(0., 0., 0., FIELD_RING, t.accent_tint));
            }
            (PARAM_SWITCH_H - PARAM_KNOB) / 2. - BORDER + PARAM_KNOB * s.on
        }
    };
    if s.disabled {
        track.opacity = if kind == SwitchKind::Param { DISABLED_SWITCH } else { DISABLED };
    }
    (track, knob, x)
}

pub fn draw_switch(t: &Theme, kind: SwitchKind, s: Status) -> Div {
    let (track, knob, x) = switch_look(t, kind, s);
    let top = (track.h.unwrap_or(0.) - 2. * track.edge_w - knob.h.unwrap_or(0.)) / 2.;
    track.apply(div()).relative().flex_none().child(knob.apply(div()).absolute().top(px(top)).left(px(x)))
}

/// A bare switch, `role="switch"`.
#[derive(IntoElement)]
pub struct Switch {
    ctl: Ctl,
    kind: SwitchKind,
}

impl Switch {
    pub fn new(id: impl Into<ElementId>, on: bool) -> Self {
        Switch { ctl: Ctl::new(id), kind: SwitchKind::Float }.selected(on)
    }
    pub fn kind(mut self, k: SwitchKind) -> Self {
        self.kind = k;
        self
    }
}

impl Control for Switch {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for Switch {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let Switch { ctl, kind } = self;
        stateful(ctl.id.clone(), ctl.root().flex_none(), ctl.status, ctl.forced, move |d, s| {
            d.child(draw_switch(&t, kind, s))
        })
    }
}

pub fn row_look(t: &Theme, s: Status) -> Look {
    let mut l = Look::new(t);
    l.pad = Pad::yx(S_1_5, S_1);
    l.radius = R_ROW;
    l.text = FS_12_5;
    l.bg = lerp(Rgb::TRANSPARENT, t.toggle_hover(), s.hot());
    if s.disabled {
        l.opacity = DISABLED;
    }
    l
}

/// `<Toggle v-model label icon :disabled />`: the label, On or Off, and the switch in one row.
#[derive(IntoElement)]
pub struct Toggle {
    ctl: Ctl,
    label: SharedString,
    icon: Option<SharedString>,
    states: (SharedString, SharedString),
}

impl Toggle {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Toggle { ctl: Ctl::new(id), label: label.into(), icon: None, states: ("On".into(), "Off".into()) }.selected(on)
    }
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }
    /// The words for on and off, translated by the caller.
    pub fn states(mut self, on: impl Into<SharedString>, off: impl Into<SharedString>) -> Self {
        self.states = (on.into(), off.into());
        self
    }
}

impl Control for Toggle {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for Toggle {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let Toggle { ctl, label, icon, states } = self;
        let el = ctl.root().w_full().flex().items_center().gap(px(S_2_5));
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let word = if s.on > 0.5 { states.0.clone() } else { states.1.clone() };
            let name = div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(S_2))
                .when_some(icon.clone(), |d, i| d.child(super::icon(&i, S_4, t.text)))
                .child(label.clone());
            let state =
                div().text_size(px(FS_11_5)).line_height(line_normal(FS_11_5)).text_color(t.text_mute).child(word);
            // The row carries the dimming, so the switch inside draws at full strength.
            let knob = Status { disabled: false, ..s };
            row_look(&t, s).apply(d).child(name).child(state).child(draw_switch(&t, SwitchKind::Float, knob))
        })
    }
}

#[cfg(test)]
#[path = "toggle_tests.rs"]
mod tests;
