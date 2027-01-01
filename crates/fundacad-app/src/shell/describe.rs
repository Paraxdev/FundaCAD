//! Describe Model and Describe Selection in words, as FundaCAD 1's describeModel.ts and modelDescription.ts.

#[cfg(test)]
#[path = "describe_tests.rs"]
mod tests;

use std::collections::HashMap;

use fundacad_client::Body;
use glam::DVec3;
use gpui::*;

use super::modal;
use super::Shell;
use crate::commands::{register, Group};
use crate::i18n::{t, tr, Label};
use crate::inspect::{props, spell};
use crate::items;
use crate::overlay::{toast, Toast};
use crate::prefs::units::{self, display_round, Unit};
use crate::selection::Pick;
use crate::theme::{Theme, FS_BODY, FS_SMALL, S_1, S_2, S_3, S_4, W_SEMIBOLD};
use crate::ui::text;
use crate::viewport::Viewport;

const WIDTH: f32 = 560.;
const MAX_H: f32 = 480.;
/// What an arrow key scrolls.
const LINE: f32 = 40.;
/// More bodies than this are said as one count and one box.
const ONE_BY_ONE: usize = 3;

type Span = (DVec3, DVec3);

#[derive(Clone, Debug, PartialEq)]
struct Section {
    heading: String,
    ordered: bool,
    items: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Description {
    title: String,
    sections: Vec<Section>,
}

pub(super) struct Dialog {
    said: Description,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// Where the keyboard goes back to.
    restore: Option<FocusHandle>,
}

impl Description {
    fn text(&self) -> String {
        let mut out = vec![self.title.clone(), String::new()];
        for s in &self.sections {
            out.push(s.heading.clone());
            out.extend(s.items.iter().enumerate().map(|(i, line)| match s.ordered {
                true => format!("{}. {line}", i + 1),
                false => format!("- {line}"),
            }));
            out.push(String::new());
        }
        out.join("\n")
    }
}

pub(super) fn numbers(u: Unit, v: DVec3) -> [String; 3] {
    v.to_array().map(|mm| spell(display_round(u.length(mm))))
}

pub(super) fn spoken(n: String) -> String {
    match n.strip_prefix(['-', '\u{2212}']) {
        Some(amount) => tr!("units.spoken.minus", amount = amount),
        None => n,
    }
}

fn join(lines: Vec<String>) -> String {
    let mut lines = lines.into_iter();
    let first = lines.next().unwrap_or_default();
    lines.fold(first, |before, after| tr!("describe.next", before = before, after = after))
}

/// The name each built body goes by in Items.
pub(super) fn labels(v: &Viewport) -> HashMap<String, String> {
    let refs: Vec<items::BodyRef> = v.bodies().iter().map(|b| items::BodyRef::of(b)).collect();
    items::body_labels(&refs, |id| v.doc().and_then(|d| items::user_body_name(d, id)))
}

/// One selected thing by name, "1 edge on Body 1".
pub(super) fn pick_name(v: &Viewport, pick: &Pick) -> String {
    let body = |id: &str| labels(v).remove(id).unwrap_or_else(|| id.to_owned());
    let on = |kind: &'static str, id: &str| tr!("describe.selection.on", kind = kind, n = 1, body = body(id).as_str());
    let step = |id: &str| v.doc().filter(|d| crate::tools::feature(d, id).is_some());
    match pick {
        Pick::Body { body: id } => body(id),
        Pick::Face { body, .. } => on("face", body),
        Pick::Edge { body, .. } => on("edge", body),
        Pick::Sketch { feature: id } | Pick::Plane { id } => {
            step(id).map_or_else(|| pick.kind().words(1), |d| crate::timeline::labels::name_of(d, id))
        }
        Pick::Area { .. } => pick.kind().words(1),
    }
}

fn body_line(u: Unit, name: &str, b: &Body, material: Option<String>, hidden: bool) -> String {
    let Some(p) = props::of([b]) else { return tr!("describe.body.notBuilt", name = name) };
    let fault = props::fault(b);
    let mut parts = vec![
        format!("{} {}", numbers(u, p.max - p.min).join(" × "), u.id()),
        tr!("describe.body.center", center = numbers(u, (p.max + p.min) * 0.5).join(", "), unit = u.id()),
    ];
    if fault.is_none() {
        parts.push(tr!("describe.body.volume", volume = spell(display_round(u.volume(p.volume))), unit = u.id()));
    }
    parts.extend(material);
    if hidden {
        parts.push(t("describe.body.hidden"));
    }
    parts.extend(fault.map(|why| tr!("describe.body.fault", why = why)));
    tr!("describe.body.line", name = name, parts = join(parts))
}

fn counted(kind: &'static str, n: usize) -> String {
    tr!("describe.selected.count", kind = kind, n = n)
}

fn counts(picks: &[Pick]) -> (Vec<String>, usize, usize) {
    let bodies = picks.iter().filter_map(|p| match p {
        Pick::Body { body } => Some(body.clone()),
        _ => None,
    });
    let faces = picks.iter().filter(|p| matches!(p, Pick::Face { .. })).count();
    let edges = picks.iter().filter(|p| matches!(p, Pick::Edge { .. })).count();
    (bodies.collect(), faces, edges)
}

fn selected_line(picks: &[Pick], names: &HashMap<String, String>) -> String {
    let (bodies, faces, edges) = counts(picks);
    let mut parts = match bodies.as_slice() {
        [] => Vec::new(),
        [one] => vec![names.get(one).unwrap_or(one).clone()],
        many => vec![counted("body", many.len())],
    };
    parts.extend((faces > 0).then(|| counted("face", faces)));
    parts.extend((edges > 0).then(|| counted("edge", edges)));
    if parts.is_empty() {
        return t("selection.said.none");
    }
    tr!("describe.selected", items = join(parts))
}

fn feature_lines(v: &Viewport) -> (Vec<String>, usize) {
    let Some(doc) = v.doc() else { return (Vec::new(), 0) };
    let feats: Vec<_> = items::features(doc).collect();
    let marker = doc.get("rollback").and_then(|r| r.as_u64()).map_or(feats.len(), |r| r as usize);
    let mut failed = 0;
    let lines = feats.iter().enumerate().map(|(i, f)| {
        let id = items::str_of(f, "id").unwrap_or_default();
        let name = crate::timeline::labels::name_of(doc, id);
        let issue = v.feature_issues().iter().find(|e| e.feature_id == id && !e.warning);
        let state = if i >= marker {
            Some(t("history.state.rolledBack"))
        } else if items::suppressed(doc, id) {
            Some(t("history.state.suppressed"))
        } else {
            failed += usize::from(issue.is_some());
            issue.map(|e| tr!("history.state.failed", message = e.message.as_str()))
        };
        join(std::iter::once(name).chain(state).collect())
    });
    (lines.collect(), failed)
}

fn describe(v: &Viewport, file: &str) -> Description {
    let u = units::current();
    let names = labels(v);
    let shown = v.shown_bodies();
    let material = |id: &str| {
        let doc = v.doc()?;
        let m = crate::viewport::material::entry(Some(doc), &crate::viewport::material::body_material(doc, id)?)?;
        Some(crate::viewport::material::name_of(&m).to_string())
    };
    let hidden = |b: &Body| !shown.iter().any(|s| s.id == b.id);
    let mut bodies: Vec<String> = v
        .bodies()
        .iter()
        .map(|b| body_line(u, names.get(&b.id).unwrap_or(&b.name), b, material(&b.id), hidden(b)))
        .collect();
    let (mut features, failed) = feature_lines(v);
    let summary = tr!(
        "describe.counts",
        bodies = bodies.len(),
        hidden = v.bodies().iter().filter(|b| hidden(b)).count(),
        features = features.len(),
        failed = failed
    );
    if bodies.is_empty() {
        bodies.push(t("describe.noBodies"));
    }
    let ordered = !features.is_empty();
    if !ordered {
        features.push(t("describe.noFeatures"));
    }
    let projection = if v.orthographic() { "ortho" } else { "persp" };
    let view = match v.standard_view() {
        Some(view) => tr!("camera.standard", view = view, projection = projection),
        None => tr!("describe.view.custom", projection = projection),
    };
    let section = |heading: &str, ordered: bool, items: Vec<String>| Section { heading: t(heading), ordered, items };
    Description {
        title: t("describe.title"),
        sections: vec![
            section(
                "describe.heading.overview",
                false,
                vec![tr!("describe.file", name = file), summary, tr!("describe.axes", unit = u.id())],
            ),
            section("describe.heading.bodies", false, bodies),
            section("describe.heading.features", ordered, features),
            section(
                "describe.heading.view",
                false,
                vec![
                    view,
                    tr!("describe.section", on = if v.section_shown() { "yes" } else { "no" }),
                    selected_line(&v.selection().picks, &names),
                ],
            ),
        ],
    }
}

fn span(points: impl Iterator<Item = DVec3>) -> Option<Span> {
    points.fold(None, |s, p| Some(s.map_or((p, p), |(a, b): Span| (a.min(p), b.max(p)))))
}

fn union(spans: impl Iterator<Item = Span>) -> Option<Span> {
    span(spans.flat_map(|(a, b)| [a, b]))
}

fn face_span(b: &Body, face: u32) -> Option<Span> {
    let tris = b.indices.chunks_exact(3).enumerate();
    span(tris.filter(|(i, _)| b.face_ids.get(*i) == Some(&face)).flat_map(|(_, tri)| tri).map(|&i| {
        let i = i as usize * 3;
        DVec3::new(b.positions[i] as f64, b.positions[i + 1] as f64, b.positions[i + 2] as f64)
    }))
}

fn part(u: Unit, what: String, span: Option<Span>) -> String {
    let Some((a, b)) = span else { return what };
    let [x, y, z] = numbers(u, b - a);
    let center = numbers(u, (a + b) * 0.5).map(spoken).join(", ");
    let unit = tr!("units.spoken.word", unit = u.id());
    tr!("describe.selection.box", what = what, x = x, y = y, z = z, unit = unit, center = center)
}

/// The selected bodies, faces and edges with their sizes and centers.
fn describe_selection(v: &Viewport) -> String {
    let u = units::current();
    let names = labels(v);
    let find = |id: &str| v.bodies().iter().find(|b| b.id == id);
    let body_span = |id: &String| props::of([&**find(id)?]).map(|p| (p.min, p.max));
    let picks = &v.selection().picks;
    let (bodies, ..) = counts(picks);
    let mut parts: Vec<String> = Vec::new();
    if bodies.len() > ONE_BY_ONE {
        parts.push(part(u, counted("body", bodies.len()), union(bodies.iter().filter_map(body_span))));
    } else {
        parts.extend(bodies.iter().map(|id| part(u, names.get(id).unwrap_or(id).clone(), body_span(id))));
    }
    let mut more = |kind: &'static str, found: Vec<(&String, Option<Span>)>| {
        let Some((owner, _)) = found.first() else { return };
        let what = match found.iter().all(|(b, _)| b == owner) {
            true => {
                let body = names.get(*owner).unwrap_or(owner).as_str();
                tr!("describe.selection.on", kind = kind, n = found.len(), body = body)
            }
            false => counted(kind, found.len()),
        };
        parts.push(part(u, what, union(found.iter().filter_map(|(_, s)| *s))));
    };
    let faces = picks.iter().filter_map(|p| match p {
        Pick::Face { body, face, .. } => Some((body, find(body).and_then(|b| face_span(b, *face)))),
        _ => None,
    });
    more("face", faces.collect());
    let edges = picks.iter().filter_map(|p| match p {
        Pick::Edge { body, edge, .. } => {
            let lines = find(body).map(|b| items::geometry::edge_polylines(b)).unwrap_or_default();
            let line = lines.get(*edge as usize).cloned().unwrap_or_default();
            Some((body, span(line.into_iter().map(|p| p.as_dvec3()))))
        }
        _ => None,
    });
    more("edge", edges.collect());
    if parts.is_empty() {
        // Planes, sketches and areas have no box to tell.
        return v.selection().describe().unwrap_or_else(|| t("selection.said.none"));
    }
    parts.into_iter().reduce(|before, after| tr!("describe.selection.next", before = before, after = after)).unwrap()
}

