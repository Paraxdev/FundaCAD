//! The Parameters section of the Items panel, FundaCAD 1's ExtraParameters ParametersSection.vue: a folder with the
//! count of user parameters, a box for each plain number and an fx row for each one an expression drives.

use std::collections::HashMap;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::Input;

use super::Shell;
use crate::i18n::{self, tr};
use crate::inspector::Kind;
use crate::items;
use crate::plugins::extra_params::{self, model};
use crate::theme::{Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_MICRO, FS_SMALL, R_PILL, S_1, S_2, W_SEMIBOLD};
use crate::ui::{icon, icon_button, text};

const KEY: &str = "Parameters";
const FIELD: &str = "param:";
const ROW: f32 = 33.;

pub(super) fn is_param(key: &str) -> bool {
    key.starts_with(FIELD)
}

/// Where the section goes among the Items rows: after the Origin folder and its planes, as FundaCAD 1 lists it.
pub(super) fn insert_at(nodes: &[items::Node]) -> usize {
    const BEFORE: [&str; 3] = ["f:Origin", "f:Planes", "f:Datums"];
    nodes.iter().position(|n| n.depth == 0 && !BEFORE.contains(&n.k.as_str())).unwrap_or(nodes.len())
}

/// A value as its box shows it in a language that writes `mark`.
pub(super) fn shown(value: f64, mark: char) -> String {
    i18n::show_stored(&model::spell(value), mark)
}

/// The fx row's figure: four places at most, trailing zeros dropped, as `Number(v.toFixed(4))`.
pub(super) fn fx_text(value: f64, unit: &str) -> String {
    let v = shown((value * 1e4).round() / 1e4, i18n::decimal_mark());
    if unit.is_empty() {
        format!("fx {v}")
    } else {
        format!("fx {v} {unit}")
    }
}

