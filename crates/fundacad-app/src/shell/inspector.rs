//! The open History step's rows, as FeatureProperties.vue: the build note, what the feature is applied to, its
//! choices, switches and numbers. Every change is one undo step through the viewport.

use std::collections::{HashMap, HashSet};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::Input;
use serde_json::Value;

use super::history::format_value;
use super::text_fonts;
use super::Shell;
use crate::document::Param;
use crate::files::dialog::file_dialog;
use crate::i18n::{self, tr};
use crate::inspector::{self as model, ChoiceRow, Kind, NumRow, Row, Rule};
use crate::motion::{self, mix, Transition};
use crate::theme::{inner_radius, Theme, FLOAT_CHIP_RADIUS, FS_SMALL, R_LG, R_PILL, S_0, S_1, S_2, S_3};
use crate::ui::field::Check;
use crate::ui::tokens::{line_normal, BORDER, FS_11, PARAM_VALUE_W};
use crate::ui::{self, compact, icon, reach, text, tooltip, Select};

#[derive(Default)]
pub(super) struct Ui {
    /// The choice whose options are listed, as `feature:field`.
    pub(super) open_choice: Option<String>,
    /// Why a typed value was refused, by `Target::key`.
    problems: HashMap<String, String>,
    /// The decimal mark the fields were last written with.
    pub(super) mark: Option<char>,
}

/// Before a document is open the step's own values stand in, edited by the shell's plain commit.
fn param_row(p: &Param) -> Row {
    let kind = match p.unit {
        "mm" => Kind::Length,
        "°" => Kind::Angle,
        _ => Kind::Count,
    };
    Row::Number(NumRow {
        field: p.label.to_string(),
        label: p.label.to_string(),
        kind,
        rule: Rule::default(),
        value: Some(p.value),
        expr: p.expr.as_ref().map(|e| e.to_string()),
        target: p.target.clone(),
    })
}

/// The field key of a text row of feature `id`.
pub(in crate::shell) fn text_key(id: &str, field: &str) -> String {
    format!("text:{id}:{field}")
}

/// The field key of a row that takes typing.
fn typed_key(n: &NumRow) -> Option<String> {
    n.target.as_ref().filter(|_| n.expr.is_none()).map(|t| t.key())
}

/// Whether a typed value is the value there is, so committing it would add an empty undo step.
pub(super) fn unchanged(current: Option<f64>, typed: f64) -> bool {
    current.is_some_and(|c| (c - typed).abs() < 1e-9)
}

fn shown(n: &NumRow) -> String {
    n.value.map(|v| crate::i18n::show_stored(&format_value(v), crate::i18n::decimal_mark())).unwrap_or_default()
}

/// What is wrong with a step, tinted and with its sign.
pub(super) fn note_line(t: &Theme, words: String, warning: bool) -> Div {
    let c = if warning { t.warn } else { t.error };
    div()
        .flex()
        .items_start()
        .gap(px(S_2))
        .px(px(S_2))
        .py(px(S_1 + S_0))
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .bg(c.fade(0.12))
        .child(icon(if warning { "warning" } else { "error" }, 14., c).flex_none().mt(px(1.)))
        .child(text(t, FS_SMALL).flex_1().min_w_0().text_color(t.text).child(words))
}

impl Shell {
    /// The open step's feature id and rows.
    fn open_rows(&self, cx: &App) -> Option<(String, Vec<Row>)> {
        if let (Some(id), Some(doc)) = (self.tool_feature(cx), &self.source) {
            let rows = self.tool_rows(doc, &id, cx);
            return Some((id, rows));
        }
        let f = &self.doc.features[self.open_step()?];
        let v = self.viewport.read(cx);
        let mut rows = match &self.source {
            Some(doc) => model::rows(doc, &f.id, v.feature_issues()),
            None => f.params.iter().map(param_row).collect(),
        };
        if let Some(text) = v.value_refusal(&f.id) {
            rows.insert(0, Row::Note { text, warning: false });
        }
        super::text_fonts::rows(&mut rows, v.fonts());
        Some((f.id.clone(), rows))
    }

