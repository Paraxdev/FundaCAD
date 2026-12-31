//! FundaCAD 1's Sketch Palette (components/shell/SketchPalette.vue) with its Options switches and the Relations list.
//! The rail's sketch mode lives in rail_menu.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::layout::{self, Edge, Part};
use super::sketch_lists::bounded;
use super::Shell;
use crate::i18n::tr;
use crate::motion::{self, hover_bg, mix};
use crate::sketch::hold::Hold;
use crate::sketch::palette::{Toggle, TOGGLES};
use crate::sketch::relations::{Row, State};
use crate::theme::{
    ActiveTheme as _, Rgb, Theme, FLOAT_CHIP_RADIUS, FS_SMALL, R_LG, R_MARK, R_SM, S_1, S_2, S_3, S_4, W_SEMIBOLD,
};
use crate::ui::compact;
use crate::ui::controls::CHECK_R;
use crate::ui::tokens::ROW_ICON;
use crate::ui::{float_card, icon, text};
use crate::viewport::{LitBy, Viewport, CURVE, LOOSE_OPEN};

pub(super) const WIDTH: f32 = 240.;

impl Shell {
    /// The Sketch Palette, which takes History's place while sketching. None while not sketching.
    pub(super) fn sketch_palette(
        &mut self,
        t: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let lists = self.sketch_lists(t, window, cx);
        let v = self.viewport.read(cx);
        let (_, _, construction) = v.sketch_rail()?;
        let palette = v.sketch_palette();
        let (summary, conflict, rows) = v.sketch_relations()?;
        let hold = v.sketch_hold();
        let (ends, shown) = v.sketch_open_ends();
        let viewport = self.viewport.clone();

        let title = div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .mb(px(S_3))
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(t.text_dim)
            .child(div().size(px(6.)).rounded(px(R_MARK)).squircle().bg(t.accent))
            .child(t_upper("sketchPalette.title"));
        let section = |key: &str, gap: bool| {
            div()
                .when(gap, |d| d.mt(px(S_4)))
                .pb(px(S_2))
                .mb(px(S_3))
                .border_b_1()
                .border_color(t.line)
                .text_size(px(10.))
                .font_weight(W_SEMIBOLD)
                .text_color(t.text_mute)
                .child(t_upper(key))
        };
        let v2 = viewport.clone();
        let look = div()
            .id("palette-look-at")
            .w_full()
            .mb(px(S_3))
            .py(px(6.))
            .min_h(px(compact::press(0.)))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(S_1))
            .rounded(px(R_LG))
            .squircle()
            .border_1()
            .border_color(t.control_edge)
            .cursor_pointer()
            .text_size(px(FS_SMALL))
            .font_weight(FontWeight(550.))
            .text_color(t.text)
            .when(compact::on(), |d| d.child(icon("view-front", 16., t.text_dim)))
            .child(crate::i18n::t("sketchPalette.lookAt"))
            .on_click(move |_, _, cx| v2.update(cx, |v, cx| v.sketch_look_at(cx)));
        let look = hover_bg("palette-look-at-bg", look, t.raised_2, t.raised);
        let toggles = TOGGLES.iter().map(|(toggle, key)| {
            let on = palette.get(*toggle).unwrap_or(construction);
            let (toggle, v) = (*toggle, viewport.clone());
            let id = ElementId::Name(format!("palette:{key}").into());
            let row = div()
                .id(id.clone())
                .flex()
                .items_center()
                .justify_between()
                .px(px(S_3))
                .py(px(S_2))
                .min_h(px(compact::press(0.)))
                .mx(px(-S_3))
                .rounded(px(FLOAT_CHIP_RADIUS))
                .squircle()
                .cursor_pointer()
                .text_size(px(12.5))
                .text_color(t.text)
                .child(crate::i18n::t(key))
                .child(check(t, (id.clone(), "mark"), on))
                .when(toggle == Toggle::Snap, |d| {
                    d.tooltip(crate::ui::tooltip::text(crate::i18n::t("sketchPalette.toggle.snapTip")))
                })
                .on_click(move |_, _, cx| v.update(cx, |v, cx| v.set_sketch_toggle(toggle, !on, cx)));
            hover_bg((id, "bg"), row, Rgb::TRANSPARENT, t.raised)
        });
        // `.float-right .palette`: in History's place it takes the floating cards' look, 240 wide.
        let width = layout::width(Part::Sketch);
        let card = float_card(t).id("sketch-palette").w(px(compact::card_w(width)));
        let mut body: Vec<AnyElement> = vec![title.into_any_element()];
        body.extend(hold.as_ref().map(|h| held_row(t, h, &viewport)));
        body.extend((ends > 0).then(|| open_row(t, ends, shown, &viewport)));
        body.extend([section("sketchPalette.options", hold.is_some()).into_any_element(), look.into_any_element()]);
        body.extend(toggles.map(IntoElement::into_any_element));
        body.extend(lists);
        if palette.constraints {
            body.push(section("sketchPalette.relations", true).into_any_element());
            if hold.is_none_or(|h| h.leaves_unsaid(&summary)) {
                body.push(
                    div()
                        .mb(px(S_2))
                        .text_size(px(11.5))
                        .font_weight(W_SEMIBOLD)
                        .text_color(if conflict { t.error } else { t.text_dim })
                        .child(summary)
                        .into_any_element(),
                );
            }
            body.push(if rows.is_empty() {
                text(t, 11.)
                    .line_height(rems(1.45))
                    .text_color(t.text_mute)
                    .child(crate::i18n::t("sketchPalette.rel.empty"))
                    .into_any_element()
            } else {
                let v = viewport.clone();
                let list = uniform_list("palette-relations", rows.len(), move |range, _, cx| {
                    let t = cx.theme().clone();
                    range.map(|i| relation(&t, i, rows[i].clone(), &v)).collect()
                });
                bounded(list, &self.lists.relations).into_any_element()
            });
        }
        let card = if compact::on() {
            card.h_full().child(
                div()
                    .id("sketch-options")
                    .debug_selector(|| "sketch-options".into())
                    .size_full()
                    .overflow_y_scroll()
                    .p(px(S_4))
                    .child(div().children(body)),
            )
        } else {
            card.min_h_0()
                .flex()
                .flex_col()
                .child(div().id("sketch-options").min_h_0().overflow_y_scroll().p(px(S_4)).child(div().children(body)))
        };
        let card = motion::glass_in("sketch-palette-in", card);
        let measure = super::value_popup::room::measure_box("palette", super::value_popup::room::Side::Right);
        let grip = layout::edge(Part::Sketch, Edge::Left, width, layout::most(Part::Sketch), cx);
        let card = super::regions::around(super::regions::Region::Palette, card.into_any_element(), window, cx);
        Some(
            card.relative()
                .map(|d| {
                    if compact::on() {
                        d.size_full()
                    } else {
                        d.max_h_full().flex().flex_col().child(measure).child(grip)
                    }
                })
                .into_any_element(),
        )
    }
}