pub(super) fn install(viewport: &Entity<Viewport>, shell: WeakEntity<Shell>, cx: &mut App) {
    register(cx, "describe-model", Label::Command("command.describeModel"), Group::View, move |window, cx| {
        let _ = shell.update(cx, |s, cx| s.open_description(window, cx));
    });
    let v = viewport.clone();
    register(cx, "describe-selection", Label::Command("command.describeSelection"), Group::View, move |_, cx| {
        let words = describe_selection(v.read(cx));
        let copied = words.clone();
        let mut said = Toast::info(words);
        if !v.read(cx).selection().picks.is_empty() {
            said = said.with_action("copy", t("describeModel.copy"), move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
            });
        }
        toast(cx, said);
    });
}

impl Shell {
    fn open_description(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let said = describe(self.viewport.read(cx), &self.doc.name);
        let restore = match self.described.take() {
            Some(d) => d.restore,
            None => window.focused(cx),
        };
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.described = Some(Dialog { said, focus, scroll: ScrollHandle::new(), restore });
        cx.notify();
    }

    fn close_description(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.described.take() else { return };
        window.focus(d.restore.as_ref().unwrap_or(&self.focus), cx);
        cx.notify();
    }

    /// The arrows, Page Up, Page Down, Home and End over the text. True when the key is one of them.
    fn scroll_description(&mut self, k: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(d) = self.described.as_ref().filter(|_| !k.modifiers.modified()) else { return false };
        let (at, end) = (d.scroll.offset(), d.scroll.max_offset().y);
        // A page keeps one line of the last one in view.
        let page = (d.scroll.bounds().size.height - px(LINE)).max(px(LINE));
        let y = match k.key.as_str() {
            "up" => at.y + px(LINE),
            "down" => at.y - px(LINE),
            "pageup" => at.y + page,
            "pagedown" => at.y - page,
            "home" => Pixels::ZERO,
            "end" => -end,
            _ => return false,
        };
        d.scroll.set_offset(point(at.x, y.clamp(-end, Pixels::ZERO)));
        cx.notify();
        true
    }