    fn open_number(&self, key: &str, cx: &App) -> Option<NumRow> {
        self.open_rows(cx)?.1.into_iter().find_map(|r| match r {
            Row::Number(n) if typed_key(&n).as_deref() == Some(key) => Some(n),
            _ => None,
        })
    }

    pub(super) fn set_problem(&mut self, key: &str, why: String) {
        self.inspector.problems.insert(key.to_string(), why);
    }

    pub(super) fn forget_problem(&mut self, key: &str) {
        self.inspector.problems.remove(key);
    }

    /// Closes the choice list drawn now, false when none is: one left open on a folded step shows nothing.
    pub(super) fn close_choice(&mut self, cx: &App) -> bool {
        let Some(key) = self.inspector.open_choice.as_deref() else { return false };
        let history = self.view_ctl.history_shown() && self.viewport.read(cx).sketch_rail().is_none();
        let shown = (history || self.tool_feature(cx).is_some())
            && self.open_rows(cx).is_some_and(|(id, rows)| {
                rows.iter().any(|r| matches!(r, Row::Choice(c) if format!("{id}:{}", c.field) == key))
            });
        if shown {
            self.inspector.open_choice = None;
        }
        shown
    }

    pub(super) fn ensure_inspector_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(feature = "shot")]
        {
            // FUNDA_OPEN_STEP=<index> opens a History step for a screenshot, once the document is read.
            static OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if self.source.is_some() && !OPENED.load(std::sync::atomic::Ordering::Relaxed) {
                if let Some(i) = std::env::var("FUNDA_OPEN_STEP").ok().and_then(|s| s.parse::<usize>().ok()) {
                    if let Some(id) = self.row_ids().get(i).cloned() {
                        OPENED.store(true, std::sync::atomic::Ordering::Relaxed);
                        self.timeline.rows = crate::timeline::rows::Rows { keys: vec![id.clone()], anchor: Some(id) };
                    }
                }
            }
        }
        for (key, value) in self.text_row_texts(cx) {
            self.field(&key, &value, window, cx);
        }
        let rows = self.open_rows(cx).map(|(_, rows)| rows).unwrap_or_default();
        if rows.iter().any(|r| matches!(r, Row::Choice(c) if c.field == text_fonts::FONT)) {
            self.viewport.update(cx, |v, cx| v.text_fonts(cx));
        }
        let mark = crate::i18n::decimal_mark();
        let remark = self.inspector.mark.replace(mark).is_some_and(|m| m != mark);
        if remark {
            for (key, text) in self.param_texts(cx) {
                let Some(f) = self.fields.get(&key).filter(|_| !self.inspector.problems.contains_key(&key)) else {
                    continue;
                };
                f.input.update(cx, |i, cx| i.set_value(text, window, cx));
            }
        }
        let mut keys = HashSet::new();
        for row in rows {
            let Row::Number(n) = row else { continue };
            let Some(key) = typed_key(&n) else { continue };
            let text = shown(&n);
            let input = self.field(&key, &text, window, cx);
            if remark {
                input.update(cx, |i, cx| i.set_value(text.clone(), window, cx));
            }
            if input.read(cx).value() == text {
                self.inspector.problems.remove(&key);
            }
            keys.insert(key);
        }
        self.inspector
            .problems
            .retain(|k, _| keys.contains(k) || super::items_params::is_param(k) || super::sketch_lists::is_dim(k));
    }

    /// Checks what was typed into an open step's number, false when the row is not the inspector's.
    /// The running extrude's depth or taper row, or a rib's thickness, behind `key`, with the field's name: the values FC1's value box
    /// previews while typed and steps with Up and Down.
    fn live_row(&self, key: &str, cx: &App) -> Option<(NumRow, String)> {
        let id = self.tool_feature(cx)?;
        let v = self.viewport.read(cx);
        let f = crate::tools::feature(v.doc()?, &id)?;
        let thin = f.get("thin").and_then(Value::as_bool) == Some(true);
        let live: &[&str] = match f.get("type").and_then(Value::as_str) {
            Some("extrude") if !thin => &["distance", "taper"],
            Some("rib") => &["thickness"],
            Some("pipe") => &["diameter"],
            _ => return None,
        };
        let n = self.open_number(key, cx)?;
        let Some(crate::document::Target::Field { feature, key: field }) = n.target.clone() else { return None };
        (feature == id && live.contains(&field.as_str())).then_some((n, field))
    }

    /// As extrudeTool.ts onTypedDistance, an extrude's depth and taper show on the model while they are typed, before
    /// Enter. A value that does not read yet leaves the last one standing.
    pub(super) fn typed_live(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some((n, _)) = self.live_row(key, cx) else { return };
        let (Some(input), Some(target)) = (self.fields.get(key), n.target.clone()) else { return };
        let typed = input.input.read(cx).value().to_string();
        let Ok(value) = model::parse(n.kind, &typed) else { return };
        if model::value_problem(&n.label, n.rule, value).is_some() || unchanged(n.value, value) {
            return;
        }
        let _ = self.viewport.update(cx, |v, cx| v.edit(move |d| model::set_number(d, &target, value), cx));
    }

    /// dimInput.ts stepField: Up and Down move the depth by the arrow's move step and the angle by a degree, a tenth of
    /// either with Shift, Page Up and Page Down ten steps. A step out of range is refused and changes nothing.
    pub(super) fn popup_step(
        &mut self,
        key: &str,
        by: i32,
        fine: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((n, field)) = self.live_row(key, cx) else { return false };
        let step = match field.as_str() {
            "distance" => match self.viewport.read(cx).extrude_depth_step(fine) {
                Some(s) => s,
                None => return false,
            },
            _ if fine => 0.1,
            _ => 1.0,
        };
        let Some(input) = self.fields.get(key).map(|f| f.input.clone()) else { return false };
        let typed = input.read(cx).value().to_string();
        let value = if typed.trim().is_empty() { Ok(0.0) } else { model::parse(n.kind, &typed) };
        let Ok(value) = value else { return false };
        let next = super::value_popup::tools::step_value(value, step, by);
        if let Some(why) = model::value_problem(&n.label, n.rule, next) {
            self.inspector.problems.insert(key.to_string(), why);
            cx.notify();
            return true;
        }
        self.inspector.problems.remove(key);
        let text = i18n::show_stored(&format_value(next), i18n::decimal_mark());
        input.update(cx, |i, cx| {
            i.set_value(text, window, cx);
            i.select_all(window, cx);
        });
        self.viewport.update(cx, |v, _| v.field_typed(key));
        self.typed_live(key, cx);
        true
    }

    /// What each number row of the open step or running tool that takes typing shows, by its field key.
    pub(super) fn number_row_texts(&self, cx: &App) -> Vec<(String, String)> {
        let rows = self.open_rows(cx).map(|(_, rows)| rows).unwrap_or_default();
        rows.iter()
            .filter_map(|r| match r {
                Row::Number(n) => Some((typed_key(n)?, shown(n))),
                _ => None,
            })
            .collect()
    }

    /// What each text row of the open step or running tool holds, by its field key.
    pub(super) fn text_row_texts(&self, cx: &App) -> Vec<(String, String)> {
        let Some((id, rows)) = self.open_rows(cx) else { return Vec::new() };
        rows.into_iter()
            .filter_map(|r| match r {
                Row::Text { field, value, .. } => Some((text_key(&id, field), value)),
                _ => None,
            })
            .collect()
    }

    /// Writes a typed text row, an empty one refused as textOnFaceTool.ts commit, true when `key` is a text row's.
    fn text_commit(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some((id, rows)) = self.open_rows(cx) else { return false };
        let Some((field, value)) = rows.into_iter().find_map(|r| match r {
            Row::Text { field, value, .. } if text_key(&id, field) == key => Some((field, value)),
            _ => None,
        }) else {
            return false;
        };
        let Some(input) = self.fields.get(key) else { return true };
        let typed = input.input.read(cx).value().to_string();
        if typed.trim().is_empty() {
            self.inspector.problems.insert(key.to_string(), i18n::t("tool.textOnFace.typeSome"));
            cx.notify();
            return true;
        }
        self.inspector.problems.remove(key);
        if typed != value {
            self.apply_option(id, field, Value::String(typed), cx);
        }
        true
    }

    pub(super) fn inspector_commit(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.source.is_none() {
            return false;
        }
        if self.text_commit(key, cx) {
            return true;
        }
        let Some(n) = self.open_number(key, cx) else { return false };
        let Some(field) = self.fields.get(key) else { return true };
        let typed = field.input.read(cx).value().to_string();
        if typed.trim() == shown(&n) {
            self.inspector.problems.remove(key);
            return true;
        }
        let Some(target) = n.target.clone() else { return true };
        let (value, formula) = match n.parse_edit(&typed) {
            Ok(edit) => edit,
            Err(why) => {
                self.inspector.problems.insert(key.to_string(), why);
                cx.notify();
                return true;
            }
        };
        self.inspector.problems.remove(key);
        if formula.is_none() && unchanged(n.value, value) {
            let text = shown(&n);
            field.input.update(cx, |i, cx| i.set_value(text, window, cx));
            cx.notify();
            return true;
        }
        let id = self.open_rows(cx).map(|(id, _)| id);
        let step = id.as_ref().map(|id| crate::timeline::labels::name_of(&self.timeline.doc, id));
        let label = step.map(|s| tr!("sketch.name.of", label = &n.label, subject = s));
        let (adjusted, value) = super::offset_total::untotal(target.clone(), value, self.offset_thickness(cx));
        let (adjusted, value) = super::radial_size::unsize(adjusted, value, self.radial_size(cx));
        let move_typed = super::move_scale::typed_of(&target);
        let axis = super::move_scale::axis_of(&target);
        let let_go = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let noted = let_go.clone();
        let hole = super::hole_offset::axis_of(&target);
        let freeform = super::freeform_panel::key_of(&target);
        let own = move_typed.is_some() || axis.is_some() || hole.is_some() || freeform.is_some();
        if formula.is_some() && (adjusted != target || own) {
            self.inspector.problems.insert(key.to_string(), i18n::t("field.problem.noExpressionHere"));
            cx.notify();
            return true;
        }
        let binding = formula.is_some();
        let kind = n.kind;
        let edited = self.viewport.update(cx, |v, cx| match (move_typed, axis) {
            _ if freeform.is_some() => super::freeform_panel::set(v, freeform.unwrap_or_default(), value, cx),
            _ if hole.is_some() => v.set_hole_offset(hole.unwrap_or_default(), value, cx),
            (Some(which), _) => v.set_move_typed(which, value, cx),
            (_, Some(k)) => v.set_move_factor(k, value, cx),
            _ => {
                let set = move |d: &mut _| {
                    let names = model::apply_edit(d, &adjusted, kind, &typed, value, formula.as_ref())?;
                    *noted.lock().unwrap_or_else(|e| e.into_inner()) = names;
                    Ok(())
                };
                let failing = v.failing();
                let r = v.edit_step(None, label, set, cx).map(|revision| {
                    if let Some((revision, id)) = revision.zip(id.clone()) {
                        v.watch_value(id, revision, failing);
                    }
                });
                let names = std::mem::take(&mut *let_go.lock().unwrap_or_else(|e| e.into_inner()));
                if let Some(line) = crate::sketch::solve::let_go_line(&names) {
                    v.say(line, cx);
                }
                r
            }
        });
        match edited {
            // Kept as typed, as moveTool.ts flags it, so a handle grabbed next and Enter enter it then.
            Err(why) if move_typed.is_some() || binding => {
                self.inspector.problems.insert(key.to_string(), why);
                cx.notify();
                return true;
            }
            Err(why) => {
                log::info!("the edit was not applied: {why}");
                self.viewport.update(cx, |v, cx| v.say(why, cx));
            }
            Ok(()) => {}
        }
        self.sync(window, cx);
        let text = self.open_number(key, cx).map(|n| shown(&n)).unwrap_or_default();
        if let Some(field) = self.fields.get(key) {
            field.input.update(cx, |i, cx| i.set_value(text, window, cx));
        }
        true
    }

    /// What the field `key` shows for the open step or running tool, None when neither has that row.
    pub(super) fn inspector_text(&self, key: &str, cx: &App) -> Option<String> {
        let text = || self.text_row_texts(cx).into_iter().find_map(|(k, v)| (k == key).then_some(v));
        self.open_number(key, cx).map(|n| shown(&n)).or_else(text)
    }

    /// Why what was typed into the field `key` was refused.
    pub(super) fn inspector_problem(&self, key: &str) -> Option<String> {
        self.inspector.problems.get(key).cloned()
    }

    pub(super) fn apply_option(&mut self, id: String, field: &'static str, value: Value, cx: &mut Context<Self>) {
        let edited = self.viewport.update(cx, |v, cx| {
            if field == "operation" && v.running().is_some_and(|t| t.feature == id) {
                v.pin_operation();
            }
            v.edit(move |d| model::set_option(d, &id, field, &value), cx)
        });
        if let Err(why) = edited {
            log::info!("the change was not applied: {why}");
            self.viewport.update(cx, |v, cx| v.say(why, cx));
        }
        cx.notify();
    }

    /// `.timeline-props`: the rows of the open step, indented under it.
    pub(super) fn inspector(&self, t: &Theme, i: usize, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        if self.open_step() != Some(i) || self.tool_feature(cx).is_some() {
            return None;
        }
        let (id, rows) = self.open_rows(cx)?;
        if rows.is_empty() {
            return None;
        }
        let rows: Vec<AnyElement> = rows.iter().map(|r| self.row(t, &id, r, window, cx)).collect();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(S_2))
                .ml(px(S_3))
                .mb(px(S_2))
                .py(px(S_2))
                .pr(px(S_2))
                .pl(px(S_3))
                .flex_none()
                .border_l_1()
                .border_color(t.line)
                .children(rows),
        )
    }

    pub(super) fn row(&self, t: &Theme, id: &str, row: &Row, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let name = match row {
            Row::Choice(c) => c.field,
            Row::Number(n) => &n.field,
            Row::Toggle { field, .. } | Row::Text { field, .. } | Row::File { field, .. } => field,
            Row::Target { label, .. } => label.trim_start_matches("field."),
            Row::Readout(_) | Row::Note { .. } | Row::Repeats { .. } => return self.row_drawn(t, id, row, window, cx),
        };
        let el = self.row_drawn(t, id, row, window, cx);
        match crate::guide::spots::here(format!("prop:{name}"), None) {
            Some(spot) => div().relative().child(el).child(spot).into_any_element(),
            None => el,
        }
    }

    fn row_drawn(&self, t: &Theme, id: &str, row: &Row, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        match row {
            Row::Readout(words) => text(t, FS_SMALL).text_color(t.text_mute).child(words.clone()).into_any_element(),
            Row::Note { text: words, warning } => note_line(t, words.clone(), *warning).into_any_element(),
            Row::Repeats { names } => line(t, &i18n::t("field.features"), value(t, names, false)).into_any_element(),
            Row::Target { label, text: words, empty } => {
                self.target_row(t, id, label, line(t, &i18n::t(label), value(t, words, *empty)), cx)
            }
            Row::Choice(c) => self.choice(t, id, c, cx).into_any_element(),
            Row::Toggle { field, label, on } => {
                let (id, field, on) = (id.to_string(), *field, *on);
                let switch = switch(t, ElementId::Name(format!("toggle:{id}:{field}").into()), on).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.apply_option(id.clone(), field, Value::Bool(!on), cx);
                    }),
                );
                line(t, &i18n::t(label), switch).into_any_element()
            }
            Row::Number(n) => self.number(t, n, window, cx).into_any_element(),
            Row::Text { field, label, value } => self.text_row(t, id, field, label, value, window, cx),
            Row::File { field, label, path, filter } => {
                let shown = path.as_deref().map(file_name).unwrap_or_else(|| i18n::t("field.noFile"));
                let (id, field, filter) = (id.to_string(), *field, *filter);
                let button = text(t, FS_SMALL)
                    .id(ElementId::Name(format!("file:{id}:{field}").into()))
                    .w(px(120.))
                    .h(px(compact::press(32.)))
                    .flex_none()
                    .px(px(S_3))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .rounded(px(R_LG))
                    .squircle()
                    .bg(t.field_bg)
                    .border_1()
                    .border_color(t.field_edge)
                    .cursor_pointer()
                    .text_color(if path.is_some() { t.text } else { t.text_mute })
                    .child(div().truncate().child(shown))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let dialog = file_dialog(window).add_filter(i18n::t(filter.0), filter.1);
                        let id = id.clone();
                        let viewport = this.viewport.clone();
                        let opened = viewport.read(cx).opened();
                        cx.spawn(async move |this, cx| {
                            let Some(picked) = dialog.pick_file().await else { return };
                            let path = Value::String(picked.path().to_string_lossy().into_owned());
                            let _ = this.update(cx, |this, cx| {
                                if viewport.read(cx).opened() == opened {
                                    this.apply_option(id, field, path, cx);
                                }
                            });
                        })
                        .detach();
                    }));
                line(t, &i18n::t(label), button).into_any_element()
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text_row(
        &self,
        t: &Theme,
        id: &str,
        field: &str,
        label: &str,
        value: &str,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let key = text_key(id, field);
        let input = self.fields.get(&key).map(|f| f.input.clone());
        let focused = input.as_ref().is_some_and(|i| i.focus_handle(cx).is_focused(window));
        let probe = input.as_ref().map(|i| reach::Probe(i.focus_handle(cx)));
        let shown = match input {
            Some(input) => div()
                .flex_1()
                .min_w_0()
                .child(
                    Input::new(&input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .text_size(px(FS_SMALL))
                        .p_0(),
                )
                .into_any_element(),
            None => div().min_w_0().truncate().child(value.to_string()).into_any_element(),
        };
        let problem = self.inspector.problems.get(&key).cloned();
        let check = if problem.is_some() { Check::Error } else { Check::Fine };
        let field_id = SharedString::from(format!("inspector-text:{key}"));
        let field = text(t, FS_SMALL)
            .id(field_id.clone())
            .flex_1()
            .min_w(px(120.))
            .h(px(compact::press(32.)))
            .px(px(S_3))
            .flex()
            .items_center()
            .rounded(px(R_LG))
            .squircle()
            .border_1()
            .relative()
            .child(shown)
            .children(probe);
        let field = motion::toggle(field_id, focused, field, crate::ui::field::paint(t, check));
        div()
            .flex()
            .flex_col()
            .gap(px(S_1))
            .child(line(t, &i18n::t(label), field))
            .when_some(problem, |d, p| d.child(text(t, FS_SMALL).text_color(t.error).child(p)))
            .into_any_element()
    }

    fn feature_type(&self, id: &str) -> &str {
        let f = self.source.as_ref().and_then(|d| crate::tools::feature(d, id));
        f.and_then(|f| f.get("type")).and_then(Value::as_str).unwrap_or_default()
    }

    fn choice(&self, t: &Theme, id: &str, c: &ChoiceRow, cx: &mut Context<Self>) -> Div {
        let key = format!("{id}:{}", c.field);
        if c.field == text_fonts::FONT {
            let options = c.options.iter().map(|o| ui::Choice::new(o.value.clone(), o.label.clone())).collect();
            let (shell, id, field) = (cx.entity().downgrade(), id.to_string(), c.field);
            let select = Select::new(ElementId::Name(format!("choice:{key}").into()), options, c.current.clone())
                .on_change(move |to, _, cx| {
                    let (id, to) = (id.clone(), Value::String(to.to_string()));
                    let _ = shell.update(cx, |s, cx| s.apply_option(id, field, to, cx));
                });
            return line(t, &i18n::t(c.label), div().w(px(PARAM_VALUE_W)).flex_none().child(select));
        }
        let open = self.inspector.open_choice.as_deref() == Some(key.as_str());
        let current = c.options.iter().find(|o| o.value == c.current).map_or(c.current.as_str(), |o| o.label.as_str());
        let flip = key.clone();
        let button = text(t, FS_SMALL)
            .id(ElementId::Name(format!("choice:{key}").into()))
            .debug_selector(|| format!("choice:{key}"))
            .w(px(120.))
            .h(px(compact::press(32.)))
            .flex_none()
            .px(px(S_3))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(S_1))
            .rounded(px(R_LG))
            .squircle()
            .bg(t.field_bg)
            .border_1()
            .border_color(if open { t.accent } else { t.field_edge })
            .child(div().min_w_0().truncate().child(current.to_string()))
            .child(icon("caretDown", 12., t.text_mute).flex_none())
            .on_click(cx.listener(move |this, _, _, cx| {
                let ui = &mut this.inspector;
                ui.open_choice = if ui.open_choice.as_ref() == Some(&flip) { None } else { Some(flip.clone()) };
                cx.notify();
            }));
        let ty = self.feature_type(id);
        let about = model::tips::row(ty, c.field).map(i18n::t);
        let meaning = |value: &str| model::tips::option(ty, c.field, value).map(i18n::t);
        let head = line(t, &i18n::t(c.label), button)
            .id(ElementId::Name(format!("choice-row:{key}").into()))
            .when_some(about.clone().or_else(|| meaning(&c.current)), |d, tip| d.tooltip(tooltip::text(tip)));
        let row = div().flex().flex_col().gap(px(S_1)).child(head);
        if !open {
            return row;
        }
        // A finger does not hover, so the list spells the hints out for it.
        let spelled = crate::ui::touch_prompt();
        let hint = |words: String| {
            text(t, FS_11).whitespace_normal().line_height(line_normal(FS_11)).text_color(t.text_dim).child(words)
        };
        // Stands in for the popup menu fc2/commands brings, listed under the row until then.
        let options = c.options.iter().enumerate().map(|(n, o)| {
            let (id, field, value) = (id.to_string(), c.field, o.value.clone());
            let meaning = meaning(&o.value);
            let el = text(t, FS_SMALL)
                .id(ElementId::Name(format!("option:{key}:{n}").into()))
                .debug_selector(|| format!("option:{key}:{n}"))
                .px(px(S_2))
                .py(px(S_1))
                .rounded(px(inner_radius(FLOAT_CHIP_RADIUS, S_1 + BORDER)))
                .squircle()
                .text_color(t.text)
                .child(o.label.clone())
                .map(|d| match meaning {
                    Some(m) if spelled => d.child(hint(m).debug_selector(|| format!("option-hint:{key}:{n}"))),
                    Some(m) => d.tooltip(tooltip::text(m)),
                    None => d,
                });
            let bg = ElementId::Name(format!("option-bg:{key}:{n}").into());
            motion::row_bg(bg, el, o.value == c.current, t.hover_wash, t.accent_wash).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.inspector.open_choice = None;
                    this.apply_option(id.clone(), field, Value::String(value.clone()), cx);
                },
            ))
        });
        let list = div()
            .min_w(px(120.))
            .flex()
            .flex_col()
            .gap(px(S_0))
            .p(px(S_1))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .bg(t.raised)
            .border_1()
            .border_color(t.line)
            .when(spelled, |d| d.w_full().children(about.map(|a| hint(a).px(px(S_2)).py(px(S_1)))))
            .children(options);
        row.child(div().flex().justify_end().child(list))
    }

    fn number(&self, t: &Theme, n: &NumRow, window: &Window, cx: &App) -> Div {
        let key = typed_key(n);
        let input = key.as_ref().and_then(|k| self.fields.get(k)).map(|f| &f.input);
        let focused = input.is_some_and(|i| i.focus_handle(cx).is_focused(window));
        let label = text(t, FS_SMALL).flex_1().min_w_0().text_color(t.text_dim).map(|d| match n.expr {
            Some(_) => {
                d.flex().gap(px(3.)).child(div().italic().text_color(t.accent_hot).child("fx:")).child(n.label.clone())
            }
            None => d.child(n.label.clone()),
        });
        let probe = input.map(|i| reach::Probe(i.focus_handle(cx)));
        let shown = match (input, &n.expr) {
            (Some(input), None) => super::numpad::bind(div(), input, n.kind)
                .flex_1()
                .min_w_0()
                .child(
                    Input::new(input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .text_size(px(FS_SMALL))
                        .p_0(),
                )
                .into_any_element(),
            (_, Some(expr)) => {
                div().min_w_0().truncate().child(i18n::show_stored(expr, i18n::decimal_mark())).into_any_element()
            }
            (None, None) => div().child(shown(n)).into_any_element(),
        };
        let problem = key.and_then(|k| self.inspector.problems.get(&k).cloned());
        let check = if problem.is_some() { Check::Error } else { Check::Fine };
        let unit = n.kind.unit();
        let field_id = SharedString::from(format!("inspector-field:{}", n.field));
        let field = text(t, FS_SMALL)
            .id(field_id.clone())
            .debug_selector(|| field_id.to_string())
            .w(px(120.))
            .h(px(compact::press(32.)))
            .flex_none()
            .px(px(S_3))
            .flex()
            .items_center()
            .justify_between()
            .rounded(px(R_LG))
            .squircle()
            .border_1()
            .relative()
            .child(shown)
            .children(probe)
            .when(!unit.is_empty(), |d| d.child(div().px(px(S_1)).py(px(2.)).text_color(t.text_mute).child(unit)));
        let field = motion::toggle(field_id, focused, field, crate::ui::field::paint(t, check));
        div()
            .flex()
            .flex_col()
            .gap(px(S_1))
            .child(div().flex().items_center().gap(px(S_3)).child(label).child(field))
            .when_some(problem, |d, p| d.child(text(t, FS_SMALL).text_color(t.error).child(p)))
    }
}

fn line(t: &Theme, label: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(S_3))
        .child(text(t, FS_SMALL).flex_1().min_w_0().text_color(t.text_dim).child(label.to_string()))
        .child(control)
}

fn value(t: &Theme, words: &str, empty: bool) -> Div {
    text(t, FS_SMALL).max_w(px(150.)).text_color(if empty { t.text_mute } else { t.text }).child(words.to_string())
}

/// A 36 by 20 switch, the knob at the end it is set to.
fn switch(t: &Theme, id: ElementId, on: bool) -> Transition<Stateful<Div>> {
    let (accent, off, edge, knob_on, knob_off) = (t.accent, t.raised_2, t.control_edge, t.on_accent, t.text);
    let el = div().id(id.clone()).w(px(36.)).h(px(20.)).flex_none().relative().rounded(px(R_PILL)).border_1();
    motion::toggle(id, on, el, move |d, m| {
        d.bg(mix(off, accent, m.on)).border_color(mix(edge, accent, m.on)).child(
            div()
                .absolute()
                .top(px(2.))
                .left(px(2. + 16. * m.on))
                .size(px(14.))
                .rounded(px(R_PILL))
                .squircle()
                .bg(mix(knob_off, knob_on, m.on)),
        )
    })
}

fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
}
