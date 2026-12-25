//! FundaCAD 1's MirrorToolPanel for the 3D Mirror tool, docked in place of the tool card: the Objects and Mirror plane
//! lists, each with Clear all and a remove button per row, the XY XZ YZ plane buttons, then Mirror and Cancel.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::Shell;
use crate::i18n::{self, tr};
use crate::motion::{hover_bg, hover_wash, pop_in, tinted, Paint, Wash};
use crate::theme::{Theme, FLOAT_CHIP_RADIUS, FS_MICRO, FS_SMALL, S_0, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::{chip, clear_button, remove_button, text};
use crate::viewport::mirror::{MirrorView, BASE_PLANES};

impl Shell {
    pub(super) fn mirror_panel(&self, t: &Theme, m: MirrorView, cx: &mut Context<Self>) -> AnyElement {
        let count = tr!("mirror.count", n = m.objects.len(), what = "body");
        let head = div()
            .flex()
            .items_baseline()
            .justify_between()
            .gap(px(S_2))
            .min_w_0()
            .child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).truncate().child(i18n::t("mirror.apply")))
            .child(text(t, FS_MICRO).flex_none().text_color(t.text_dim).child(count));
        let plane_rows: Vec<String> = m.plane.iter().cloned().collect();
        let objects = self.mirror_list(t, false, &m.objects, !m.on_plane, m.active_body, cx);
        let plane = self.mirror_list(t, true, &plane_rows, m.on_plane, false, cx);
        let planes = div().flex().gap(px(S_2)).children(BASE_PLANES.iter().map(|&p| {
            let on = m.base.as_deref() == Some(p);
            let id = ElementId::Name(format!("mirror3d-base:{p}").into());
            let el = text(t, 11.)
                .id(id.clone())
                .px(px(S_2))
                .py(px(3.))
                .border_1()
                .rounded(px(FLOAT_CHIP_RADIUS))
                .squircle()
                .cursor_pointer()
                .child(p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| v.mirror_plane(p, cx));
                }));
            let rest = Paint::new(t.panel_2, t.text_dim, t.line);
            let lit = Paint::new(t.accent_tint_2, t.accent_hot, t.accent);
            tinted(id, el, on, rest, Paint::new(t.raised, t.text, t.line), lit)
        }));
        let missing = match (m.objects.is_empty(), m.plane.is_none()) {
            (true, true) => Some("both"),
            (true, false) => Some("objects"),
            (false, true) => Some("line"),
            (false, false) => None,
        };
        let waiting = missing
            .filter(|_| !m.ready)
            .map(|k| SharedString::from(tr!("mirror.waiting", missing = k, what = "plane")));
        let ready = m.ready;
        let button =
            |id: &'static str, glyph: Option<&str>, label: String, primary: bool, tip: Option<SharedString>| {
                let (rest, lit) = match primary {
                    true => (t.accent, t.accent_hot),
                    false => (t.field_bg, crate::motion::layer(t.hover_wash, t.field_bg)),
                };
                let el = text(t, FS_SMALL)
                    .id(id)
                    .flex_1()
                    .h(px(28.))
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
            };
        let actions = div()
            .flex()
            .gap(px(S_2))
            .child(
                button("mirror3d-apply", Some("mirror"), i18n::t("mirror.apply"), true, waiting)
                    .when(!ready, |d| d.opacity(0.45))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if ready {
                            this.viewport.update(cx, |v, cx| v.finish(true, cx));
                        }
                    })),
            )
            .child(button("mirror3d-cancel", None, i18n::t("common.cancel"), false, None).on_click(cx.listener(
                |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| v.finish(false, cx));
                },
            )));
        let hint = text(t, 10.).text_color(t.text_mute).child(i18n::t("mirror.panelHint"));
        let card = chip(t)
            .id("mirror3d-card")
            .w(px(super::items::WIDTH))
            .flex_none()
            .p(px(S_3))
            .flex()
            .flex_col()
            .gap(px(S_2))
            .occlude()
            .child(head)
            .child(objects)
            .child(plane)
            .child(planes)
            .child(actions)
            .child(hint);
        pop_in("mirror3d-card-in", card).into_any_element()
    }

    /// FundaCAD 1's PickList: a titled list of picked items, lit while it takes the next clicks. An empty list of a
    /// saved mirror says it mirrors the active body, as the engine reads a mirror naming no bodies.
    fn mirror_list(
        &self,
        t: &Theme,
        is_plane: bool,
        rows: &[String],
        active: bool,
        active_body: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (key, label) = if is_plane { ("plane", "tool.mirror.plane") } else { ("objects", "tool.mirror.objects") };
        let empty = match (active_body, active, is_plane) {
            (true, _, _) => i18n::t("mirror.activeBody"),
            (_, true, false) => i18n::t("ui.pickList.clickToAdd"),
            (_, true, true) => i18n::t("mirror.clickToSet"),
            (_, false, _) => i18n::t("mirror.nothingPicked"),
        };
        let has = !rows.is_empty();
        let clear_id = ElementId::Name(format!("mirror3d-clear:{key}").into());
        let clear = text(t, FS_MICRO)
            .id(clear_id.clone())
            .px(px(S_2))
            .py(px(S_0))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .border_1()
            .child(i18n::t("ui.pickList.clearAll"))
            .map(|d| match has {
                true => d
                    .cursor_pointer()
                    .tooltip(crate::ui::tooltip::text(i18n::t("ui.pickList.clearAllTip")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.viewport.update(cx, |v, cx| v.mirror_clear(is_plane, cx));
                        cx.stop_propagation();
                    })),
                false => d.opacity(0.4),
            });
        let clear = clear_button(clear_id, t, has, clear);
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
            let remove_id = ElementId::Name(format!("mirror3d-remove:{key}:{i}").into());
            let remove = div()
                .id(remove_id.clone())
                .size(px(20.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .tooltip(crate::ui::tooltip::text(i18n::t("ui.pickList.removeOne")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| match is_plane {
                        true => v.mirror_unset(cx),
                        false => v.mirror_remove(i, cx),
                    });
                    cx.stop_propagation();
                }));
            let remove = remove_button(remove_id, t, remove);
            let row = text(t, FS_SMALL).id(ElementId::Name(format!("mirror3d-item:{key}:{i}").into()));
            hover_wash(
                ElementId::Name(format!("mirror3d-item-wash:{key}:{i}").into()),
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
            .id(ElementId::Name(format!("mirror3d-field:{key}").into()))
            .flex()
            .flex_col()
            .gap(px(S_2))
            .cursor_pointer()
            .child(field_row)
            .child(div().flex().flex_col().gap(px(2.)).children(items).children(none))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.viewport.update(cx, |v, cx| v.mirror_activate(is_plane, cx));
            }))
            .into_any_element()
    }
}
