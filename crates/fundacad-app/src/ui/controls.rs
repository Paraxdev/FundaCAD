//! The native-looking inputs FC1 leaves to Chrome with `accent-color: var(--accent)`: `.sm-slider` in
//! _modals.scss and the `<input type="checkbox">` of `.sm-inv` and the palette rows, plus FC1 `.pref-seg` in
//! _prefs.scss as the segmented control.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::look::*;
use super::reach::Row;
use super::tokens::*;
use crate::theme::{ActiveTheme, Rgb, Theme};

/// Chrome's range input: a 4px track under a 16px thumb.
pub const SLIDER_TRACK: f32 = 4.;
pub const SLIDER_THUMB: f32 = 16.;
/// Chrome's checkbox size, 13px.
pub const CHECK: f32 = 13.;
pub const CHECK_R: f32 = R_XS;
/// `.pref-seg > button { min-width: 40px }`.
pub const SEG_MIN_W: f32 = 40.;
/// `.ui-segmented-bar`, `padding: 2px; gap: 2px`, the choices sit in one sunken well.
pub const SEG_INSET: f32 = 2.;

/// The filled track, the empty track, and the thumb.
pub fn slider_look(t: &Theme, s: Status) -> (Rgb, Rgb, Look) {
    // Chrome greys a disabled range rather than fading its accent.
    let fill = if s.disabled { t.text_mute } else { lerp(t.accent, t.accent_hot, s.hot().max(s.pressed())) };
    let mut thumb = Look::new(t);
    thumb.w = Some(SLIDER_THUMB);
    thumb.h = Some(SLIDER_THUMB);
    thumb.radius = R_PILL;
    thumb.bg = fill;
    thumb = thumb.focus_ring(t, s.focus);
    (fill, t.raised_2, thumb)
}

/// A `.sm-slider` drawn at `value` from 0 to 1. Dragging is the caller's, it owns the value.
#[derive(IntoElement)]
pub struct Slider {
    ctl: Ctl,
    value: f32,
}

impl Slider {
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self {
        Slider { ctl: Ctl::new(id), value: value.clamp(0., 1.) }
    }
}

impl Control for Slider {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for Slider {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let Slider { ctl, value } = self;
        let el = ctl.root().relative().w_full().h(px(SLIDER_THUMB)).flex().items_center();
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let (fill, empty, thumb) = slider_look(&t, s);
            let track = div()
                .w_full()
                .h(px(SLIDER_TRACK))
                .rounded(px(R_PILL))
                .bg(empty)
                .opacity(thumb.opacity)
                .child(div().h_full().w(relative(value)).rounded(px(R_PILL)).bg(fill));
            let knob =
                div().absolute().top_0().left(relative(value)).ml(px(-SLIDER_THUMB * value)).child(thumb.apply(div()));
            d.child(track).child(knob)
        })
    }
}

pub fn check_look(t: &Theme, s: Status) -> Look {
    let mut l = Look::new(t);
    l.w = Some(CHECK);
    l.h = Some(CHECK);
    l.radius = CHECK_R;
    l.squircle = true;
    l.edge_w = BORDER;
    l.bg = lerp(t.check_off, lerp(t.accent, t.accent_hot, s.hot()), s.on);
    l.edge = lerp(lerp(t.text_mute, t.text_dim, s.hot()), l.bg, s.on);
    l.fg = t.on_accent;
    if s.disabled {
        l.opacity = DISABLED;
    }
    l.focus_ring(t, s.focus)
}

/// A checkbox with its label, `.sm-inv`: `gap: var(--s-2)`, 11px dim text.
#[derive(IntoElement)]
pub struct Checkbox {
    ctl: Ctl,
    label: Option<SharedString>,
}

impl Checkbox {
    pub fn new(id: impl Into<ElementId>, checked: bool) -> Self {
        Checkbox { ctl: Ctl::new(id), label: None }.selected(checked)
    }
    pub fn label(mut self, l: impl Into<SharedString>) -> Self {
        self.label = Some(l.into());
        self
    }
}

impl Control for Checkbox {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let Checkbox { mut ctl, label } = self;
        let el = ctl.stop(window, cx).flex().items_center().gap(px(S_2)).text_size(px(FS_11)).text_color(t.text_dim);
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let l = check_look(&t, s);
            let mark = (s.on > 0.5).then(|| super::icon("check", CHECK - BORDER * 2., l.fg));
            let boxed = l.apply(div()).flex().items_center().justify_center().children(mark);
            d.child(boxed).when_some(label.clone(), |d, l| d.child(l))
        })
    }
}

pub fn seg_look(t: &Theme, s: Status) -> Look {
    let mut l = Look::new(t);
    l.min_w = Some(super::compact::press(SEG_MIN_W));
    l.h = Some(t.hit(PREF_CONTROL) - 2. * (SEG_INSET + BORDER));
    l.radius = inner_radius(R_LG, SEG_INSET);
    l.squircle = true;
    l.pad = Pad::yx(0., S_3);
    l.text = FS_13;
    l.bg = lerp(lerp(Rgb::TRANSPARENT, t.raised, s.hot()), t.accent_tint_2, s.on);
    l.fg = lerp(lerp(t.text_dim, t.text, s.hot()), t.accent_hot, s.on);
    if s.on > 0.5 {
        l.weight = W_600;
    }
    if s.focus {
        l.shadow.push(focus_inset(t));
    }
    if s.disabled {
        l.opacity = DISABLED;
    }
    l
}

