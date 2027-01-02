use std::collections::HashSet;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Input, InputState};

use super::history_menu::DragRow;
use super::layout::{self, Part};
use super::timeline::FieldKind;
use super::Shell;
use crate::document::{Feature, Health};
use crate::i18n::{self, tr};
use crate::motion::row_bg;
use crate::theme::{
    Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_MICRO, FS_SMALL, R_LG, R_MARK, R_PILL, S_0, S_1, S_2, S_3, S_4, W_SEMIBOLD,
};
use crate::timeline::chips::{self, Marks};
use crate::timeline::{self as steps, deps, labels};
use crate::ui::{compact, icon, icon_button, reach, text};
use crate::viewport::FeatureIssue;

pub(super) const WIDTH: f32 = 288.;
const ROW: f32 = 34.;

struct Row<'a> {
    i: usize,
    id: &'a str,
    f: &'a Feature,
    name: SharedString,
    marks: Marks,
    open: bool,
    /// The step selected itself in the viewport or in Items.
    chosen: bool,
    /// Made what is picked in the viewport, or related to the pick while the filter is off.
    lit: bool,
    /// The running build is at this step.
    building: bool,
    nested: bool,
}

impl Shell {
    pub(super) fn history_card(&self, t: &Theme, window: &Window, cx: &mut Context<Self>) -> Div {
        let doc = &self.doc;
        let (back, forward) = (doc.can_step_back(), doc.can_step_forward());
        let m = doc.marker;
        let transport = div()
            .flex()
            .flex_wrap()
            .gap(px(S_0))
            .px(px(S_2))
            .pb(px(S_2))
            .children(
                [
                    ("skipStart", "history.transport.start", back, 0),
                    ("stepBack", "history.transport.back", back, m.saturating_sub(1)),
                    ("stepForward", "history.transport.forward", forward, m + 1),
                    ("skipEnd", "history.transport.end", forward, doc.features.len()),
                ]
                .map(|(name, tip, on, to)| {
                    let tip = crate::ui::tooltip::text(i18n::t(tip));
                    if on {
                        return icon_button(t, name, name, 24., 12., t.text_mute)
                            .debug_selector(|| format!("transport-{name}"))
                            .bg(t.float_chip_bg)
                            .tooltip(tip)
                            .on_click(cx.listener(move |this, _, _, cx| this.roll_to(to, cx)))
                            .into_any_element();
                    }
                    // Not an icon_button, whose hover wash would promise a click.
                    div()
                        .id(name)
                        .debug_selector(|| format!("transport-{name}-off"))
                        .size(px(t.hit(24.)))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(0.4)
                        .tooltip(tip)
                        .child(icon(name, 12., t.text_mute))
                        .into_any_element()
                }),
            )
            .when(self.source.is_some(), |d| d.child(self.history_buttons(t, cx)));
        let ids = self.row_ids();
        let fc = self.source.is_some();
        let source = &*self.timeline.doc;
        let picked = self.selection_seeds(cx);
        let seeds = picked.all();
        // A running move of sketches alone leaves no step.
        let passing = self
            .tool_feature(cx)
            .filter(|id| crate::tools::feature(source, id).is_some_and(crate::tools::sketch_move::alone));
        let mut related = if fc { self.related_rows(&seeds) } else { None };
        if let Some(r) = &mut related {
            r.retain(|id| Some(id) != passing.as_ref());
        }
        let mut layout = self.timeline.layout(&seeds, related.as_deref());
        if !fc {
            layout.shown.extend(ids.iter().cloned());
        }
        if let Some(id) = &passing {
            layout.shown.remove(id);
        }
        let near: HashSet<&str> = picked.near.iter().map(String::as_str).collect();
        let own: HashSet<&str> = picked.own.iter().map(String::as_str).collect();
        let lit_related: HashSet<&str> = match &related {
            Some(r) if self.timeline.related_off => r.iter().map(String::as_str).collect(),
            _ => HashSet::new(),
        };
        let marks = if fc { self.marks(source, cx) } else { Vec::new() };
        let names: Vec<SharedString> = if fc {
            steps::features(source).iter().map(|f| labels::row_name(f).into()).collect()
        } else {
            doc.features.iter().map(|f| f.name.clone()).collect()
        };
        let open = self.open_step();
        let building = if fc { self.building_step(cx) } else { None };
        // The card's squircle corner spreads over 1.85 times FLOAT_RADIUS, a marker at the end needs this much
        // room under it to clear the curve.
        let mut list = div()
            .id("history-steps")
            .debug_selector(|| "history-steps".into())
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(S_2))
            .pb(px(S_4));
        let chip = if fc { self.build_chip(t, cx) } else { None };
        let reveal = self.timeline.reveal.take();
        if reveal.is_some() {
            self.timeline.revealed.borrow_mut().clone_from(&reveal);
        }
        let chip_came = !self.timeline.chip_drawn.replace(chip.is_some()) && chip.is_some();
        let mut drawn = 0;
        // Not for a mesh opened to look at, which has no document to start in.
        let v = self.viewport.read(cx);
        let empty = fc && self.doc.features.is_empty() && v.doc().is_some() && !v.building() && !self.importing();
        for (i, f) in self.doc.features.iter().enumerate() {
            if i == m {
                list = list.child(marker(t));
                drawn += 1;
            }
            if let Some(header) = layout.headers.remove(&i) {
                list = list.child(self.history_folder(t, i, header, cx));
                drawn += 1;
            }
            let Some(id) = ids.get(i).filter(|id| layout.shown.contains(id.as_str())) else { continue };
            let kept =
                chip_came && self.timeline.revealed.borrow().as_ref() == Some(id) && self.timeline.in_view(drawn);
            if reveal.as_ref() == Some(id) || kept {
                self.timeline.list.scroll_to_item(drawn);
            }
            let row = Row {
                i,
                id,
                f,
                name: names.get(i).cloned().unwrap_or_else(|| f.name.clone()),
                marks: marks.get(i).cloned().unwrap_or_default(),
                open: open == Some(i) && self.timeline.tools.picks().is_none(),
                nested: layout.nested.contains(id),
                chosen: own.contains(id.as_str()),
                lit: near.contains(id.as_str()) || lit_related.contains(id.as_str()),
                building: building.as_deref() == Some(id.as_str()),
            };
            list = list.child(self.step(t, row, cx));
            drawn += 1;
            if let Some(field) = self.timeline.field.as_ref().filter(|x| x.id == *id && x.kind != FieldKind::Rename) {
                list = list.child(row_field(t, &field.input, cx).ml(px(S_3 + 18.)).mb(px(S_1)));
                drawn += 1;
            }
            if let Some(rows) = self.inspector(t, i, window, cx).filter(|_| self.timeline.tools.picks().is_none()) {
                list = list.child(rows);
                drawn += 1;
            }
        }
        if !self.timeline.tools.query().is_empty() && layout.shown.is_empty() {
            list = list.child(
                text(t, FS_SMALL)
                    .debug_selector(|| "history-no-results".into())
                    .px(px(S_2))
                    .text_color(t.text_mute)
                    .child(i18n::t("history.noResults")),
            );
        } else if empty {
            let hint = tr!("history.empty", sketch = i18n::t("tool.sketch"));
            list = list.child(
                text(t, FS_SMALL)
                    .debug_selector(|| "history-empty".into())
                    .px(px(S_2))
                    .text_color(t.text_mute)
                    .child(hint),
            );
        } else if m >= self.doc.features.len() {
            list = list.child(marker(t));
        }
        let list = reach::pane(&self.timeline.list, list.track_scroll(&self.timeline.list));

