//! FundaCAD.Organic: node bodies. Sized nodes placed in the view and linked into chains, each chain a smooth limb
//! the plugin's WebAssembly geometry fuses with the rest. The tool runs in the shared tool card, whose rows hold the
//! blend, the operation and every node's values; the view takes the clicks and drags while it runs.

#[cfg(test)]
#[path = "guest_tests.rs"]
mod guest_tests;
#[cfg(test)]
#[path = "organic_tests.rs"]
mod tests;

mod form;
pub(crate) mod session;
mod view;

use gpui::*;
use serde_json::{json, Map, Value};

use super::features::FeatureKind;
use super::Native;
use crate::commands::Group as CmdGroup;
use crate::i18n::tr;
use crate::inspector::{ChoiceField, Kind, Rule, TargetField, TargetKind};
use crate::selection::Selection;
use crate::tools::{Doc, Start, Tool};
use crate::viewport::Viewport;
use form::Group;

pub const ID: &str = "FundaCAD.Organic";
pub use form::TYPE;

pub const NATIVE: Native =
    Native { manifest: include_str!("../../../../../plugins/FundaCAD.Organic/manifest.json"), install, settings: None };

pub static TOOL: Tool = Tool { id: "node-body", label: "organic.tool.nodeBody", start };

fn install(viewport: &Entity<Viewport>, _window: &mut Window, cx: &mut App) -> AnyView {
    let hook = view::Nodes::new();
    viewport.update(cx, |v, _| v.add_hook(hook.clone()));
    let (v, h) = (viewport.clone(), hook.clone());
    super::command(cx, ID, TOOL.id, TOOL.label, CmdGroup::Tools, move |_, cx| {
        let before = v.read(cx).running().map(|r| r.feature.clone());
        crate::shell::start_tool(&v, &TOOL, cx);
        let now = v.read(cx).running().map(|r| r.feature.clone());
        if now != before {
            h.started(now);
        }
    });
    let v = viewport.clone();
    cx.new(|cx| view::Panel::new(v, hook, cx)).into()
}

fn start(_: &Doc, _: &Selection) -> Result<Start, String> {
    Ok(Start {
        feature: json!({"type": TYPE, "nodes": [], "chains": [], "blend": 0, "operation": "new"}),
        need: Vec::new(),
    })
}

const CHOICES: &[ChoiceField] = &[ChoiceField {
    field: "operation",
    label: "organic.field.operation",
    options: &[
        ("new", "organic.field.option.newBody"),
        ("join", "organic.field.option.join"),
        ("cut", "organic.field.option.cut"),
        ("intersect", "organic.field.option.intersect"),
    ],
    fallback: "new",
}];

const TARGETS: &[TargetField] = &[TargetField {
    field: "targets",
    label: "selectionTarget.bodies",
    kind: TargetKind::Body,
    region: false,
    when_empty: Some("selectionTarget.empty.everyShownBody"),
    also_reads: None,
}];

pub const KIND: FeatureKind = FeatureKind {
    ty: TYPE,
    glyph: "organic/nodeBody",
    name: "organic.feature.nodeBody",
    nums: &[("blend", "organic.field.blend", Kind::Length)],
    more: node_rows,
    choices: CHOICES,
    toggles: &[],
    files: &[],
    targets: TARGETS,
    applies: |_, _| true,
    label: |_, _| None,
    placed: |_, _, _| Ok(()),
    absent,
    rule,
    short,
    form: None,
};

/// nodeNumFields past the blend: each node's centre, radii and turn, addressed by the node's id.
fn node_rows(f: &Map<String, Value>) -> Vec<(String, String, Kind)> {
    form::node_rows(f)
        .into_iter()
        .map(|(path, id, axis, g)| {
            let (label, kind) = match g {
                Group::Centre => (tr!("organic.field.rowCentre", id = id, axis = axis), Kind::Length),
                Group::Radius => (tr!("organic.field.rowRadius", id = id, axis = axis), Kind::Length),
                Group::Turn => (tr!("organic.field.rowTurn", id = id, axis = axis), Kind::Angle),
            };
            (path, label, kind)
        })
        .collect()
}

fn leaf(field: &str) -> &str {
    field.rsplit('.').next().unwrap_or(field)
}

/// Only the blend: a node's values are always written, as FC1 does, since a missing `sy` or `sz` follows `sx`.
pub fn absent(field: &str) -> Option<f64> {
    (field == "blend").then_some(0.)
}

/// setValue's checks: a radius above zero, a blend of zero or more.
pub fn rule(field: &str) -> Rule {
    match field {
        "blend" => Rule { at_least: Some(0.), ..Rule::default() },
        f if f.starts_with("nodes.") && matches!(leaf(f), "sx" | "sy" | "sz") => {
            Rule { positive: true, ..Rule::default() }
        }
        _ => Rule::default(),
    }
}

/// FC1 cancels a body with no node on OK, here OK says what keeps it from being a solid and writes nothing.
fn short(f: &Map<String, Value>) -> Option<&'static str> {
    form::problem(f)
}

/// The geometry's own words for a failed node body, in the reader's language when it is one this plugin knows.
pub fn issue_text(message: &str) -> String {
    match form::issue_key(message) {
        Some(k) => crate::i18n::t(k),
        None => tr!("organic.error.engine", message = message),
    }
}

/// A node body with no node yet, which FundaCAD 1 keeps out of the document until the first one is placed.
pub fn waiting(f: &Map<String, Value>) -> bool {
    f.get("type").and_then(Value::as_str) == Some(TYPE) && form::nodes(f).is_empty()
}

/// nodeTool.ts startEdit: the tool reopened on the saved body `id`, whose OK writes back to it as one undo step.
pub fn edit_run(doc: &Doc, id: &str) -> Option<crate::tools::run::Run> {
    let f = crate::tools::feature(doc, id)?;
    if f.get("type").and_then(Value::as_str) != Some(TYPE) {
        return None;
    }
    let label = tr!("step.label.editStep", step = crate::timeline::labels::name_of(doc, id));
    Some(crate::tools::run::Run::new(
        doc.clone(),
        crate::i18n::t("organic.panel.titleEdit"),
        label,
        id.to_owned(),
        Vec::new(),
    ))
}