    fn copy_description(&mut self, cx: &mut Context<Self>) {
        let Some(d) = &self.described else { return };
        cx.write_to_clipboard(ClipboardItem::new_string(d.said.text()));
        toast(cx, Toast::info(t("describeModel.copied")));
    }

    pub(super) fn description_dialog(&self, t_: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let d = self.described.as_ref()?;
        let sections = d.said.sections.iter().map(|s| {
            let lines = s.items.iter().enumerate().map(|(i, line)| {
                let mark = if s.ordered { format!("{}.", i + 1) } else { "•".into() };
                div()
                    .flex()
                    .gap(px(S_2))
                    .child(text(t_, FS_SMALL).flex_none().min_w(px(S_4)).text_color(t_.text_mute).child(mark))
                    .child(text(t_, FS_SMALL).flex_1().min_w_0().text_color(t_.text_dim).child(line.clone()))
            });
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(S_1))
                .child(text(t_, FS_BODY).font_weight(W_SEMIBOLD).child(s.heading.clone()))
                .children(lines)
        });
        let body = div()
            .id("describe-body")
            .flex()
            .flex_col()
            .min_h_0()
            .max_h(px(MAX_H))
            .overflow_y_scroll()
            .track_scroll(&d.scroll)
            .gap(px(S_3))
            .children(sections);
        let close = modal::button(t_, "describe-close", t("common.close"), false, true)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_description(window, cx)));
        let copy = modal::action(t_, "describe-copy", "copy", t("describeModel.copy"), true, true)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.copy_description(cx)));
        let me = cx.weak_entity();
        let card = modal::modal_wide(
            t_,
            WIDTH,
            &d.focus,
            d.said.title.clone(),
            body,
            vec![close.into_any_element(), copy.into_any_element()],
            move |window, cx| {
                let _ = me.update(cx, |s, cx| s.close_description(window, cx));
            },
        );
        Some(card.on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
            let k = &e.keystroke;
            let copies = (k.key == "c" && k.modifiers.secondary(cx)) || (k.key == "enter" && !k.modifiers.modified());
            if copies && !e.is_held {
                this.copy_description(cx);
                cx.stop_propagation();
            } else if this.scroll_description(k, cx) {
                cx.stop_propagation();
            }
        })))
    }
}