        // `#timeline { background: var(--panel) }` outranks `.float-card` in the Vue cascade, so History is opaque.
        layout::fitted(Part::History, crate::ui::solid_card(t))
            .relative()
            .children(crate::guide::spots::here(crate::guide::spots::TIMELINE, None))
            .bg(t.panel)
            .w(px(crate::ui::compact::card_w(layout::width(Part::History))))
            .max_h_full()
            // Captured, since a field under the pointer takes the press for itself before it would bubble here.
            .capture_any_mouse_down(cx.listener(|this, ev, window, cx| this.history_press(ev, window, cx)))
            .child(layout::handle(Part::History, self.history_head(t, related.map(|r| r.len()), &marks, cx)))
            .child(transport)
            .children(self.history_editor(t, cx))
            .child(list)
            .children(chip)
    }

    /// `.float-card-head` with the related filter and the failed count, as in TimelineBar.vue.
    fn history_head(&self, t: &Theme, related: Option<usize>, marks: &[Marks], cx: &mut Context<Self>) -> Div {
        let failed = marks.iter().filter(|m| m.failed.is_some()).count();
        let on = !self.timeline.related_off;
        let pill = |id: &'static str| {
            text(t, FS_MICRO)
                .id(id)
                .h(px(compact::press(22.)))
                .px(px(S_2))
                .flex()
                .items_center()
                .gap(px(S_1))
                .rounded(px(R_PILL))
                .font_weight(W_SEMIBOLD)
                .whitespace_nowrap()
        };
        let related = related.map(|n| {
            let tip = i18n::t(if on { "history.related.on" } else { "history.related.off" });
            pill("history-related")
                .map(|d| {
                    if on {
                        d.bg(t.accent_wash).text_color(t.accent_hot)
                    } else {
                        d.bg(t.float_chip_bg).text_color(t.text_dim)
                    }
                })
                .tooltip(crate::ui::tooltip::text(tip))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.timeline.toggle_related();
                    cx.notify();
                }))
                .child(tr!("history.related.chip", n = n))
        });
        let errors = (failed > 0).then(|| {
            pill("history-errors")
                .bg(t.error_tint)
                .text_color(t.error)
                .tooltip(crate::ui::tooltip::text(i18n::t("history.errors.tip")))
                .on_click(cx.listener(|this, _, _, cx| this.next_failed(cx)))
                .child(icon("warning", 11., t.error))
                .child(failed.to_string())
        });
        if compact::on() {
            return div().flex().gap(px(S_2)).px(px(S_3)).pt(px(S_2)).children(related).children(errors);
        }
        div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .pt(px(10.))
            .pr(px(10.))
            .pb(px(6.))
            .pl(px(14.))
            .child(text(t, FS_BODY).flex_1().font_weight(W_SEMIBOLD).child(i18n::t("history.title")))
            .children(related)
            .children(errors)
            .child(
                icon_button(t, "History-close", "close", 28., 14., t.text_mute)
                    .on_click(|_, window, cx| crate::commands::run("toggle-history", window, cx)),
            )
    }

    fn step(&self, t: &Theme, row: Row, cx: &mut Context<Self>) -> impl IntoElement {
        let Row { i, id, f, name, marks, open, chosen, lit, building, nested } = row;
        let grouping = self.timeline.tools.picks();
        let picked = grouping.map_or_else(|| chosen || self.timeline.rows.has(id), |rows| rows.has(id));
        let colour = match f.health {
            _ if marks.failed.is_some() => t.error,
            Health::Error => t.error,
            Health::Warning => t.warn,
            Health::Ok if picked => t.accent_hot,
            Health::Ok if marks.unbuilt => t.text_dim,
            Health::Ok => t.text,
        };
        let hover = t.raised;
        // `color-mix(in srgb, var(--accent) 16%, transparent)` in _glass.scss, no token carries it.
        let selected = t.accent.fade(0.16);
        let suppressed = marks.suppressed || marks.off || f.suppressed;
        let fade = step_opacity(i >= self.doc.marker, suppressed);
        let bar = if picked { Some(t.accent_hot) } else { lit.then_some(t.accent) };
        let fc = self.source.is_some();
        let renaming = self.timeline.field.as_ref().filter(|x| x.id == id && x.kind == FieldKind::Rename);
        let step = steps::features(&self.timeline.doc).get(i).copied();
        let tip = step.filter(|_| fc && grouping.is_none()).map(|g| chips::tooltip(g, i, &marks).into());
        let plane = step.and_then(|g| g.get("type")?.as_str()) == Some("datumPlane");
        let (key, menu_key, drop_key, over_key) = (id.to_owned(), id.to_owned(), id.to_owned(), id.to_owned());
        let doc = self.timeline.doc.clone();
        let (wash, refuse) = (t.accent_wash, t.error_tint);
        let label = match renaming {
            Some(field) => row_field(t, &field.input, cx).flex_1().min_w_0().into_any_element(),
            None => crate::ui::row_label(text(t, FS_BODY), crate::ui::row_text(name.clone()))
                .text_color(colour)
                .when(suppressed, |d| d.line_through())
                .into_any_element(),
        };
        let flag = match (&marks.failed, &marks.warning, f.health) {
            (Some(_), _, _) | (None, None, Health::Error) => Some(icon("error", 14., t.error)),
            (None, Some(_), _) | (None, None, Health::Warning) => Some(icon("warning", 14., t.warn)),
            (None, None, Health::Ok) if building => Some(icon("sync", 14., t.accent)),
            (None, None, Health::Ok) if marks.unbuilt => Some(icon("pause", 14., t.warn)),
            (None, None, Health::Ok) => None,
        };
        let el = step_button(i, name.clone(), tip)
            .when(nested, |d| d.ml(px(S_4)))
            .debug_selector(|| format!("step-{id}"))
            .relative()
            .children(crate::guide::spots::here(format!("feature:{id}"), None))
            .h(px(compact::press(ROW)))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(S_2))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .text_color(colour)
            .when(fade < 1., |d| d.opacity(fade))
            .when_some(bar, |d, bar| {
                d.child(div().absolute().left_0().top(px(8.)).bottom(px(8.)).w(px(3.)).rounded(px(R_PILL)).bg(bar))
            })
            .on_click(cx.listener(move |this, ev, window, cx| this.click_row(&key, ev, window, cx)))
            .when(plane, |d| d.on_hover(super::tool_card::row_light(&self.viewport, id)))
            .when(fc && grouping.is_none(), |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        this.open_menu(&menu_key, window.from_area_at(ev.position), cx)
                    }),
                )
                .when(renaming.is_none(), |d| {
                    d.on_drag(DragRow { id: id.to_owned(), glyph: f.glyph, name: name.clone() }, |row, _, _, cx| {
                        cx.new(|_| row.clone())
                    })
                })
                .drag_over::<DragRow>(move |s, row, _, _| {
                    if row.id == over_key {
                        s
                    } else if deps::can_move(&doc, &row.id, i).is_ok() {
                        s.bg(wash)
                    } else {
                        s.bg(refuse)
                    }
                })
                .on_drop(cx.listener(move |this, row: &DragRow, _, cx| {
                    if row.id != drop_key {
                        this.move_row(row.id.clone(), i, cx);
                    }
                }))
            })
            .child(icon(f.glyph, crate::ui::tokens::STEP_ICON, colour))
            .child(label)
            .when(marks.note.is_some(), |d| d.child(icon("text", 12., t.text_mute)))
            .when(marks.file.is_some(), |d| d.child(icon("import", 12., t.text_mute)))
            .when(suppressed, |d| d.child(icon("hidden", 12., t.text_mute)))
            .children(flag)
            .when(grouping.is_some() && picked, |d| d.child(icon("check", 14., t.accent_hot)))
            .when(grouping.is_none(), |d| {
                d.child(icon(if open { "caretDown" } else { "caretRight" }, 12., t.text_mute))
            });
        row_bg(("step-bg", i), el, picked, hover, selected)
    }
}

