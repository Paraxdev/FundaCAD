//! The card of a freeform body being shaped: what it starts as, what is picked and what can be done to it.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::Shell;
use crate::document::Target;
use crate::freeform::command::Command;
use crate::freeform::drawn::From;
use crate::freeform::start::Form;
use crate::freeform::Filter;
use crate::i18n::{self, tr};
use crate::inspector::{Kind, NumRow, Row, Rule};
use crate::motion::pop_in;
use crate::theme::{Theme, FS_BODY, FS_SMALL, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::button::Size;
use crate::ui::choice_list::Choice;
use crate::ui::controls::Segmented;
use crate::ui::select::Select;
use crate::ui::{chip, compact, reach, text, tooltip, Button, Control as _};
use crate::viewport::{FreeformView, Viewport};

const SIZES: [&str; 3] = ["freeform.size0", "freeform.size1", "freeform.size2"];
const COUNTS: [&str; 3] = ["freeform.count0", "freeform.count1", "freeform.count2"];
const PLACES: [&str; 3] = ["freeform.x", "freeform.y", "freeform.z"];
const DISTANCE: &str = "freeform.distance";
const PICK: f32 = 120.0;
const AXES: [&str; 3] = ["X", "Y", "Z"];
const OPERATIONS: [(&str, &str, &str); 4] = [
    ("new", "field.option.newBody", "field.optionTip.newBody"),
    ("join", "field.option.join", "field.optionTip.join"),
    ("cut", "field.option.cut", "field.optionTip.cut"),
    ("intersect", "field.option.intersect", "field.optionTip.intersect"),
];

fn row(id: &str, key: &str, label: String, kind: Kind, rule: Rule, value: f64) -> Row {
    Row::Number(NumRow {
        field: key.into(),
        label,
        kind,
        rule,
        value: Some(value),
        expr: None,
        target: Some(Target::Field { feature: id.into(), key: key.into() }),
    })
}

/// The numbers the card shows now, under keys the step itself never has.
pub fn rows(v: &FreeformView) -> Vec<Row> {
    let mut out = Vec::new();
    if let Some(s) = &v.start {
        let (sizes, counts) = s.fields();
        let (kind, size) = match s.form {
            // A sketch rises to either side of its plane.
            Form::Extrusion => (Kind::Length, Rule::default()),
            Form::Revolution => {
                (Kind::Angle, Rule { positive: true, at_least: Some(1.0), at_most: Some(360.0), ..Rule::default() })
            }
            _ => (Kind::Length, Rule { positive: true, ..Rule::default() }),
        };
        out.extend(sizes.iter().enumerate().map(|(k, l)| row(&v.id, SIZES[k], i18n::t(l), kind, size, s.sizes[k])));
        out.extend(counts.iter().enumerate().map(|(k, l)| {
            let label = if AXES.contains(l) { tr!("freeform.facesAlong", axis = *l) } else { i18n::t(l) };
            let rule = Rule {
                integer: true,
                at_least: Some(s.least(k) as f64),
                at_most: Some(s.most(k) as f64),
                ..Rule::default()
            };
            row(&v.id, COUNTS[k], label, Kind::Count, rule, s.counts[k] as f64)
        }));
    }
    if let Some(m) = v.middle {
        out.extend((0..3).map(|k| row(&v.id, PLACES[k], AXES[k].into(), Kind::Length, Rule::default(), m[k])));
    }
    if commands(v).iter().any(|(c, _)| c.by_distance()) {
        out.push(row(&v.id, DISTANCE, i18n::t("field.distance"), Kind::Length, Rule::default(), v.distance));
    }
    out
}

/// Which of the card's numbers a row's target stands for.
pub fn key_of(target: &Target) -> Option<&'static str> {
    let Target::Field { key, .. } = target else { return None };
    let mut all = SIZES.into_iter().chain(COUNTS).chain(PLACES).chain([DISTANCE]);
    all.find(|k| k == key)
}

pub fn set(v: &mut Viewport, key: &str, value: f64, cx: &mut Context<Viewport>) -> Result<(), String> {
    if key == DISTANCE {
        v.freeform_set_distance(value, cx);
        return Ok(());
    }
    if let Some(axis) = PLACES.iter().position(|k| *k == key) {
        return v.freeform_place(axis, value, cx);
    }
    let Some(mut start) = v.freeform_view().and_then(|f| f.start) else { return Ok(()) };
    let fits = match (SIZES.iter().position(|k| *k == key), COUNTS.iter().position(|k| *k == key)) {
        (Some(k), _) => start.set_size(k, value),
        (_, Some(k)) => start.set_count(k, value),
        _ => return Ok(()),
    };
    if !fits {
        return Err(i18n::t(if start.form == Form::Ring { "freeform.refused.ring" } else { "freeform.refused.size" }));
    }
    v.freeform_start_as(start, cx);
    Ok(())
}

