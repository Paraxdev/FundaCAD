//! Search and named folders for the History card.

use std::collections::HashSet;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};

use super::Shell;
use crate::i18n;
use crate::motion::{hover_wash, Wash};
use crate::theme::{Theme, FS_BODY, FS_SMALL, R_LG, S_1, S_2, W_SEMIBOLD};
use crate::timeline::{groups, rows::Rows};
use crate::ui::{compact, icon, icon_button, text, tooltip};

#[derive(Default)]
pub(super) struct Tools {
    editor: Option<Editor>,
    pub folded: HashSet<String>,
}

struct Editor {
    input: Entity<InputState>,
    text: String,
    /// Folder picks are independent of the rows Delete acts on.
    picks: Option<Rows>,
    _events: Subscription,
}

impl Tools {
    pub fn picks(&self) -> Option<&Rows> {
        self.editor.as_ref()?.picks.as_ref()
    }

    pub fn query(&self) -> &str {
        self.editor.as_ref().filter(|e| e.picks.is_none()).map_or("", |e| e.text.trim())
    }

    pub fn pick(&mut self, order: &[String], id: &str, shift: bool) {
        if let Some(picks) = self.editor.as_mut().and_then(|e| e.picks.as_mut()) {
            *picks = picks.click(order, id, !shift, shift);
        }
    }

    pub fn sync(&mut self, ids: &[String]) {
        self.folded.retain(|id| ids.contains(id));
        if let Some(picks) = self.editor.as_mut().and_then(|e| e.picks.as_mut()) {
            picks.keep(ids);
        }
    }

    pub fn close(&mut self) {
        self.editor = None;
    }
}