impl Shell {
    /// The one picked step, whose values show under it.
    pub(super) fn open_step(&self) -> Option<usize> {
        let id = self.timeline.rows.sole()?;
        self.row_ids().iter().position(|r| r == id)
    }

    /// The steps' marks, less the build error of the running tool's body that has no input yet.
    fn marks(&self, doc: &serde_json::Map<String, serde_json::Value>, cx: &App) -> Vec<Marks> {
        let v = self.viewport.read(cx);
        let running = v.running().map(|r| r.feature.as_str());
        let waiting = |id: &str| {
            Some(id) == running
                && steps::features(doc).into_iter().find(|f| steps::id_of(f) == id).is_some_and(crate::plugins::waiting)
        };
        let issues: Vec<FeatureIssue> =
            v.feature_issues().iter().filter(|i| !waiting(&i.feature_id)).cloned().collect();
        let mut marks = chips::marks(doc, &issues);
        let unbuilt = v.unbuilt_steps();
        for (m, id) in marks.iter_mut().zip(steps::ids(doc)) {
            m.unbuilt = unbuilt.contains(&id);
        }
        marks
    }

    /// Picks the next failed step in turn, as jumpToNextError.
    fn next_failed(&mut self, cx: &mut Context<Self>) {
        let doc = self.timeline.doc.clone();
        let marks = self.marks(&doc, cx);
        let failed: Vec<String> =
            steps::ids(&doc).into_iter().zip(marks).filter(|(_, m)| m.failed.is_some()).map(|(id, _)| id).collect();
        if failed.is_empty() {
            return;
        }
        let id = failed[self.timeline.err_cycle % failed.len()].clone();
        self.timeline.err_cycle += 1;
        self.pick_opened(id, cx);
        cx.notify();
    }
}