fn t_upper(key: &str) -> String {
    crate::i18n::t(key).to_uppercase()
}

/// `.palette-switch`: a 15px checkbox in the accent.
fn check(t: &Theme, id: impl Into<ElementId>, on: bool) -> impl IntoElement {
    let (edge, accent, ink) = (t.control_edge, t.accent, t.on_accent);
    let mark = div()
        .size(px(15.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(CHECK_R))
        .squircle()
        .border_1();
    motion::toggle(id, on, mark, move |d, m| {
        d.bg(mix(Rgb::TRANSPARENT, accent, m.on))
            .border_color(mix(edge, accent, m.on))
            .when(m.on > 0., |d| d.child(icon("check", 11. * (0.6 + 0.4 * m.on), ink).opacity(m.on)))
    })
}

/// A line of the sketch's state above the options, its mark in the color the canvas uses.
fn state_row(t: &Theme, id: &'static str, mark: AnyElement, words: String) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex()
        .items_center()
        .gap(px(S_2))
        .px(px(S_3))
        .py(px(S_2))
        .min_h(px(compact::press(0.)))
        .mx(-px(S_3))
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .child(div().size(px(S_3)).flex_none().flex().items_center().justify_center().child(mark))
        .child(text(t, FS_SMALL).flex_1().min_w_0().child(words))
}

fn state_dot(color: Rgb) -> AnyElement {
    div().size(px(S_2)).rounded_full().bg(color).into_any_element()
}

fn held_row(t: &Theme, hold: &Hold, viewport: &Entity<Viewport>) -> AnyElement {
    let mark = match hold {
        Hold::Conflict => icon("error", S_3, t.error).into_any_element(),
        Hold::Held => icon("check", S_3, t.ok).into_any_element(),
        Hold::Loose(_) | Hold::Dof(_) => state_dot(Rgb::hex(CURVE)),
    };
    let row = state_row(t, "palette-held", mark, hold.words());
    let Hold::Loose(ids) = hold else { return row.into_any_element() };
    let (lit, ids, light, pick) = (ids.clone(), ids.clone(), viewport.clone(), viewport.clone());
    let row = row
        .cursor_pointer()
        .tooltip(crate::ui::tooltip::text(crate::i18n::t("sketchPalette.status.select")))
        .on_hover(move |on, _, cx| {
            let ids = on.then(|| lit.clone());
            light.update(cx, |v, cx| v.light_sketch_shapes(LitBy::Loose, ids, cx));
        })
        .on_click(move |_, _, cx| pick.update(cx, |v, cx| v.select_sketch_shapes(ids.clone(), cx)));
    hover_bg("palette-held-bg", row, Rgb::TRANSPARENT, t.raised).into_any_element()
}

fn open_row(t: &Theme, n: usize, shown: Option<usize>, viewport: &Entity<Viewport>) -> AnyElement {
    let v = viewport.clone();
    let row =
        state_row(t, "palette-open-ends", state_dot(Rgb::hex(LOOSE_OPEN)), tr!("sketchPalette.status.open", n = n))
            .when_some(shown, |d, i| {
                d.child(text(t, FS_SMALL).flex_none().text_color(t.text_dim).child(format!("{}/{n}", i + 1)))
            })
            .cursor_pointer()
            .tooltip(crate::ui::tooltip::text(crate::i18n::t("sketch.openEnds.next")))
            .on_click(move |_, _, cx| v.update(cx, |v, cx| v.show_open_end(cx)));
    hover_bg("palette-open-ends-bg", row, Rgb::TRANSPARENT, t.raised).into_any_element()
}

fn relation(t: &Theme, i: usize, r: Row, viewport: &Entity<Viewport>) -> AnyElement {
    let implied = r.implied();
    let ring = match r.state {
        Some(State::Conflict) => t.error,
        Some(State::Over) => t.warn,
        None if implied => t.text_mute,
        None => t.accent,
    };
    let glyph = match r.state {
        Some(State::Conflict) => mix(t.error, t.text, 0.4),
        Some(State::Over) => mix(t.warn, t.text, 0.4),
        None => ring.into(),
    };
    let sym = div()
        .size(px(ROW_ICON))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(ring)
        .when(implied || r.soft, |d| d.border_dashed())
        .rounded(px(R_SM))
        .squircle()
        .child(icon(r.icon, 16., glyph));
    let detail = if implied {
        tr!("sketchPalette.rel.impliedDetail", detail = r.detail.clone())
    } else if r.soft {
        tr!("sketchPalette.rel.softDetail", detail = r.detail.clone())
    } else {
        r.detail.clone()
    };
    let head = div()
        .flex()
        .items_baseline()
        .gap(px(S_2))
        .min_w_0()
        .child(text(t, 12.).truncate().text_color(if implied { t.text_dim } else { t.text }).child(r.name.clone()))
        .when_some(r.value.clone(), |d, v| d.child(text(t, 11.5).flex_none().text_color(t.text_dim).child(v)));
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(head)
        .child(text(t, 10.5).truncate().text_color(t.text_mute).child(detail));
    let group: SharedString = format!("rel-row-{i}").into();
    let (lit, v1, v2, v3, v4) =
        (r.entities.clone(), viewport.clone(), viewport.clone(), viewport.clone(), viewport.clone());
    let keep = r.index.filter(|_| r.soft);
    let first = r.entities.first().cloned();
    let row = div()
        .id(ElementId::Name(format!("rel:{i}").into()))
        .debug_selector(move || format!("rel-{i}"))
        .group(group.clone())
        .flex_none()
        .flex()
        .items_center()
        .gap(px(S_2))
        .px(px(S_3))
        .py(px(S_2))
        .min_h(px(compact::press(0.)))
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .cursor_pointer()
        .child(sym)
        .child(words)
        .when_some(keep, |d, index| {
            d.child(
                div()
                    .id(ElementId::Name(format!("rel-keep:{i}").into()))
                    .size(px(t.hit(18.)))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(if crate::ui::compact::on() { 1. } else { 0. })
                    .group_hover(group.clone(), |s| s.opacity(1.))
                    .child(icon("fix", 12., t.text_mute))
                    .tooltip(crate::ui::tooltip::text(crate::i18n::t("sketchPalette.rel.keep")))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        v4.update(cx, |v, cx| v.keep_sketch_constraint(index, cx));
                    }),
            )
        })
        .when_some(r.index, |d, index| {
            d.child(
                div()
                    .id(ElementId::Name(format!("rel-del:{i}").into()))
                    .size(px(t.hit(18.)))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(if crate::ui::compact::on() { 1. } else { 0. })
                    .group_hover(group.clone(), |s| s.opacity(1.))
                    .child(icon("close", 12., t.text_mute))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        v3.update(cx, |v, cx| v.delete_sketch_constraint(index, cx));
                    }),
            )
        })
        .on_hover(move |on, _, cx| {
            let ids = on.then(|| lit.clone());
            v1.update(cx, |v, cx| v.light_sketch_shapes(LitBy::Relation(i), ids, cx));
        })
        .on_click(move |_, _, cx| {
            let id = first.clone();
            v2.update(cx, |v, cx| v.select_sketch_shapes(id.into_iter().collect(), cx));
        });
    hover_bg(ElementId::Name(format!("rel-bg:{i}").into()), row, Rgb::TRANSPARENT, t.raised).into_any_element()
}
