//! The viewport's side of FundaCAD 1's Fillet / Chamfer tool: Tab's flip of the treatment, and the edge list card's
//! rows, remove and Add edge.

use gpui::Context;

use super::resolve::resolve;
use super::Viewport;
use crate::i18n::tr;
use crate::selection::PickKind;
use crate::tools::{self, treatment, Target};

const EDGES: Target = Target { field: "edges", kind: PickKind::Edge, many: true };

/// The running blend's edges as the card lists them: its type, and per saved edge whether the build draws its body.
#[derive(Clone, Debug, PartialEq)]
pub struct Members {
    pub kind: String,
    pub resolved: Vec<bool>,
    /// Add edge armed, clicks on the model add or drop edges.
    pub adding: bool,
}

impl Viewport {
    pub fn blend_members(&self) -> Option<Members> {
        let (tool, doc) = (self.tool.as_ref()?, self.doc()?);
        let kind = tools::feature(doc, &tool.feature)?.get("type")?.as_str()?;
        if !treatment::is_blend(kind) {
            return None;
        }
        let entries = tools::entries(doc, &tool.feature, "edges");
        let resolved = entries.iter().map(|e| resolve(&self.scene, self.picking.lines(), e).is_some()).collect();
        Some(Members { kind: kind.into(), resolved, adding: tool.arm == Some(EDGES) })
    }

    /// Tab: the running blend becomes the other treatment, and the step OK records is named for it.
    pub fn flip_treatment(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        self.tool.as_ref().ok_or("no tool runs")?;
        self.run_edit(flip_run, cx).unwrap_or(Ok(()))
    }

    /// The card's remove button on edge `i`.
    pub fn drop_blend_edge(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(Err(why)) = self.run_edit(|r, d| drop_edge(r, d, i), cx) {
            self.say(why, cx);
        }
    }

    /// Add edge: clicks on the model add edges until the size is edited, FC1's promptAddMember.
    pub fn add_blend_edge(&mut self, cx: &mut Context<Self>) {
        self.offer_arm(EDGES, cx);
    }
}

/// The run's blend as the other treatment. A new one's step is named for it, an existing one's keeps its edit label.
fn flip_run(r: &mut tools::run::Run, d: &mut tools::Doc) -> Result<(), String> {
    let f = tools::feature(d, &r.feature).ok_or("the tool's feature is gone")?;
    let (next, aside) = treatment::flip(f, r.aside.as_ref())?;
    tools::replace(d, &r.feature, next)?;
    r.aside = Some(aside);
    if tools::feature(&r.before, &r.feature).is_none() {
        r.label = tr!("step.label.add", step = crate::timeline::labels::name_of(d, &r.feature));
    }
    Ok(())
}

/// Drops edge `i`. The last one gone, clicks on the model pick edges again, as FC1's tool with no members says
/// "Click an edge" and takes the next click, since the card that holds Add edge hides with no edges.
fn drop_edge(r: &mut tools::run::Run, d: &mut tools::Doc, i: usize) -> Result<(), String> {
    let Some(entry) = tools::entries(d, &r.feature, "edges").into_iter().nth(i) else { return Ok(()) };
    tools::set_target(d, &r.feature, "edges", entry, true, true)?;
    if tools::entries(d, &r.feature, "edges").is_empty() {
        r.set_arm(d, Some(EDGES));
    }
    Ok(())
}

#[cfg(test)]
#[path = "blend_tool_tests.rs"]
mod tests;