fn step_button(i: usize, name: SharedString, tip: Option<SharedString>) -> Stateful<Div> {
    div()
        .id(("step", i))
        .role(Role::Button)
        .aria_label(name.clone())
        .tooltip(crate::ui::tooltip::text(tip.unwrap_or(name)))
}

/// The rename or note field of a row, `.t-rename` in TimelineBar.vue.
fn row_field(t: &Theme, input: &Entity<InputState>, cx: &mut Context<Shell>) -> Div {
    div()
        .h(px(compact::press(26.)))
        .px(px(S_2))
        .flex()
        .items_center()
        .rounded(px(R_LG))
        .squircle()
        .bg(t.field_bg)
        .border_1()
        .border_color(t.accent)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
            if ev.keystroke.key == "escape" {
                this.close_field(false, window, cx);
                cx.stop_propagation();
            }
        }))
        .child(Input::new(input).appearance(false).bordered(false).focus_bordered(false).text_size(px(FS_BODY)).p_0())
}

/// The rollback marker, between the last step that is played and the first that is not.
fn marker(t: &Theme) -> Div {
    div()
        .debug_selector(|| "history-marker".into())
        .h(px(14.))
        .flex_none()
        .relative()
        .mx(px(2.))
        .child(div().absolute().left_0().right_0().top(px(6.)).h(px(2.)).rounded(px(R_PILL)).bg(t.accent))
        .child(div().absolute().left_0().top(px(2.)).w(px(13.)).h(px(10.)).rounded(px(R_MARK)).squircle().bg(t.accent))
}

