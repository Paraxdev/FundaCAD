//! FC1 components/ui/RailButton.vue: `.rail-btn`, `.rail-tile`, `.rail-pill`, `.rail-label` and `.rail-sub` in
//! _float.scss with the _glass.scss finish.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::key_chip::KeyChip;
use super::look::*;
use super::tokens::*;
use crate::motion::layer;
use crate::theme::{ActiveTheme, Rgb, Theme};

/// `--glass-inset`, `inset 0 1px 0 rgba(255, 255, 255, 0.1), inset 0 -1px 0 rgba(0, 0, 0, 0.22)`.
pub fn glass_inset() -> Vec<BoxShadow> {
    let mut top = css_shadow(0., 1., 0., 0., Rgb::WHITE.alpha(0.1));
    let mut bottom = css_shadow(0., -1., 0., 0., Rgb::BLACK.alpha(0.22));
    top.inset = true;
    bottom.inset = true;
    vec![top, bottom]
}

/// The lit glass of `.rail-btn.active .rail-tile` and `.icon-btn.active`: the radial accent read at its middle on
/// --float-bg, a 55% accent edge, the inset and an even halo.
pub fn lit(t: &Theme, l: &mut Look, on: f32) {
    l.bg = lerp(l.bg, layer(t.accent_mix(0.26), t.float_bg), on);
    l.edge = lerp(l.edge, t.accent_mix(0.55), on);
    l.fg = lerp(l.fg, t.accent_hot, on);
    if on > 0. {
        l.shadow.extend([
            css_shadow(0., 0., 0., 1., t.accent_mix(0.18 * on)),
            css_shadow(0., 0., 16., 1., t.accent_glow().alpha(0.35 * on)),
        ]);
    }
}

pub fn tile_look(t: &Theme, s: Status) -> Look {
    let mut l = Look::new(t);
    l.w = Some(RAIL_TILE);
    l.h = Some(RAIL_TILE);
    l.radius = FLOAT_TILE_RADIUS;
    l.squircle = true;
    l.edge_w = BORDER;
    l.edge = t.float_line();
    l.bg = lerp(t.float_bg, layer(t.wash_hover(), t.float_bg), s.hot());
    l.shadow = glass_inset();
    l.shadow.extend(t.float_shadow.iter().cloned());
    lit(t, &mut l, s.on);
    if s.disabled {
        l.opacity = DISABLED;
    }
    l.focus_ring(t, s.focus)
}

pub fn pill_look(t: &Theme, s: Status) -> Look {
    let mut l = Look::new(t);
    l.min_h = Some(RAIL_PILL_MIN_H);
    l.pad = Pad::yx(RAIL_PILL_PAD.0, RAIL_PILL_PAD.1);
    l.radius = R_6;
    l.squircle = true;
    l.bg = t.float_bg;
    l.edge_w = BORDER;
    l.edge = lerp(t.float_line(), t.pill_hover_line(), s.hot());
    l.shadow = glass_inset();
    l.shadow.extend(t.float_shadow.iter().cloned());
    l.text = FS_12_5;
    l.weight = W_600;
    l.fg = lerp(t.text, t.accent_hot, s.on);
    if s.disabled {
        l.opacity = DISABLED;
    }
    l
}

trait RailColors {
    fn wash_hover(&self) -> Rgb;
    fn pill_hover_line(&self) -> Rgb;
}

impl RailColors for Theme {
    /// The hover sheen `linear-gradient(180deg, rgba(255,255,255,.14), rgba(255,255,255,.02) 62%)`, at its mean.
    fn wash_hover(&self) -> Rgb {
        self.glass_sheen().alpha(0.08)
    }
    /// `.rail-btn:hover .rail-pill`, `rgba(255, 255, 255, 0.16)`.
    fn pill_hover_line(&self) -> Rgb {
        self.float_line().alpha(0.16)
    }
}

/// `<RailButton icon label sub keys :active :menu :disabled :labelled />`.
#[derive(IntoElement)]
pub struct RailButton {
    ctl: Ctl,
    icon: SharedString,
    label: SharedString,
    sub: Option<SharedString>,
    keys: Option<SharedString>,
    labelled: bool,
}

impl RailButton {
    pub fn new(id: impl Into<ElementId>, icon: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        RailButton { ctl: Ctl::new(id), icon: icon.into(), label: label.into(), sub: None, keys: None, labelled: true }
    }
    pub fn sub(mut self, s: impl Into<SharedString>) -> Self {
        self.sub = Some(s.into());
        self
    }
    pub fn keys(mut self, k: impl Into<SharedString>) -> Self {
        self.keys = Some(k.into());
        self
    }
    pub fn labelled(mut self, v: bool) -> Self {
        self.labelled = v;
        self
    }
}

impl Control for RailButton {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for RailButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let RailButton { ctl, icon, label, sub, keys, labelled } = self;
        let el = ctl.root().flex().items_center().gap(px(S_1_5));
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let tl = tile_look(&t, s);
            let tile = tl
                .apply(div())
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .child(super::icon(&icon, RAIL_ICON, tl.fg))
                .child(super::frost(FLOAT_TILE_RADIUS, BORDER));
            let d = d.child(tile);
            if !labelled {
                return d;
            }
            let pl = pill_look(&t, s);
            let line = div()
                .flex()
                .items_center()
                .gap(px(S_1_5))
                .whitespace_nowrap()
                .child(div().line_height(px((FS_12_5 * LH_1_25).round())).child(label.clone()))
                .when_some(keys.clone(), |d, k| d.child(KeyChip::new(k)));
            let pill = pl.apply(div()).relative().flex().flex_col().justify_center().child(line).when_some(
                sub.clone(),
                |d, s| {
                    d.child(
                        div()
                            .text_size(px(FS_10_5))
                            .line_height(px((FS_10_5 * LH_1_2).round()))
                            .font_weight(W_REGULAR)
                            .text_color(t.text_mute)
                            .whitespace_nowrap()
                            .child(s),
                    )
                },
            );
            d.child(pill.child(super::frost(R_6, BORDER)))
        })
    }
}

#[cfg(test)]
#[path = "rail_button_tests.rs"]
mod tests;