/// The commands that belong to what is picked, and whether each can run on it.
fn commands(v: &FreeformView) -> Vec<(Command, bool)> {
    use Command::*;
    let (p, e, f) = (v.points > 0, v.edges > 0, v.faces > 0);
    let shown: &[Command] = match (p, e, f) {
        (false, false, false) if v.closed => &[Refine],
        (false, false, false) => &[Refine, Thicken],
        (true, false, false) => &[Join, Weld, Delete],
        (false, true, false) => &[Loop, Points, Crease, Weld, Unweld, Fill, Delete],
        (false, false, true) => &[Extrude, Inset, Points, Bridge, Delete],
        (false, true, true) => &[Points, Delete],
        _ => &[Delete],
    };
    v.commands.iter().copied().filter(|(c, _)| shown.contains(c)).collect()
}

fn glyph(c: Command) -> &'static str {
    match c {
        Command::Loop => "split",
        Command::Points => "point",
        Command::Join => "line",
        Command::Extrude => "extrude",
        Command::Inset => "offset",
        Command::Crease => "edge",
        Command::Weld => "link",
        Command::Unweld => "unlink",
        Command::Bridge => "loft",
        Command::Fill => "fillSurface",
        Command::Thicken => "thicken",
        Command::Refine => "wireframe",
        Command::Delete => "trash",
    }
}

fn tip(c: Command) -> String {
    i18n::t(match c {
        Command::Loop => "freeform.tip.loop",
        Command::Points => "freeform.tip.points",
        Command::Join => "freeform.tip.join",
        Command::Extrude => "freeform.tip.extrude",
        Command::Inset => "freeform.tip.inset",
        Command::Crease => "freeform.tip.crease",
        Command::Weld => "freeform.tip.weld",
        Command::Unweld => "freeform.tip.unweld",
        Command::Bridge => "freeform.tip.bridge",
        Command::Fill => "freeform.tip.fill",
        Command::Thicken => "freeform.tip.thicken",
        Command::Refine => "freeform.tip.refine",
        Command::Delete => "freeform.tip.delete",
    })
}

fn form_name(f: Form) -> String {
    i18n::t(match f {
        Form::Block => "freeform.form.block",
        Form::Ball => "freeform.form.ball",
        Form::Rod => "freeform.form.rod",
        Form::Ring => "freeform.form.ring",
        Form::Sheet => "freeform.form.sheet",
        Form::Extrusion => "freeform.form.extrusion",
        Form::Revolution => "freeform.form.revolution",
        Form::Pipe => "freeform.form.pipe",
    })
}

