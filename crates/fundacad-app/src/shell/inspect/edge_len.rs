//! The keys that type a selected edge's size.

use gpui::*;

use super::super::tool_card::typed_elsewhere;
use crate::viewport::Viewport;

pub(super) fn install_keys(viewport: &Entity<Viewport>, cx: &mut App) {
    let v = viewport.clone();
    cx.intercept_keystrokes(move |e, window, cx| {
        let k = &e.keystroke;
        let m = k.modifiers;
        if m.control || m.alt || m.platform || m.function || typed_elsewhere(&window.context_stack()) {
            return;
        }
        let text = k.key_char.as_deref().or((k.key.chars().count() == 1).then_some(k.key.as_str()));
        if v.update(cx, |v, cx| v.len_key(&k.key, text, cx)) {
            cx.stop_propagation();
        }
    })
    .detach();
}
