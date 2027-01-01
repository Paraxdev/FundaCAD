//! Why the build refuses a running tool's step: the engine's reason in the reader's words, shown at the tool while it
//! previews, and a refused step kept out of the document.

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

/// A value written straight into a step, held against the later steps until the document changes again.
pub(super) struct Valued {
    feature: String,
    revision: u64,
    failing: Option<Vec<String>>,
}

impl Viewport {
    /// Why the latest build refused the step `id`, or what a note says when the step did nothing.
    pub(super) fn step_refusal(&self, id: &str) -> Option<&str> {
        let idle = |m: &str| [MISSES, SOLID].iter().any(|key| m == t(key));
        let found = self.issues.iter().find(|i| i.feature_id == id && (!i.warning || idle(&i.message)))?;
        Some(&found.message)
    }

    /// The steps the build of this very document refused, None while there is no whole one.
    pub fn failing(&self) -> Option<Vec<String>> {
        let whole = !self.engine_behind() && self.build_seen.unbuilt.is_none();
        whole.then(|| self.issues.iter().filter(|i| !i.warning).map(|i| i.feature_id.clone()).collect())
    }

    /// The first step after `id` that fails now and did not when `failing` was read.
    pub(super) fn later_refusal(&self, id: &str, failing: Option<&[String]>) -> Option<String> {
        let (doc, failing) = (self.doc()?, failing?);
        let after = doc.get("features")?.as_array()?.iter().skip(tools::index_of(doc, id)? + 1);
        let (step, why) = after
            .filter_map(|f| f["id"].as_str())
            .filter(|id| !failing.iter().any(|f| f == id))
            .find_map(|id| self.issues.iter().find(|i| i.feature_id == id && !i.warning).map(|i| (id, &i.message)))?;
        let name = crate::timeline::labels::name_of(doc, step);
        Some(tr!("field.problem.laterFails", name = name, message = why))
    }

    /// Holds the edit of `revision` to `feature` against the steps after it. `failing` is what failed before it.
    pub fn watch_value(&mut self, feature: String, revision: u64, failing: Option<Vec<String>>) {
        let was = self.valued.take().filter(|v| v.feature == feature && v.revision < revision);
        let failing = match (failing, was) {
            // The value right before may be what broke a step, so only one that failed ahead of both counts.
            (Some(mut now), Some(Valued { revision: last, failing: Some(was), .. })) if last + 1 == revision => {
                now.retain(|id| was.contains(id));
                Some(now)
            }
            (now, was) => now.or_else(|| was?.failing),
        };
        self.valued = Some(Valued { feature, revision, failing });
    }

    /// The later step the value last written into `feature` breaks.
    pub fn value_refusal(&self, feature: &str) -> Option<String> {
        let sent = self.session.as_ref()?.sent;
        let v = self.valued.as_ref().filter(|v| v.feature == feature && v.revision == sent)?;
        self.later_refusal(feature, v.failing.as_deref()).filter(|_| !self.engine_behind())
    }

    /// Why the running tool's step does not build as it stands, for the box or the card that holds its values.
    pub fn tool_refusal(&self) -> Option<String> {
        let run = self.tool.as_ref()?;
        let id = &run.feature;
        let Some(why) = self.step_refusal(id) else { return self.later_refusal(id, run.failing.as_deref()) };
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
        let changed = self.tool.as_ref().zip(self.doc()).is_some_and(|(t, d)| !t.broken && *d != t.before);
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
        let own = self.step_refusal(&u.run.feature).map(str::to_owned);
        let why = own.or_else(|| self.later_refusal(&u.run.feature, u.run.failing.as_deref()));
        let Some(why) = why.filter(|_| free && !u.run.broken) else { return };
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