/// `.suppressed` comes after `.rolled` in _timeline.scss, so a suppressed step past the marker shows at 0.6.
fn step_opacity(rolled: bool, suppressed: bool) -> f32 {
    if suppressed {
        0.6
    } else if rolled {
        0.38
    } else {
        1.
    }
}

/// A parameter value without trailing zeros, as the Vue fields print it.
pub(super) fn format_value(v: f64) -> String {
    if !v.is_finite() {
        return v.to_string();
    }
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0" } else { s }.to_string()
}

#[cfg(test)]
#[path = "history_name_tests.rs"]
mod name_tests;

#[cfg(test)]
mod tests {
    use super::{format_value, step_opacity};

    #[test]
    fn values_drop_trailing_zeros() {
        assert_eq!(format_value(10.), "10");
        assert_eq!(format_value(2.5), "2.5");
        assert_eq!(format_value(0.125), "0.125");
        assert_eq!(format_value(-2.5), "-2.5");
        assert_eq!(format_value(0.0004), "0");
        assert_eq!(format_value(-0.0004), "0");
        assert_eq!(format_value(f64::NAN), "NaN");
    }

    #[test]
    fn suppressed_outranks_rolled_back_as_in_the_vue_cascade() {
        assert_eq!(step_opacity(true, false), 0.38);
        assert_eq!(step_opacity(true, true), 0.6);
        assert_eq!(step_opacity(false, true), 0.6);
        assert_eq!(step_opacity(false, false), 1.);
    }
}
