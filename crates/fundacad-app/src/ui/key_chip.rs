//! FC1 components/ui/KeyChip.vue, `.key-chip` and `.key-chip kbd` in _float.scss with the _glass.scss finish, and
//! _prefs.scss `.sc-row kbd` and `.sc-key` of the shortcuts page.

use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Theme};

/// One `<kbd>`.
pub fn kbd_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.pad = Pad::yx(0., S_1);
    l.text = FS_10;
    l.weight = W_600;
    l.fg = t.text_dim;
    l.bg = t.kbd_bg();
    l.edge = t.kbd_line();
    l.edge_w = BORDER;
    l.radius = R_ROW;
    l.squircle = true;
    l
}

/// KeyChip.vue's `parts`: the combo split on spaces and pluses.
pub fn parts(keys: &str) -> Vec<SharedString> {
    keys.split(|c: char| c.is_whitespace() || c == '+')
        .filter(|p| !p.is_empty())
        .map(|p| p.to_string().into())
        .collect()
}

pub fn kbd(t: &Theme, key: impl Into<SharedString>) -> Div {
    kbd_look(t).apply(div()).font_family(MONO_FONT).line_height(px(LH_KBD)).child(key.into())
}

/// `<KeyChip keys="Ctrl+K" />`.
/// `.sc-row kbd, .sc-key { min-width: 64px }` and `.sc-key { height: 26px }`.
pub const SC_KEY_MIN_W: f32 = 64.;
pub const SC_KEY_H: f32 = 26.;

/// `.sc-row kbd`, a fixed shortcut, and the frame `.sc-key` shares.
pub fn sc_kbd_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.min_w = Some(SC_KEY_MIN_W);
    l.pad = Pad::yx(S_0, S_2);
    l.edge_w = BORDER;
    l.edge = t.line_strong;
    l.radius = R_SM;
    l.squircle = true;
    l.bg = t.bg;
    l.fg = t.accent_hot;
    l.text = FS_12;
    l
}

/// `.sc-key`, a shortcut to press and rebind: `.unset` mutes it, on is `.capturing`.
pub fn sc_key_look(t: &Theme, unset: bool, s: Status) -> Look {
    let mut l = sc_kbd_look(t);
    l.h = Some(t.hit(SC_KEY_H));
    l.pad = Pad::yx(0., S_2);
    l.edge = lerp(lerp(t.line_strong, t.accent, s.hot()), t.accent, s.on);
    l.bg = lerp(t.bg, t.accent_tint, s.on);
    if unset && s.on < 0.5 {
        l.fg = t.text_mute;
    }
    l.focus_ring(t, s.focus)
}

/// `.sc-row kbd`, its bottom edge twice as thick.
pub fn sc_kbd(t: &Theme, key: impl Into<SharedString>) -> Div {
    sc_kbd_look(t).apply(div()).border_b(px(BAR)).flex().justify_center().child(key.into())
}

/// `<button class="sc-key">`: selected while it waits for its new key.
#[derive(IntoElement)]
pub struct ScKey {
    ctl: Ctl,
    shown: SharedString,
    unset: bool,
    tip: SharedString,
}

impl ScKey {
    pub fn new(id: impl Into<ElementId>, shown: impl Into<SharedString>, tip: impl Into<SharedString>) -> Self {
        ScKey { ctl: Ctl::new(id), shown: shown.into(), unset: false, tip: tip.into() }
    }
    pub fn unset(mut self, unset: bool) -> Self {
        self.unset = unset;
        self
    }
}

impl Control for ScKey {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for ScKey {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let ScKey { mut ctl, shown, unset, tip } = self;
        let el = ctl.stop(window, cx).flex().items_center().justify_center().tooltip(super::tooltip::text(tip));
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            sc_key_look(&t, unset, s).apply(d).border_b(px(BAR)).child(shown.clone())
        })
    }
}

#[derive(IntoElement)]
pub struct KeyChip(SharedString);

impl KeyChip {
    pub fn new(keys: impl Into<SharedString>) -> Self {
        KeyChip(keys.into())
    }
}

impl RenderOnce for KeyChip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        div().flex().flex_none().gap(px(S_0)).children(parts(&self.0).into_iter().map(|k| kbd(&t, k)))
    }
}

#[cfg(test)]
#[path = "key_chip_tests.rs"]
mod tests;
