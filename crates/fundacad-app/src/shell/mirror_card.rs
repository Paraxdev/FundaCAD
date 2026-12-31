//! FundaCAD 1's MirrorToolPanel and PickList for the sketch Mirror tool: the Objects and Mirror line lists, each with
//! Clear all and a remove button per row, then Mirror and Cancel.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::pick_list::finger;
use super::Shell;
use crate::i18n::{self, tr};
use crate::motion::{hover_bg, hover_wash, pop_in, Transition, Wash};
use crate::theme::{Theme, FLOAT_CHIP_RADIUS, FS_MICRO, FS_SMALL, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::{chip, clear_button, compact, remove_button, text};

impl Shell {
    pub(super) fn mirror_card(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = self.viewport.read(cx).sketch_mirror()?;
        let ready = m.ready();
        let count = tr!("mirror.count", n = m.objects.len(), what = "object");
        let head = div()
            .flex()
            .items_baseline()
            .justify_between()
            .gap(px(S_2))
            .min_w_0()
            .child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).truncate().child(i18n::t("mirror.apply")))
            .child(text(t, FS_MICRO).flex_none().text_color(t.text_dim).child(count));
        let line_rows: Vec<String> = m.line.iter().cloned().collect();
        let objects = self.pick_list(t, false, "sketch.mirror.objects", &m.objects, !m.picking_line, cx);
        let line = self.pick_list(t, true, "sketch.mirror.line", &line_rows, m.picking_line, cx);
        let missing = match (m.objects.is_empty(), m.line.is_none()) {
            (true, true) => Some("both"),
            (true, false) => Some("objects"),
            (false, true) => Some("line"),
            (false, false) => None,
        };
        let waiting = missing.map(|k| SharedString::from(tr!("mirror.waiting", missing = k, what = "line")));
        let actions = div()
            .flex()
            .gap(px(S_2))
            .child(
                button(t, "mirror-apply", Some("mirror"), i18n::t("mirror.apply"), true, waiting)
                    .when(!ready, |d| d.opacity(0.45))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if ready {
                            this.viewport.update(cx, |v, cx| v.sketch_mirror_do(cx, |e| e.mirror_key("enter")));
                        }
                    })),
            )
            .child(button(t, "mirror-cancel", None, i18n::t("common.cancel"), false, None).on_click(cx.listener(
                |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| {
                        v.sketch_mirror_do(cx, |e| {
                            e.mirror_cancel();
                            None
                        })
                    });
                },
            )));
        let hint = text(t, 10.).text_color(t.text_mute).child(i18n::t("mirror.panelHint"));
        let card = chip(t)
            .id("mirror-card")
            .w(px(crate::ui::compact::card_w(super::layout::width(super::layout::Part::Items))))
            .flex_none()
            .p(px(S_3))
            .flex()
            .flex_col()
            .gap(px(S_2))
            .occlude()
            .child(head)
            .child(objects)
            .child(line)
            .when(!crate::ui::compact::on(), |d| d.child(actions))
            .child(hint);
        Some(pop_in("mirror-card-in", card).into_any_element())
    }

    /// FundaCAD 1's PickList: a titled list of picked items, lit while it takes the next picks.
    fn pick_list(
        &self,
        t: &Theme,
        is_line: bool,
        label: &str,
        rows: &[String],
        active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = if is_line { "line" } else { "objects" };
        let empty = match (active, is_line) {
            (true, false) => i18n::t("ui.pickList.clickToAdd"),
            (true, true) => i18n::t("mirror.clickToSet"),
            (false, _) => i18n::t("mirror.nothingPicked"),
        };
        let has = !rows.is_empty();
        let clear = text(t, FS_MICRO)
            .id(ElementId::Name(format!("mirror-clear:{key}").into()))
            .px(px(S_2))
            .map(finger)
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .border_1()
            .child(i18n::t("ui.pickList.clearAll"))
            .map(|d| match has {
                true => d
                    .cursor_pointer()
                    .tooltip(crate::ui::tooltip::text(i18n::t("ui.pickList.clearAllTip")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.viewport.update(cx, |v, cx| {
                            v.sketch_mirror_do(cx, |e| {
                                e.mirror_clear(is_line);
                                None
                            })
                        });
                        cx.stop_propagation();
                    })),
                false => d.opacity(0.4),
            });
        let clear = clear_button(ElementId::Name(format!("mirror-clear:{key}").into()), t, has, clear);
        let field_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(S_2))
            .child(
                text(t, FS_MICRO)
                    .text_color(if active { t.accent_hot } else { t.text_dim })
                    .child(i18n::t(label).to_uppercase()),
            )
            .child(clear);
        let items = rows.iter().enumerate().map(|(i, r)| {
            let remove_id = ElementId::Name(format!("mirror-remove:{key}:{i}").into());
            let remove = div()
                .id(remove_id.clone())
                .size(px(compact::press(20.)))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .tooltip(crate::ui::tooltip::text(i18n::t("ui.pickList.removeOne")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| {
                        v.sketch_mirror_do(cx, |e| {
                            e.mirror_remove(is_line, i);
                            None
                        })
                    });
                    cx.stop_propagation();
                }));
            let remove = remove_button(remove_id, t, remove);
            let row = text(t, FS_SMALL).id(ElementId::Name(format!("mirror-item:{key}:{i}").into()));
            hover_wash(
                ElementId::Name(format!("mirror-item-wash:{key}:{i}").into()),
                row,
                Wash::bg(t.accent_tint).edge(t.accent),
            )
            .flex()
            .items_center()
            .justify_between()
            .gap(px(S_2))
            .px(px(S_2))
            .py(px(S_1))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .border_1()
            .border_color(transparent_black())
            .child(div().min_w_0().truncate().child(r.clone()))
            .child(remove)
            .into_any_element()
        });
        let none = (!has).then(|| text(t, FS_SMALL).p(px(S_2)).italic().text_color(t.text_mute).child(empty));
        div()
            .id(ElementId::Name(format!("mirror-field:{key}").into()))
            .flex()
            .flex_col()
            .gap(px(S_2))
            .cursor_pointer()
            .child(field_row)
            .child(div().flex().flex_col().gap(px(2.)).children(items).children(none))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.viewport.update(cx, |v, cx| {
                    v.sketch_mirror_do(cx, |e| {
                        e.mirror_activate(is_line);
                        None
                    })
                });
            }))
            .into_any_element()
    }
}

