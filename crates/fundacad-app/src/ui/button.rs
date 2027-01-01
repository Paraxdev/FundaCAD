//! FC1 _layout.scss `button`, _modals.scss `.btn` and `.btn-primary` (with the _glass.scss finish), _float.scss
//! `.pop-wide` and `.pop-wide.ghost` under the _glass.scss finish, and `.ctx-item.danger`'s colours on the `.btn` box.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Rgb, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Variant {
    /// The bare `button`.
    #[default]
    Plain,
    /// `.btn`.
    Secondary,
    /// `.btn-primary`.
    Primary,
    /// `.pop-wide.ghost`.
    Ghost,
    /// `.btn` in the error colour, as `.ctx-item.danger` paints it.
    Danger,
    /// `.pop-wide` under the glass finish: a white wash that takes an accent edge on
    /// hover, and the accent mixed into the panel while `.active`.
    Accent,
    /// `.sc-reset`: bare underlined text that brightens on hover.
    Link,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    /// `padding: var(--s-3) var(--s-4)`, about 33px tall.
    #[default]
    Default,
    /// `.pref-card .btn`, 30px tall at 13px.
    Pref,
    /// As tall as the text field it stands beside.
    Row,
    /// The foot of a docked panel, room for a second line.
    Foot,
}

/// The _glass.scss finish on `.btn`: a squircle with a top sheen.
fn glass_box(t: &Theme, l: &mut Look) {
    l.radius = R_LG;
    l.squircle = true;
    let mut sheen = css_shadow(0., 1., 0., 0., t.wash(0.08));
    sheen.inset = true;
    l.shadow = vec![sheen];
}

pub fn look(t: &Theme, v: Variant, size: Size, s: Status) -> Look {
    let hot = s.hot();
    let mut l = Look::new(t);
    l.edge_w = BORDER;
    l.radius = R_LG;
    l.text = FS_12;
    l.weight = W_500;
    l.pad = Pad::yx(S_3, S_4);
    if size == Size::Pref {
        l.pad = Pad::yx(0., S_4);
        l.h = Some(t.hit(PREF_CONTROL));
        l.text = FS_13;
    }
    if let Size::Row | Size::Foot = size {
        l.pad = Pad::yx(0., S_2 + 2.);
        l.h = Some(crate::ui::compact::press(if size == Size::Row { 32. } else { 40. }));
    }
    match v {
        Variant::Plain => {
            l.bg = lerp(t.panel_2, t.raised, hot);
            l.edge = lerp(t.line_strong, t.edge_hover(), hot);
            if s.on > 0. {
                l.bg = lerp(l.bg, t.accent_tint, s.on);
                l.edge = lerp(l.edge, t.accent, s.on);
                l.fg = lerp(l.fg, t.accent_hot, s.on);
            }
        }
        Variant::Secondary => {
            glass_box(t, &mut l);
            l.bg = lerp(t.kbd_bg(), t.kbd_line(), hot);
            l.edge = lerp(t.kbd_line(), t.accent_mix(0.45), hot);
        }
        Variant::Primary => {
            glass_box(t, &mut l);
            l.bg = lerp(t.accent, t.accent_hot, hot);
            l.edge = l.bg;
            l.fg = t.on_accent;
            l.weight = W_600;
            let mut sheen = css_shadow(0., 1., 0., 0., Rgb::WHITE.alpha(0.28));
            sheen.inset = true;
            l.shadow = vec![sheen, css_shadow(0., 8., 22., -10., t.accent_glow())];
        }
        Variant::Ghost | Variant::Accent => {
            l.radius = R_LG;
            l.squircle = true;
            let (bg, edge) = if v == Variant::Ghost {
                (Rgb::TRANSPARENT, t.float_line())
            } else {
                let mut sheen = css_shadow(0., 1., 0., 0., t.float_line().alpha(0.08));
                sheen.inset = true;
                l.shadow = vec![sheen];
                (t.kbd_bg(), t.kbd_line())
            };
            l.bg = if v == Variant::Ghost { bg } else { lerp(bg, t.kbd_line(), hot) };
            l.edge = lerp(edge, t.accent_mix(0.45), hot);
            if v == Variant::Accent {
                l.bg = lerp(l.bg, t.accent.mix(0.2, t.panel), s.on);
            }
        }
        Variant::Link => {
            l.edge_w = 0.;
            l.pad = Pad::ZERO;
            l.h = None;
            l.text = FS_12;
            l.weight = W_REGULAR;
            l.fg = lerp(t.text_dim, t.text, hot);
        }
        Variant::Danger => {
            glass_box(t, &mut l);
            l.bg = lerp(t.kbd_bg(), t.error_tint, hot);
            l.edge = lerp(t.kbd_line(), t.error.alpha(0.45), hot);
            l.fg = lerp(t.error, t.error.mix(0.7, t.text), hot);
        }
    }
    if size == Size::Row {
        l.radius = R_MD;
    }
    if let Size::Row | Size::Foot = size {
        l.squircle = true;
    }
    if s.disabled {
        l.opacity = DISABLED;
    }
    // _glass.scss `.btn:focus-visible` and `.pop-wide:focus-visible` replace the sheen and glow with the ring.
    if s.focus && v != Variant::Plain {
        l.shadow.clear();
    }
    // `.btn-sm:active` and `.btn-md:active`, a link is not a `.btn`.
    if v != Variant::Link {
        l = l.press(0.97, s);
    }
    l.focus_ring(t, s.focus)
}

