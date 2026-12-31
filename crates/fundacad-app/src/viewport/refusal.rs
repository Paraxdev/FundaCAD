//! Why the build refuses a running tool's step: the engine's reason in the reader's words, shown at the tool while it
//! previews, and a refused step kept out of the document.

use fundacad_core::body_ids::same_but_map;
use gpui::Context;

use super::session::ToolRun;
use super::Viewport;
use crate::edgedrag::{self, Treatment};
use crate::i18n::{t, tr};
use crate::tools;

/// A part of the engine's sentence and the words that say the same.
const REASONS: [(&str, &str); 32] = [
    ("Shell: thickness must not be 0", "tool.refused.wallZero"),
    ("Draft: angle must be between", "tool.refused.draftRange"),
    ("draft failed for these faces", "tool.refused.draftFolds"),
    ("Draft failed (Standard_ConstructionError)", "tool.refused.draftFolds"),
    ("no face found to draft", "tool.refused.faceGone"),
    ("Extrude: distance must not be 0", "tool.refused.distanceZero"),
    ("Extrude: taper must be between", "tool.refused.taperRange"),
    ("could not taper this outline", "tool.refused.taperCloses"),
    ("the taper cannot bring a corner", "tool.refused.taperCloses"),
    ("doesn't reach any body", "tool.refused.cutMisses"),
    ("Cut removed nothing, the only bod", "tool.refused.cutHidden"),
    ("doesn't overlap any body", "tool.refused.intersectMisses"),
    ("Extrude: through all finds no body", "tool.refused.nothingAhead"),
    ("it is never reached", "tool.refused.targetNever"),
    ("the up to target lies on the start", "tool.refused.targetOnStart"),
    ("the end offset reaches back past the start", "tool.refused.endBeforeStart"),
    ("target must be parallel to the sketch", "tool.refused.targetTilted"),
    ("only a flat face can be a start or end target", "tool.refused.targetCurved"),
    ("Hole: diameter must be greater", "tool.refused.holeDiameter"),
    ("Hole: depth must be greater", "tool.refused.holeDepth"),
    ("Hole: the counterbore diameter (", "tool.refused.boreNarrow"),
    ("Hole: the counterbore depth (", "tool.refused.boreDeep"),
    ("Hole: the countersink diameter (", "tool.refused.sinkNarrow"),
    ("Hole: the countersink angle must be", "tool.refused.sinkAngle"),
    ("Hole: the countersink is deeper", "tool.refused.sinkDeep"),
    ("Hole: the face must be flat", "tool.hole.curved"),
    ("Hole: the face to drill is no longer", "tool.refused.faceGone"),
    ("the holes removed the whole body", "tool.refused.holeWhole"),
    ("the holes miss the body", MISSES),
    ("every hole misses the body", MISSES),
    ("nothing was hollowed", SOLID),
    ("needs an existing body", "tool.refused.noBody"),
];
/// The two that come as a note, since the body still builds.
const MISSES: &str = "tool.refused.holeMisses";
const SOLID: &str = "tool.refused.wallSolid";

/// The engine's sentence as the app says it, unchanged where it is none of the known ones.
pub(super) fn plain(message: &str) -> String {
    if let Some((_, rest)) = message.split_once("Shell failed with a wall of ") {
        let size = rest.split("mm").next().and_then(|n| n.parse::<f64>().ok());
        if let Some(size) = size {
            return tr!("tool.refused.wallThick", size = edgedrag::fmt_length(size));
        }
    }
    let known = REASONS.iter().find(|(part, _)| message.contains(part));
    known.map_or_else(|| message.to_owned(), |(_, key)| t(key))
}

/// An OK whose build is still to come, kept so a refusal opens the tool again.
pub(super) struct Unproved {
    pub run: ToolRun,
    pub revision: u64,
    pub key: String,
}

impl Viewport {
    /// Why the latest build refused the step `id`, or what a note says when the step did nothing.
    pub(super) fn step_refusal(&self, id: &str) -> Option<&str> {
        let idle = |m: &str| [MISSES, SOLID].iter().any(|key| m == t(key));
        let found = self.issues.iter().find(|i| i.feature_id == id && (!i.warning || idle(&i.message)))?;
        Some(&found.message)
    }

    /// Why the running tool's step does not build as it stands, for the box or the card that holds its values.
    pub fn tool_refusal(&self) -> Option<String> {
        let id = &self.tool.as_ref()?.feature;
        let why = self.step_refusal(id)?;
        let f = tools::feature(self.doc()?, id)?;
        let kind = match f["type"].as_str() {
            Some("fillet") => Treatment::Fillet,
            Some("chamfer") => Treatment::Chamfer,
            _ => return Some(why.to_owned()),
        };
        let edges = f["edges"].as_array().map_or(1, Vec::len);
        Some(edgedrag::refusal_reason(kind, edges, None, why))
    }

    /// Whether OK has to keep the tool open: the build on screen refuses what it would write. A step that was broken
    /// before the tool opened may still be changed.
    pub(super) fn holds_refused(&mut self, cx: &mut Context<Self>) -> bool {
        let changed = self.tool.as_ref().zip(self.doc()).is_some_and(|(t, d)| !t.broken && !same_but_map(d, &t.before));
        let Some(why) = self.tool_refusal().filter(|_| changed && !self.engine_behind()) else { return false };
        self.say(why, cx);
        true
    }

    /// The undo key of a committed step whose build has not answered yet.
    pub(super) fn unproved_key(&self) -> Option<String> {
        let sent = self.session.as_ref()?.sent;
        self.engine_behind().then(|| format!("unproved:{sent}"))
    }

    /// Takes back a step the build refused after its OK and opens its tool again, unless something else happened since.
    pub(super) fn prove_commit(&mut self, cx: &mut Context<Self>) {
        if self.unproved.as_ref().is_none_or(|u| self.build_done() < u.revision) {
            return;
        }
        let Some(u) = self.unproved.take() else { return };
        let sent = self.session.as_ref().map(|s| s.sent);
        let free = sent == Some(u.revision) && self.editing_step().is_none() && self.push.is_none();
        let Some(why) = self.step_refusal(&u.run.feature).map(str::to_owned).filter(|_| free && !u.run.broken) else {
            return;
        };
        if self.undo.take_open(&u.key).is_none() {
            return;
        }
        log::info!("{} does not build, its tool opens again: {why}", u.run.feature);
        self.tool = Some(u.run);
        self.win.runs += 1;
        self.gizmo_reset();
        self.blend_handle_reset();
        self.clear_selection(cx);
        self.show_built();
        cx.notify();
    }
}

#[cfg(test)]
#[path = "refusal_tests.rs"]
mod tests;