impl Shell {
    pub(super) fn history_buttons(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let tools = &self.timeline.tools;
        let grouping = tools.picks().is_some();
        let searching = tools.editor.is_some() && !grouping;
        div()
            .flex()
            .flex_1()
            .justify_end()
            .child(
                icon_button(
                    t,
                    "history-search",
                    "search",
                    24.,
                    14.,
                    if searching { t.accent_hot } else { t.text_mute },
                )
                .tooltip(tooltip::text(i18n::t("history.search")))
                .debug_selector(|| "history-search".into())
                .on_click(cx.listener(move |s, _, w, cx| {
                    if searching {
                        s.close_history_tools(w, cx);
                    } else {
                        s.history_input(None, String::new(), w, cx);
                    }
                })),
            )
            .child(
                icon_button(t, "history-group", "open", 24., 15., if grouping { t.accent_hot } else { t.text_mute })
                    .tooltip(tooltip::text(i18n::t("history.groups.create")))
                    .debug_selector(|| "history-group".into())
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if grouping {
                            s.close_history_tools(w, cx);
                        } else {
                            let keys = s.picked_steps(cx);
                            s.history_input(Some(keys), String::new(), w, cx);
                        }
                    })),
            )
    }

    fn history_input(&mut self, keys: Option<Vec<String>>, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.timeline.field.is_some() {
            self.close_field(true, window, cx);
            if self.timeline.field.is_some() {
                return;
            }
        }
        let placeholder = i18n::t(if keys.is_some() { "history.groups.name" } else { "history.search" });
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).default_value(name.clone()));
        let events = cx.subscribe_in(&input, window, |s, input, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                if let Some(editor) = s.timeline.tools.editor.as_mut() {
                    editor.text = input.read(cx).value().to_string();
                    if editor.picks.is_none() {
                        s.timeline.list.scroll_to_item(0);
                    }
                    cx.notify();
                }
            }
            InputEvent::PressEnter { .. } => s.confirm_history_tools(window, cx),
            _ => {}
        });
        let picks = keys.map(|keys| Rows { anchor: keys.first().cloned(), keys });
        input.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        self.timeline.tools.editor = Some(Editor { input, text: name, picks, _events: events });
        self.timeline.menu = None;
        cx.notify();
    }

    fn close_history_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.timeline.tools.close();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn confirm_history_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.timeline.tools.editor else { return };
        let Some(picks) = &editor.picks else {
            window.focus(&self.focus, cx);
            return;
        };
        let name = editor.input.read(cx).value().trim().to_owned();
        if name.is_empty() || !groups::adjacent(&self.timeline.doc, &picks.keys) {
            return;
        }
        let ids = picks.keys.clone();
        let selected = ids.clone();
        let visible = self.shown_rows(&self.selection_seeds(cx).all());
        if ids.iter().any(|id| !visible.contains(id)) {
            return;
        }
        if self.timeline_edit(None, move |doc| groups::assign(doc, &ids, &name), cx) {
            self.timeline.tools.folded.retain(|id| !selected.contains(id));
            self.close_history_tools(window, cx);
        }
    }

    pub(super) fn history_editor(&self, t: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let editor = self.timeline.tools.editor.as_ref()?;
        let grouping = editor.picks.is_some();
        let ready = editor.picks.as_ref().is_some_and(|p| {
            let visible = self.shown_rows(&self.selection_seeds(cx).all());
            p.keys.iter().all(|id| visible.contains(id)) && groups::adjacent(&self.timeline.doc, &p.keys)
        });
        let confirm = ready && !editor.text.trim().is_empty();
        let field = div()
            .debug_selector(|| "history-query".into())
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .h(px(compact::press(26.)))
            .px(px(S_2))
            .rounded(px(R_LG))
            .squircle()
            .bg(t.field_bg)
            .capture_key_down(cx.listener(|s, ev: &KeyDownEvent, w, cx| {
                if ev.keystroke.key == "escape" {
                    s.close_history_tools(w, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                Input::new(&editor.input)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .text_size(px(FS_BODY))
                    .p_0(),
            );
        let bar = div()
            .flex()
            .items_center()
            .gap(px(S_1))
            .child(field)
            .when(grouping, |d| {
                d.child(
                    icon_button(
                        t,
                        "history-group-save",
                        "check",
                        26.,
                        14.,
                        if confirm { t.accent_hot } else { t.text_mute },
                    )
                    .debug_selector(|| "history-group-save".into())
                    .tooltip(tooltip::text(i18n::t("history.groups.save")))
                    .when(!confirm, |b| b.opacity(0.45))
                    .on_click(cx.listener(|s, _, w, cx| s.confirm_history_tools(w, cx))),
                )
            })
            .child(
                icon_button(t, "history-tools-close", "close", 26., 14., t.text_mute)
                    .debug_selector(|| "history-tools-close".into())
                    .tooltip(tooltip::text(i18n::t("history.cancel")))
                    .on_click(cx.listener(|s, _, w, cx| s.close_history_tools(w, cx))),
            );
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(S_1))
                .px(px(S_2))
                .pb(px(S_2))
                .child(bar)
                .when(grouping && !ready, |d| {
                    d.child(text(t, FS_SMALL).text_color(t.text_mute).child(i18n::t("history.groups.adjacent")))
                }),
        )
    }

    pub(super) fn history_folder(&self, t: &Theme, i: usize, group: groups::Header, cx: &mut Context<Self>) -> Div {
        let key = group.members[0].clone();
        let title = group.title;
        let members = group.members;
        let remove = members.clone();
        let count = members.len();
        let caret = if group.collapsed { "caretRight" } else { "caretDown" };
        let label = text(t, FS_BODY)
            .id(("history-folder", i))
            .role(if group.filtered { Role::Label } else { Role::Button })
            .aria_label(title.clone())
            .tooltip(tooltip::text(title.clone()))
            .debug_selector(|| format!("history-folder-{key}"))
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .gap(px(S_1))
            .pl(px(S_1))
            .rounded(px(R_LG))
            .squircle()
            .when(!group.filtered, |d| {
                d.on_click(cx.listener(move |s, _, _, cx| {
                    if !s.timeline.tools.folded.remove(&key) {
                        s.timeline.tools.folded.insert(key.clone());
                    }
                    cx.notify();
                }))
            })
            .child(icon(caret, 12., t.text_mute))
            .child(icon("open", 16., t.text_dim))
            .child(crate::ui::row_label(text(t, FS_BODY).font_weight(W_SEMIBOLD), crate::ui::row_text(title.clone())))
            .child(text(t, FS_SMALL).text_color(t.text_mute).child(count.to_string()));
        let label = if group.filtered {
            label.into_any_element()
        } else {
            hover_wash(("history-folder-wash", i), label, Wash::bg(t.raised)).into_any_element()
        };
        div().flex().flex_none().items_center().h(px(compact::press(34.))).gap(px(S_1)).child(label).when(
            !group.filtered,
            |d| {
                d.child(
                    icon_button(t, ("history-folder-edit", i), "pen", 24., 13., t.text_mute)
                        .debug_selector(|| format!("history-rename-{i}"))
                        .tooltip(tooltip::text(i18n::t("history.groups.rename")))
                        .on_click(
                            cx.listener(move |s, _, w, cx| {
                                s.history_input(Some(members.clone()), title.clone(), w, cx)
                            }),
                        ),
                )
                .child(
                    icon_button(t, ("history-folder-remove", i), "unlink", 24., 13., t.text_mute)
                        .debug_selector(|| format!("history-ungroup-{i}"))
                        .tooltip(tooltip::text(i18n::t("history.groups.remove")))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            let ids = remove.clone();
                            s.timeline_edit(None, move |doc| groups::assign(doc, &ids, ""), cx);
                            cx.notify();
                        })),
                )
            },
        )
    }
}