/// A text button, `<button class="btn btn-primary">`.
#[derive(IntoElement)]
pub struct Button {
    ctl: Ctl,
    label: SharedString,
    sub: Option<SharedString>,
    variant: Variant,
    size: Size,
    icon: Option<SharedString>,
    trail: Option<SharedString>,
    full: bool,
    tab_stop: Option<isize>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Button {
            ctl: Ctl::new(id),
            label: label.into(),
            sub: None,
            variant: Variant::Plain,
            size: Size::Default,
            icon: None,
            trail: None,
            full: false,
            tab_stop: None,
        }
    }
    pub fn variant(mut self, v: Variant) -> Self {
        self.variant = v;
        self
    }
    /// A small second line under the label.
    pub fn sub(mut self, words: impl Into<SharedString>) -> Self {
        self.sub = Some(words.into());
        self
    }
    /// Takes part in the Tab order.
    pub fn tab_stop(mut self) -> Self {
        self.tab_stop = Some(0);
        self
    }
    /// As `tab_stop`, after everything else in the window.
    pub fn tab_last(mut self) -> Self {
        self.tab_stop = Some(1);
        self
    }
    pub fn primary(self) -> Self {
        self.variant(Variant::Primary)
    }
    pub fn size(mut self, s: Size) -> Self {
        self.size = s;
        self
    }
    /// A leading icon, as `.pop-wide` lays one out with `gap: var(--s-2)`.
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }
    /// A muted fact at the far end of a row, the label at its start.
    pub fn trail(mut self, words: impl Into<SharedString>) -> Self {
        self.trail = Some(words.into());
        self
    }
    /// `width: 100%`, `.pop-wide`.
    pub fn full_width(mut self) -> Self {
        self.full = true;
        self
    }
}

impl Control for Button {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for Button {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let mut el = self.ctl.stop(window, cx).flex().flex_none().items_center().justify_center().gap(px(S_2));
        if self.full {
            el = el.w_full().min_w_0();
        }
        if let Some(at) = self.tab_stop.filter(|_| !self.ctl.status.disabled) {
            let ring = look(&t, self.variant, self.size, Status::FOCUS).shadow;
            el = el.tab_index(at).focus_visible(move |s| s.shadow(ring));
        }
        let Button { ctl, label, sub, variant, size, icon, trail, .. } = self;
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let l = look(&t, variant, size, s);
            let d = l.apply(d).when(variant == Variant::Link, |d| d.underline());
            d.when_some(icon.clone(), |d, i| d.child(super::icon(&i, S_4, l.fg))).map(|d| match &sub {
                Some(sub) => d.child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .line_height(relative(1.2))
                        .child(div().truncate().child(label.clone()))
                        .child(div().truncate().text_size(px(FS_11)).font_weight(W_REGULAR).child(sub.clone())),
                ),
                None if label.is_empty() => d,
                None if trail.is_some() => d.child(div().flex_1().min_w_0().truncate().child(label.clone())).children(
                    trail
                        .clone()
                        .filter(|w| !w.is_empty())
                        .map(|w| div().flex_none().text_size(px(FS_11)).opacity(0.72).child(w)),
                ),
                None => d.child(label.clone()),
            })
        })
    }
}

#[cfg(test)]
#[path = "button_tests.rs"]
mod tests;