/// A footer button of this card and of the 3D Mirror's.
pub(super) fn button(
    t: &Theme,
    id: &'static str,
    glyph: Option<&str>,
    label: String,
    primary: bool,
    tip: Option<SharedString>,
) -> Transition<Stateful<Div>> {
    let (rest, lit) = match primary {
        true => (t.accent, t.accent_hot),
        false => (t.field_bg, crate::motion::layer(t.hover_wash, t.field_bg)),
    };
    let el = text(t, FS_SMALL)
        .id(id)
        .debug_selector(|| id.into())
        .flex_1()
        .h(px(compact::press(28.)))
        .px(px(S_2))
        .whitespace_nowrap()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .cursor_pointer()
        .map(|d| match primary {
            true => d.text_color(t.on_accent).font_weight(W_SEMIBOLD),
            false => d.border_1().border_color(t.line_strong).text_color(t.text_dim),
        })
        .gap(px(S_1))
        .children(glyph.map(|g| crate::ui::icon(g, 14., t.on_accent)))
        .child(label)
        .when_some(tip, |d, tip| d.tooltip(crate::ui::tooltip::text(tip)));
    hover_bg(ElementId::Name(format!("{id}-bg").into()), el, rest, lit)
}

// Only Windows measures real letters in a test, the stand-in ones elsewhere are too wide.
#[cfg(all(test, windows))]
#[path = "mirror_card_tests.rs"]
mod tests;