/// What the shape is made from: the sketch, which of its areas or lines and the axis it turns about.
fn sources(v: &FreeformView) -> Vec<(&'static str, String, Vec<Choice>, usize)> {
    let (Some(s), o) = (v.start.filter(|s| s.form.drawn()), &v.offer) else { return Vec::new() };
    let sketches = o.sketches.iter().map(|(i, name)| Choice::new(i.to_string(), name.clone())).collect();
    let mut out = vec![("freeform-sketch", i18n::t("tool.sketch"), sketches, s.from.sketch)];
    if o.pieces > 1 {
        let label = i18n::t(if s.form == Form::Pipe { "freeform.line" } else { "freeform.area" });
        let all = (0..o.pieces).map(|i| Choice::new(i.to_string(), (i + 1).to_string())).collect();
        out.push(("freeform-piece", label, all, s.from.piece));
    }
    if s.form == Form::Revolution {
        let named = |(i, (kind, n)): (usize, &(&'static str, usize))| {
            let lone = o.axes.iter().filter(|a| a.0 == *kind).count() < 2;
            let name = tr!("sketch.mirror.axis", kind = *kind);
            Choice::new(i.to_string(), if lone { name } else { format!("{name} {n}") })
        };
        let all = o.axes.iter().enumerate().map(named).collect();
        out.push(("freeform-axis", i18n::t("field.axis"), all, s.from.axis));
    }
    out
}

/// "1 point", "2 edges, 1 face".
fn picked(v: &FreeformView) -> String {
    let mut parts = Vec::new();
    if v.points > 0 {
        parts.push(tr!("freeform.picked.points", n = v.points));
    }
    if v.edges > 0 {
        parts.push(tr!("freeform.picked.edges", n = v.edges));
    }
    if v.faces > 0 {
        parts.push(tr!("freeform.picked.faces", n = v.faces));
    }
    if parts.is_empty() {
        return i18n::t("freeform.picked.none");
    }
    parts.join(", ")
}

fn pair(t: &Theme, label: String, control: impl IntoElement) -> Div {
    let name = text(t, FS_SMALL).flex_1().min_w_0().text_color(t.text_dim).child(label);
    div().flex().items_center().gap(px(S_3)).child(name).child(control)
}

fn part(t: &Theme) -> Div {
    div().flex().flex_col().gap(px(S_2)).pt(px(S_2)).border_t_1().border_color(t.line)
}

fn wide(id: &'static str, value: &'static str, options: &[(&'static str, String)]) -> Segmented {
    let all = options.iter().fold(Segmented::new(id, value), |s, (v, label)| s.option(*v, label.clone()));
    all.full_width()
}

/// Two ways with what each of them means.
fn either(id: &'static str, value: &'static str, options: [(&'static str, &str, &str); 2]) -> Segmented {
    let all = Segmented::new(id, value);
    options.iter().fold(all, |s, (v, label, tip)| s.option(*v, i18n::t(label)).tip_last(i18n::t(tip))).full_width()
}

impl Shell {
    pub(super) fn freeform_panel(
        &self,
        t: &Theme,
        v: FreeformView,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let numbers = rows(&v);
        let drawn = |keys: &[&str], cx: &mut Context<Self>| -> Vec<AnyElement> {
            let own = numbers.iter().filter(|r| matches!(r, Row::Number(n) if keys.contains(&n.field.as_str())));
            own.map(|r| self.row(t, &v.id, r, window, cx)).collect()
        };
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(S_2))
            .child(text(t, FS_BODY).font_weight(W_SEMIBOLD).child(i18n::t("tool.freeform")))
            .children(super::tool_chrome::esc_note(t, cx));

        let start = v.start.map(|s| {
            let forms = Form::ALL.map(|f| Choice::new(f.id(), form_name(f))).to_vec();
            let pick = cx.listener(|this, id: &SharedString, _, cx| {
                let form = Form::from_id(id);
                this.viewport.update(cx, |v, cx| v.freeform_start_form(form, cx));
            });
            let shape =
                Select::new("freeform-shape", forms, s.form.id()).on_change(move |id, window, cx| pick(id, window, cx));
            let sources: Vec<Div> = sources(&v)
                .into_iter()
                .map(|(id, label, all, at)| {
                    let pick = cx.listener(move |this, to: &SharedString, _, cx| {
                        let Ok(to) = to.parse() else { return };
                        let from = match id {
                            "freeform-sketch" => From { sketch: to, ..From::default() },
                            "freeform-piece" => From { piece: to, axis: 0, ..s.from },
                            _ => From { axis: to, ..s.from },
                        };
                        this.viewport.update(cx, |v, cx| v.freeform_start_from(from, cx));
                    });
                    let select = Select::new(id, all, at.to_string()).on_change(move |to, w, cx| pick(to, w, cx));
                    pair(t, label, div().w(px(PICK)).flex_none().child(select))
                })
                .collect();
            let sizes = drawn(&SIZES, cx);
            let counts = drawn(&COUNTS, cx);
            div()
                .flex()
                .flex_col()
                .gap(px(S_2))
                .child(pair(t, i18n::t("freeform.shape"), div().w(px(PICK)).flex_none().child(shape)))
                .children(sources)
                .children(sizes)
                .children(counts)
        });

        let kinds = [
            ("all", i18n::t("freeform.pick.all")),
            ("points", i18n::t("freeform.pick.points")),
            ("edges", i18n::t("freeform.pick.edges")),
            ("faces", i18n::t("freeform.pick.faces")),
        ];
        let set_filter = cx.listener(|this, id: &SharedString, _, cx| {
            let filter = Filter::from_id(id);
            this.viewport.update(cx, |v, cx| v.freeform_filter(filter, cx));
        });
        let kinds = wide("freeform-pick", v.filter.id(), &kinds).on_change(move |id, w, cx| set_filter(id, w, cx));
        let sides = [
            ("surface", "freeform.on.surface", "freeform.tip.onSurface"),
            ("cage", "freeform.on.cage", "freeform.tip.onCage"),
        ];
        let set_side = cx.listener(|this, id: &SharedString, _, cx| {
            let cage = id.as_ref() == "cage";
            this.viewport.update(cx, |v, cx| v.freeform_on_cage(cage, cx));
        });
        let sides = either("freeform-on", if v.on_cage { "cage" } else { "surface" }, sides)
            .on_change(move |id, w, cx| set_side(id, w, cx));
        let count = text(t, FS_SMALL).text_color(t.text_dim).child(picked(&v));
        let places = drawn(&PLACES, cx);
        let distance = drawn(&[DISTANCE], cx);
        let commands: Vec<Div> = commands(&v)
            .chunks(2)
            .map(|two| {
                let buttons = two.iter().map(|&(c, ready)| {
                    let label = i18n::t(match c {
                        Command::Crease if v.creased => "freeform.cmd.smooth",
                        c => c.label(),
                    });
                    let button = Button::new(ElementId::Name(format!("freeform-{}", c.id()).into()), label)
                        .icon(glyph(c))
                        .trail("")
                        .size(Size::Row)
                        .full_width()
                        .disabled(!ready)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.viewport.update(cx, |v, cx| v.freeform_run(c, cx));
                        }));
                    div()
                        .id(ElementId::Name(format!("freeform-tip:{}", c.id()).into()))
                        .flex_1()
                        .min_w_0()
                        .tooltip(tooltip::text(tip(c)))
                        .child(button)
                });
                let lone = (two.len() == 1).then(|| div().flex_1());
                div().flex().gap(px(S_1)).children(buttons).children(lone)
            })
            .collect();
        let shape = part(t)
            .when(start.is_none(), |d| d.border_t_0().pt_0())
            .child(kinds)
            .child(sides)
            .child(count)
            .children(places)
            .children(distance)
            .children(commands);

        let mirror = (0..3).map(|k| {
            let on = v.axes.contains(&k);
            Button::new(ElementId::Name(format!("freeform-mirror-{k}").into()), AXES[k])
                .size(Size::Row)
                .selected(on)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| v.freeform_mirror(k, !on, cx));
                }))
        });
        let mirror = div().id("freeform-mirror").flex().gap(px(S_1)).children(mirror);
        let mirror = mirror.tooltip(tooltip::text(i18n::t("freeform.tip.symmetry")));
        let result = v.closed.then(|| {
            let kinds = [
                ("solid", "freeform.result.solid", "freeform.tip.solid"),
                ("surface", "freeform.result.surface", "freeform.tip.surface"),
            ];
            let set = cx.listener(|this, id: &SharedString, _, cx| {
                let surface = id.as_ref() == "surface";
                this.viewport.update(cx, |v, cx| v.freeform_set_surface(surface, cx));
            });
            either("freeform-result", if v.surface { "surface" } else { "solid" }, kinds)
                .on_change(move |id, w, cx| set(id, w, cx))
        });
        let operation = (v.closed && !v.surface).then(|| {
            let all = OPERATIONS.map(|(op, label, tip)| Choice::new(op, i18n::t(label)).hint(i18n::t(tip))).to_vec();
            let set = cx.listener(|this, op: &SharedString, _, cx| {
                this.viewport.update(cx, |v, cx| v.freeform_set_operation(op, cx));
            });
            let select =
                Select::new("freeform-operation", all, v.operation.clone()).on_change(move |op, w, cx| set(op, w, cx));
            pair(t, i18n::t("field.operation"), div().w(px(PICK)).flex_none().child(select))
        });
        let issue = v.issue.clone().map(|text| self.row(t, &v.id, &Row::Note { text, warning: false }, window, cx));
        let body = part(t)
            .child(pair(t, i18n::t("freeform.symmetry"), mirror))
            .children(result)
            .children(operation)
            .children(issue);

        let foot = div()
            .flex()
            .justify_end()
            .gap(px(S_2))
            .child(Button::new("freeform-cancel", i18n::t("common.cancel")).icon("close").on_click(cx.listener(
                |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| {
                        v.freeform_cancel(cx);
                    })
                },
            )))
            .child(Button::new("freeform-done", i18n::t("common.done")).icon("check").primary().on_click(cx.listener(
                |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| {
                        v.freeform_finish(cx);
                    })
                },
            )));
        // Keep the title and the ends in reach while the rows scroll.
        let cap = super::layout::window_h(window) * 0.7;
        let scroll = self.tool_rows.of(&v.id);
        let list = div()
            .id("freeform-rows")
            .flex()
            .flex_col()
            .gap(px(S_2))
            .min_h_0()
            .mx(px(-S_2))
            .px(px(S_2))
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .children(start)
            .child(shape)
            .child(body);
        let phone = compact::on();
        let card = chip(t)
            .id("freeform-card")
            .debug_selector(|| "freeform-card".into())
            .w(px(compact::card_w(super::items::WIDTH)))
            .map(super::sheets::squeezed)
            .when(!phone, |d| d.max_h(cap))
            .p(px(S_3))
            .flex()
            .flex_col()
            .gap(px(S_2))
            .occlude()
            .child(self.tool_header(t, head))
            .when(!super::tool_float::folded(), |d| d.child(reach::pane(&scroll, list)))
            .when(!phone, |d| d.child(foot));
        pop_in("freeform-card-in", card).into_any_element()
    }
}

#[cfg(test)]
#[path = "freeform_panel_tests.rs"]
mod tests;
