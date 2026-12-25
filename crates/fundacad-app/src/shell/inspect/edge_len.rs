//! The keys that type a selected edge's size, and the row of the Measure card that opens the same box.

use gpui::*;

use super::super::tool_card::typed_elsewhere;
use super::{line, rows, washed};
use crate::i18n;
use crate::inspect::Row;
use crate::shell::Shell;
use crate::theme::{Theme, R_SM, S_1, S_2};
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

impl Shell {
    /// Measure's rows, an edge's own size opens the box that changes it.
    pub(super) fn measured(&self, t: &Theme, shown: &[Row], cx: &mut Context<Self>) -> Div {
        let Some((pick, name)) = self.viewport.read(cx).len_measured() else { return rows(t, shown) };
        div().flex().flex_col().gap(px(S_1)).children(shown.iter().map(|row| {
            if row.0 != name {
                return rows(t, std::slice::from_ref(row)).into_any_element();
            }
            let pick = pick.clone();
            let field = div()
                .id("measure:size")
                .debug_selector(|| "measure:size".into())
                .px(px(S_2))
                .mx(px(-S_2))
                .rounded(px(R_SM))
                .squircle()
                .cursor_pointer()
                .child(line(t, row.0.clone(), row.1.clone()))
                .tooltip(crate::ui::tooltip::text(i18n::t("viewport.edgeLen.edit")));
            washed(field, t, "measure:size", t.field_bg)
                .on_click(
                    cx.listener(move |this, _, _, cx| this.viewport.update(cx, |v, cx| v.len_edit(pick.clone(), cx))),
                )
                .into_any_element()
        }))
    }
}
