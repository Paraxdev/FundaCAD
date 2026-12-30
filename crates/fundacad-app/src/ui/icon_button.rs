//! FC1 components/ui/IconButton.vue, `.icon-btn` and `.icon-btn-badge` in _float.scss with the _glass.scss finish,
//! and `.float-card-close` / `.float-card-more` as the `card` size.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Rgb, Theme};

/// The icon sizes when none is given, in the 40px button and in the 28px one of a card.
pub const ICON: f32 = 26.;
pub const CARD_ICON: f32 = 20.;

pub fn look(t: &Theme, card: bool, s: Status) -> Look {
    let hot = s.hot();
    let mut l = Look::new(t);
    l.squircle = true;
    if card {
        l.w = Some(CARD_BTN);
        l.h = Some(CARD_BTN);
        l.radius = FLOAT_TILE_RADIUS;
        l.fg = lerp(t.text_mute, t.text, hot);
        l.bg = lerp(Rgb::TRANSPARENT, t.raised, hot);
    } else {
        l.w = Some(ICON_BTN);
        l.h = Some(ICON_BTN);
        l.radius = inner_radius(FLOAT_RADIUS, GROUP_PAD + BORDER);
        l.fg = lerp(t.text_dim, t.text, hot);
        l.bg = lerp(Rgb::TRANSPARENT, t.raised, hot);
        if s.on > 0. && !s.disabled {
            let lit = t.accent_mix(0.26).over_float(t);
            l.bg = lerp(l.bg, lit, s.on);
            l.fg = lerp(l.fg, t.accent_hot, s.on);
            l.shadow = glass_inset();
            l.shadow.extend([
                css_shadow(0., 0., 0., 1., t.accent_mix(0.18)),
                css_shadow(0., 0., 16., 1., t.accent_glow().alpha(0.35 * s.on)),
            ]);
        }
    }
    if s.disabled {
        l.bg = Rgb::TRANSPARENT;
        l.fg = if card { t.text_mute } else { t.text_dim };
        l.opacity = if card { DISABLED } else { DISABLED_ICON };
    }
    // `.icon-btn:active`, `.float-card-close:active` and `.float-card-more:active`.
    l.press(0.94, s).focus_ring(t, s.focus)
}

trait OverFloat {
    fn over_float(self, t: &Theme) -> Rgb;
}

impl OverFloat for Rgb {
    /// The radial accent of `.icon-btn.active`, taken at its middle, laid on --float-bg.
    fn over_float(self, t: &Theme) -> Rgb {
        crate::motion::layer(self, t.float_bg)
    }
}

/// `<IconButton icon title :active :badge :disabled />`.
#[derive(IntoElement)]
pub struct IconButton {
    ctl: Ctl,
    icon: SharedString,
    title: Option<SharedString>,
    size: Option<f32>,
    badge: Option<SharedString>,
    card: bool,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: impl Into<SharedString>) -> Self {
        IconButton { ctl: Ctl::new(id), icon: icon.into(), title: None, size: None, badge: None, card: false }
    }
    pub fn title(mut self, t: impl Into<SharedString>) -> Self {
        self.title = Some(t.into());
        self
    }
    pub fn size(mut self, s: f32) -> Self {
        self.size = Some(s);
        self
    }
    pub fn badge(mut self, b: impl Into<SharedString>) -> Self {
        self.badge = Some(b.into()).filter(|b: &SharedString| !b.is_empty());
        self
    }
    /// The 28px close and more buttons of a `.float-card-head`.
    pub fn card(mut self) -> Self {
        self.card = true;
        self
    }
}

impl Control for IconButton {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

/// `.icon-btn-badge`, the count in the top right corner.
pub fn badge(t: &Theme, text: SharedString) -> Div {
    div()
        .absolute()
        .top(px(BADGE_INSET))
        .right(px(BADGE_INSET))
        .min_w(px(LH_BADGE))
        .h(px(LH_BADGE))
        .px(px(BADGE_INSET))
        .flex()
        .justify_center()
        .rounded(px(R_PILL))
        .bg(t.error)
        .text_color(Rgb::WHITE)
        .text_size(px(FS_9))
        .line_height(px(LH_BADGE))
        .font_weight(W_700)
        .child(text)
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let IconButton { mut ctl, icon, title, size, badge: count, card } = self;
        let size = size.unwrap_or(if card { CARD_ICON } else { ICON });
        let mut el = ctl.stop(window, cx).relative().flex().items_center().justify_center();
        if let Some(tip) = title {
            el = el.tooltip(super::tooltip::text(tip));
        }
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let l = look(&t, card, s);
            l.apply(d).child(super::icon(&icon, size, l.fg)).when_some(count.clone(), |d, c| d.child(badge(&t, c)))
        })
    }
}

#[cfg(test)]
#[path = "icon_button_tests.rs"]
mod tests;
