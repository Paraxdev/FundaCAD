//! FC1 components/ui/KeyChip.vue, `.key-chip` and `.key-chip kbd` in _float.scss with the _glass.scss finish.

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
    l.radius = R_6;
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
