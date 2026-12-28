//! Section headers and dividers. [`Section::Caption`] is FC1 `.sm-section` in _modals.scss, [`Section::Pop`] is
//! `.pop-section` in _float.scss. [`Divider::Rule`] is `.pop-rule`, [`Divider::Menu`] is `.ctx-sep` in
//! _timeline.scss, [`Divider::Card`] is the `.float-card-foot` top edge.

use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    /// The small upper-case caption over a group of settings.
    #[default]
    Caption,
    /// The bold title of a part of a popover.
    Pop,
}

pub fn look(t: &Theme, kind: Section) -> Look {
    let mut l = Look::new(t);
    match kind {
        Section::Caption => {
            l.text = FS_10_5;
            l.fg = t.text_mute;
            l.pad = Pad(S_3, 0., 0., 0.);
        }
        Section::Pop => {
            l.text = FS_12_5;
            l.weight = W_600;
            l.pad = Pad(S_1, S_1, S_1_5, S_1);
        }
    }
    l
}

/// A section title. `first` drops the caption's top margin, `.sm-section:first-child`.
#[derive(IntoElement)]
pub struct SectionHeader {
    kind: Section,
    text: SharedString,
    first: bool,
}

impl SectionHeader {
    pub fn new(text: impl Into<SharedString>) -> Self {
        SectionHeader { kind: Section::Caption, text: text.into(), first: false }
    }
    pub fn pop(text: impl Into<SharedString>) -> Self {
        SectionHeader { kind: Section::Pop, ..SectionHeader::new(text) }
    }
    pub fn first(mut self) -> Self {
        self.first = true;
        self
    }
}

impl RenderOnce for SectionHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let mut l = look(&t, self.kind);
        if self.first {
            l.pad.0 = 0.;
        }
        let text = if self.kind == Section::Caption { self.text.to_uppercase().into() } else { self.text };
        l.apply(div()).child(text)
    }
}

/// A caption that opens and closes what stands under it.
#[derive(IntoElement)]
pub struct FoldHeader {
    ctl: Ctl,
    text: SharedString,
}

impl FoldHeader {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>, open: bool) -> Self {
        FoldHeader { ctl: Ctl::new(id), text: text.into() }.selected(open)
    }
}

impl Control for FoldHeader {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

pub fn fold_look(t: &Theme, s: Status) -> Look {
    let mut l = look(t, Section::Caption);
    l.pad = Pad::ZERO;
    l.h = Some(t.hit(28.));
    l.radius = R_MD;
    l.squircle = true;
    l.fg = lerp(t.text_mute, t.text, s.hot());
    if s.disabled {
        l.opacity = DISABLED;
    }
    l.focus_ring(t, s.focus)
}

impl RenderOnce for FoldHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let FoldHeader { mut ctl, text } = self;
        let caret = if ctl.status.on > 0.5 { "caretDown" } else { "caretRight" };
        let text: SharedString = text.to_uppercase().into();
        let el = ctl.stop(window, cx).w_full().flex().items_center().justify_between().gap(px(S_2));
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let l = fold_look(&t, s);
            l.apply(d).child(div().min_w_0().truncate().child(text.clone())).child(super::icon(caret, 12., l.fg))
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Divider {
    #[default]
    Rule,
    Menu,
    Card,
}

/// The hairline's colour and its vertical and side margins.
pub fn divider_look(t: &Theme, kind: Divider) -> (crate::theme::Rgb, f32, f32) {
    match kind {
        Divider::Rule => (t.float_line(), S_2_5, 0.),
        Divider::Menu => (t.line, S_1, S_2),
        Divider::Card => (t.float_line(), 0., 0.),
    }
}

pub fn divider(t: &Theme, kind: Divider) -> Div {
    let (c, y, x) = divider_look(t, kind);
    div().flex_none().h(px(BORDER)).my(px(y)).mx(px(x)).bg(c)
}