type Pick = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// `.pref-seg`, one of a few values in a framed row.
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    options: Vec<(SharedString, SharedString)>,
    icons: Vec<Option<SharedString>>,
    tips: Vec<Option<SharedString>>,
    value: SharedString,
    forced: Vec<Option<Status>>,
    off: Vec<bool>,
    manual: bool,
    fill: bool,
    wraps: bool,
    claim: bool,
    pick: Option<Pick>,
}

impl Segmented {
    pub fn new(id: impl Into<ElementId>, value: impl Into<SharedString>) -> Self {
        Segmented {
            id: id.into(),
            options: vec![],
            icons: vec![],
            tips: vec![],
            value: value.into(),
            forced: vec![],
            off: vec![],
            manual: false,
            fill: false,
            wraps: false,
            claim: false,
            pick: None,
        }
    }
    pub fn option(mut self, value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        self.options.push((value.into(), label.into()));
        self.icons.push(None);
        self.tips.push(None);
        self.forced.push(None);
        self.off.push(false);
        self
    }
    /// Takes the keys at this draw, see [`super::reach`].
    pub fn claim(mut self, v: bool) -> Self {
        self.claim = v;
        self
    }
    /// Goes on in a second row where the segments do not fit beside each other.
    pub fn wraps(mut self) -> Self {
        self.wraps = true;
        self
    }
    /// The segments share the whole width.
    pub fn full_width(mut self) -> Self {
        self.fill = true;
        self
    }
    /// An icon ahead of the last added segment's label.
    pub fn icon_last(mut self, name: impl Into<SharedString>) -> Self {
        if let Some(i) = self.icons.last_mut() {
            *i = Some(name.into());
        }
        self
    }
    /// What hovering the last added segment says.
    pub fn tip_last(mut self, tip: impl Into<SharedString>) -> Self {
        if let Some(t) = self.tips.last_mut() {
            *t = Some(tip.into());
        }
        self
    }
    /// The last added segment as `:disabled`.
    pub fn disable_last(mut self, v: bool) -> Self {
        if let Some(o) = self.off.last_mut() {
            *o = v;
        }
        self
    }
    /// Every segment as `:disabled`.
    pub fn disabled(mut self, v: bool) -> Self {
        self.off.iter_mut().for_each(|o| *o = v);
        self
    }
    /// The arrows only move the focus and Space or Enter picks, for a choice that opens something.
    pub fn manual(mut self) -> Self {
        self.manual = true;
        self
    }
    /// Draws the last added segment in a fixed state, for the gallery.
    pub fn force_last(mut self, s: Status) -> Self {
        if let Some(f) = self.forced.last_mut() {
            *f = Some(s);
        }
        self
    }
    pub fn on_change(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.pick = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let Segmented { id, options, icons, tips, value, forced, off, manual, fill, wraps, claim, pick } = self;
        let values: Vec<SharedString> = options.iter().map(|(v, _)| v.clone()).collect();
        let chosen = values.iter().position(|v| *v == value);
        let row = Row::new(&id, chosen, &off, manual, window, cx);
        if let Some(row) = row.as_ref().filter(|_| claim) {
            window.focus(&row.focus, cx);
        }
        let fingers = window.press_reach() > px(0.);
        let (keys, disabled) = (pick.clone(), off.clone());
        let segs = options.into_iter().zip(icons).zip(tips).zip(forced).zip(off).enumerate().map(
            |(i, (((((v, label), icon), tip), f), off))| {
                let mut ctl = Ctl::new(child_id(&id, i));
                ctl.status = ctl.status.with_on(v == value);
                ctl.status.disabled = off;
                ctl.forced = f.map(|s| s.with_on(v == value || s.on > 0.));
                if let Some(p) = pick.clone() {
                    ctl.click = Some(Rc::new(move |_: &ClickEvent, w: &mut Window, cx: &mut App| p(&v, w, cx)));
                }
                ctl.stop = Row::part(row.as_ref(), i);
                let el = ctl.stop(window, cx).flex().items_center().justify_center().gap(px(S_1_5));
                let el = el.when(fill, |d| d.flex_1()).when_some(tip, |d, tip| d.tooltip(super::tooltip::text(tip)));
                let t = t.clone();
                stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
                    let l = seg_look(&t, s);
                    l.apply(d)
                        .when_some(icon.clone(), |d, i| d.child(super::icon(&i, FS_14, l.fg)))
                        .child(label.clone())
                })
            },
        );
        let el = div()
            .flex()
            .flex_none()
            .when(wraps, |d| d.flex_wrap().max_w_full())
            .gap(px(SEG_INSET))
            .when(wraps && fingers, |d| d.gap_y(px(S_1_5)))
            .p(px(SEG_INSET))
            .border(px(BORDER))
            .border_color(t.field_edge)
            .rounded(px(R_LG))
            .squircle()
            .bg(t.field_bg)
            .children(segs.collect::<Vec<_>>());
        match (row, keys) {
            (Some(row), Some(p)) => row.keys(el, disabled, move |i, w, cx| p(&values[i], w, cx)),
            _ => el,
        }
    }
}

#[cfg(test)]
#[path = "controls_tests.rs"]
mod tests;