impl Shell {
    pub(super) fn param_section(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !crate::plugins::enabled(cx, extra_params::ID) {
            return Vec::new();
        }
        let Some(doc) = self.source.clone() else { return Vec::new() };
        let groups = model::tune_groups(&doc);
        let failing: Vec<model::CheckResult> = model::check_results(&doc).into_iter().filter(|r| !r.ok).collect();
        let count: usize = groups.iter().map(|g| g.rows.len()).sum();
        if count == 0 && model::configurations(&doc).is_empty() {
            return Vec::new();
        }
        let collapsed = self.items.collapse.is_collapsed(KEY);
        let mut out = vec![self.param_head(t, collapsed, !failing.is_empty(), count, cx)];
        if collapsed {
            return out;
        }
        for r in &failing {
            let ink: Hsla = if r.error_level { t.error.into() } else { rgb(0xd2a83b).into() };
            out.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .py(px(S_1))
                    .pl(px(items::row_indent(1)))
                    .pr(px(8.))
                    .text_color(ink)
                    .child(icon("warning", 12., ink))
                    .child(text(t, FS_SMALL).min_w_0().text_color(ink).child(r.message.clone()))
                    .into_any_element(),
            );
        }
        for g in &groups {
            let depth = if let Some(id) = &g.id {
                let key = format!("{KEY}:{id}");
                let shut = self.items.collapse.is_collapsed(&key);
                out.push(self.param_group(t, &key, &g.name, shut, cx));
                if shut {
                    continue;
                }
                2
            } else {
                1
            };
            for r in &g.rows {
                out.push(self.param_row(t, r, depth, window, cx));
            }
        }
        out
    }

    fn param_head(&self, t: &Theme, collapsed: bool, warn: bool, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let setup = icon_button(t, "params-setup", "properties", 22., 14., t.text_mute)
            .debug_selector(|| "params-setup".into())
            .tooltip(crate::ui::tooltip::text(i18n::t("extraParams.title.setup")))
            .on_click(|_, window, cx| {
                cx.stop_propagation();
                crate::commands::run("parameter-setup", window, cx);
            });
        div()
            .id("row-f:Parameters")
            .flex_none()
            .h(px(ROW))
            .flex()
            .items_center()
            .pl(px(items::folder_indent(0)))
            .pr(px(6.))
            .gap(px(8.))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .on_click(cx.listener(|this, _, _, cx| {
                this.items.collapse.toggle(KEY);
                cx.notify();
            }))
            .child(caret(t, collapsed))
            .child(icon("parameters", 14., t.text_dim))
            .child(
                text(t, FS_BODY)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(W_SEMIBOLD)
                    .text_color(t.text)
                    .child(i18n::t("items.folder.parameters")),
            )
            .when(warn, |d| d.child(icon("warning", 13., rgb(0xd2a83b))))
            .child(setup)
            .child(
                text(t, FS_MICRO)
                    .font_weight(W_SEMIBOLD)
                    .flex_none()
                    .min_w(px(20.))
                    .h(px(16.))
                    .px(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(R_PILL))
                    .bg(t.raised)
                    .text_color(t.text_dim)
                    .child(count.to_string()),
            )
            .into_any_element()
    }

    fn param_group(&self, t: &Theme, key: &str, name: &str, collapsed: bool, cx: &mut Context<Self>) -> AnyElement {
        let toggle = key.to_owned();
        div()
            .id(SharedString::from(format!("row-{key}")))
            .flex_none()
            .h(px(ROW))
            .flex()
            .items_center()
            .pl(px(items::folder_indent(1)))
            .gap(px(8.))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.items.collapse.toggle(&toggle);
                cx.notify();
            }))
            .child(caret(t, collapsed))
            .child(text(t, FS_BODY).min_w_0().truncate().text_color(t.text).child(name.to_owned()))
            .into_any_element()
    }

    fn param_row(
        &mut self,
        t: &Theme,
        r: &model::Row,
        depth: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name_ink: Hsla = if r.problem.is_some() { t.error.into() } else { t.text_dim.into() };
        let name = div()
            .id(SharedString::from(format!("param-name-{}", r.name)))
            .debug_selector(|| format!("param-name-{}", r.name))
            .flex_none()
            .w(relative(0.38))
            .min_w_0()
            .truncate()
            .text_color(name_ink)
            .tooltip(crate::ui::tooltip::text(r.name.clone()))
            .child(r.name.clone());
        let value: AnyElement = if !r.editable {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(t.text_mute)
                .child(fx_text(r.value, r.unit))
                .into_any_element()
        } else if r.control == model::Control::Toggle {
            let (n, on) = (r.name.clone(), r.value != 0.);
            crate::plugins::manager::switch(t, SharedString::from(format!("param-{}", r.name)), on)
                .on_click(cx.listener(move |this, _, _, cx| this.param_set(n.clone(), if on { 0. } else { 1. }, cx)))
                .into_any_element()
        } else {
            let key = format!("{FIELD}{}", r.name);
            let input = self.field(&key, &shown(r.value, i18n::decimal_mark()), window, cx);
            let problem = self.inspector_problem(&key);
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div().debug_selector(|| format!("param-box-{}", r.name)).flex_1().min_w_0().child(
                        Input::new(&input)
                            .text_size(px(FS_SMALL))
                            .when(problem.is_some(), |i| i.border_color(t.error).focus_bordered(false)),
                    ),
                )
                .when(!r.unit.is_empty(), |d| d.child(text(t, FS_SMALL).text_color(t.text_mute).child(r.unit)))
                .into_any_element()
        };
        let problem = self.inspector_problem(&format!("{FIELD}{}", r.name));
        let row = text(t, FS_BODY)
            .flex_none()
            .h(px(ROW))
            .flex()
            .items_center()
            .gap(px(6.))
            .pl(px(items::row_indent(depth)))
            .pr(px(8.))
            .child(name)
            .child(value);
        let Some(why) = problem else { return row.into_any_element() };
        let why = text(t, FS_SMALL)
            .debug_selector(|| "param-problem".into())
            .pl(px(items::row_indent(depth)))
            .pr(px(S_2))
            .pb(px(S_1))
            .text_color(t.error)
            .child(why);
        div().flex_none().flex().flex_col().child(row).child(why).into_any_element()
    }

    fn param_set(&mut self, name: String, value: f64, cx: &mut Context<Self>) {
        let label = tr!("extraParams.step.set", name = &name);
        let n = name.clone();
        let done = self
            .viewport
            .update(cx, |v, cx| v.edit_step(None, Some(label), move |d| model::set_value(d, &n, value), cx));
        if let Err(why) = done {
            crate::overlay::toast(cx, crate::overlay::Toast::error(format!("{name}: {why}")));
        }
    }

    /// Another document's parameters may share names, so no box carries over, nor what was typed in it.
    pub(super) fn drop_param_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keys: Vec<String> = self.fields.keys().filter(|k| is_param(k)).cloned().collect();
        for key in keys {
            if self.fields.remove(&key).is_some_and(|f| f.input.focus_handle(cx).is_focused(window)) {
                window.focus(&self.focus, cx);
            }
            self.forget_problem(&key);
        }
    }

    /// Shows the values a document change made in their boxes. What was typed or refused stays while its own value is
    /// the same: a click can change the document, or draw again, before the box it left hears its blur.
    pub(super) fn sync_param_boxes(
        &mut self,
        was: &HashMap<String, String>,
        now: &HashMap<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (key, text) in now {
            let Some(input) = self.fields.get(key).map(|f| f.input.clone()) else { continue };
            let held = input.read(cx).value().to_string();
            let old = was.get(key);
            let typed = old != Some(&held);
            if typed && (old == Some(text) || input.focus_handle(cx).is_focused(window)) {
                continue;
            }
            self.forget_problem(key);
            if held != *text {
                input.update(cx, |i, cx| i.set_value(text.clone(), window, cx));
            }
        }
    }

    /// The boxes' texts, so a document change keeps them rather than dropping them as stale.
    pub(super) fn param_texts(&self, cx: &App) -> HashMap<String, String> {
        if !crate::plugins::enabled(cx, extra_params::ID) {
            return HashMap::new();
        }
        let Some(doc) = self.source.as_ref() else { return HashMap::new() };
        let mark = i18n::decimal_mark();
        model::tune_groups(doc)
            .into_iter()
            .flat_map(|g| g.rows)
            .filter(|r| r.editable && r.control != model::Control::Toggle)
            .map(|r| (format!("{FIELD}{}", r.name), shown(r.value, mark)))
            .collect()
    }

    /// Sets what was typed in a parameter's box, or keeps it with the reason it was refused.
    pub(super) fn param_commit(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(name) = key.strip_prefix(FIELD) else { return false };
        let Some(field) = self.fields.get(key) else { return true };
        let typed = field.input.read(cx).value().to_string();
        let doc = self.viewport.read(cx).doc().cloned().unwrap_or_default();
        let Some(row) = model::tune_groups(&doc).into_iter().flat_map(|g| g.rows).find(|r| r.name == name) else {
            return true;
        };
        let kind = match row.unit {
            "mm" => Kind::Length,
            "°" => Kind::Angle,
            _ => Kind::Count,
        };
        match crate::inspector::parse(kind, &typed) {
            Ok(v) if v != row.value => self.param_set(name.to_owned(), v, cx),
            Ok(_) => {}
            Err(why) => {
                self.set_problem(key, why);
                cx.notify();
                return true;
            }
        }
        self.forget_problem(key);
        let doc = self.viewport.read(cx).doc().cloned().unwrap_or_default();
        let now = model::tune_groups(&doc)
            .into_iter()
            .flat_map(|g| g.rows)
            .find(|r| r.name == name)
            .map_or(row.value, |r| r.value);
        if let Some(f) = self.fields.get(key) {
            f.input.update(cx, |i, cx| i.set_value(shown(now, i18n::decimal_mark()), window, cx));
        }
        true
    }
}

fn caret(t: &Theme, collapsed: bool) -> Div {
    div().size(px(14.)).flex_none().flex().items_center().justify_center().child(icon(
        if collapsed { "caretRight" } else { "caretDown" },
        12.,
        t.text_mute,
    ))
}
