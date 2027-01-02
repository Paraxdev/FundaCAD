//! Why the build refuses a running tool's step: the engine's reason in the reader's words, shown at the tool while it
//! previews, and a refused step kept out of the document.

use fundacad_core::body_ids::same_but_map;
use gpui::Context;

use super::session::ToolRun;
use super::Viewport;
use crate::edgedrag::{self, Treatment};
use crate::i18n::sentences::{said, Known};
use crate::i18n::{t, tr};
use crate::tools;

const CAUSES: [Known; 6] = [
    ("it did not stop when asked", "viewport.engineCause.cancel"),
    ("it ended itself over a stalled job", "viewport.engineCause.stalled"),
    ("it stopped taking requests", "viewport.engineCause.reading"),
    ("exit code: {code}", "viewport.engineCause.code"),
    ("exit status: {code}", "viewport.engineCause.code"),
    ("signal: {code}", "viewport.engineCause.signal"),
];

/// Why the engine ended, in the reader's words.
pub(super) fn stop_cause(cause: &str) -> String {
    said(&CAUSES, cause).unwrap_or_else(|| cause.to_owned())
}

const REASONS: [Known; 301] = [
    ("the document is too large to send to the engine", "engine.tooLargeRefused"),
    ("the geometry kernel stopped while working on this", "viewport.engineStopped"),
    ("the geometry kernel crashed on this operation", "viewport.engineCrashed"),
    ("one operation stalled for over {n} s, the geometry kernel was restarted", "viewport.engineStalled"),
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
    ("Hole: no one spot of the curved face", "tool.refused.holeAxis"),
    ("Hole: a position is past the edge of the curved face", "tool.refused.holePast"),
    ("Hole: the face to drill is no longer", "tool.refused.faceGone"),
    ("the holes removed the whole body", "tool.refused.holeWhole"),
    ("the holes miss the body", MISSES),
    ("every hole misses the body", MISSES),
    ("nothing was hollowed", SOLID),
    ("needs an existing body", "tool.refused.noBody"),
    ("the target body no longer exists", "tool.refused.bodyGone"),
    ("the target body {_} no longer exists", "tool.refused.bodyGone"),
    ("the body it sits on no longer exists", "tool.refused.bodyGone"),
    ("the body to thread no longer exists", "tool.refused.bodyGone"),
    ("a body it cuts with no longer exists", "tool.refused.bodyGone"),
    ("no body called {_} exists", "tool.refused.bodyGone"),
    ("target body already consumed", "tool.refused.bodyGone"),
    ("tool bodies already consumed", "tool.refused.bodyGone"),
    ("the body to position is missing", "tool.refused.bodyGone"),
    (": no such body", "tool.refused.bodyGone"),
    ("the body of the target {_} no longer exists", "tool.refused.targetGone"),
    ("the target face was not found", "tool.refused.targetGone"),
    ("the target vertex was not found", "tool.refused.targetGone"),
    ("datum point {_} does not exist", "tool.refused.targetGone"),
    ("the 'up to' target surface wasn't found", "tool.refused.targetGone"),
    ("is no longer in the model", "tool.refused.faceGone"),
    ("no face found to", "tool.refused.faceGone"),
    ("the face was not found", "tool.refused.faceGone"),
    ("the edge this was picked on is gone", "tool.refused.edgeGone"),
    ("their edges are gone", "tool.refused.edgeGone"),
    ("no edge found to", "tool.refused.edgeGone"),
    ("are equally close (", "tool.refused.pickTied"),
    ("it was recovered by the surface it still lies in", "tool.refused.pickMoved"),
    ("was split or reshaped and no face facing that way", "tool.refused.pickSplit"),
    ("no flat face faces the way this one did", "tool.refused.pickSplit"),
    ("sits on has tilted, so the", "tool.refused.planeTilted"),
    ("face reference no longer identifies one face", "tool.refused.planeLost"),
    ("sits on is gone, so the", "tool.refused.planeLost"),
    ("no longer resolves, kept where it was", "tool.refused.planeLost"),
    ("did not build, fix that sketch first", "tool.refused.sketchFailed"),
    ("in the timeline, and a feature can only use what is above it", "tool.refused.tooEarly"),
    ("({_}) is a reference scan", "tool.refused.scan"),
    ("came out as a surface, not a solid", "tool.refused.surface"),
    ("is inside out, its faces point", "tool.refused.insideOut"),
    ("because the faces almost touched", "tool.refused.almostTouch"),
    ("on a second try with the shapes the other way round", "tool.refused.secondTry"),
    ("with the tool split into {n} pieces", "tool.refused.inPieces"),
    ("Join failed: nothing to join to", "tool.refused.joinNothing"),
    ("came out smaller than the body it started from", "tool.refused.joinTouches"),
    ("Join added no material", "tool.refused.joinInside"),
    ("Cut would remove all of", "tool.refused.cutAll"),
    ("may have left part of its tool uncut", "tool.refused.cutUnsure"),
    ("This cut closed a cavity inside the body", "tool.refused.cutCavity"),
    ("the profile doesn't overlap it", "tool.refused.intersectMisses"),
    ("a body cannot be both the target and the tool", "tool.refused.combineSelf"),
    ("no tool body overlaps the one being kept", "tool.refused.toolsMiss"),
    ("the tools cover all of it", "tool.refused.toolsCover"),
    ("the tools don't overlap the body", "tool.refused.toolsApart"),
    ("no longer in the model, the other tools were applied", "tool.refused.toolsGone"),
    ("can't heal after removing that face", "tool.refused.faceHeal"),
    ("no closed profile to", "tool.refused.noProfile"),
    ("has no closed area", "tool.refused.noProfile"),
    ("has no closed section", "tool.refused.noProfile"),
    ("no profile found under", "tool.refused.areaGone"),
    ("could not taper this", "tool.refused.taperCloses"),
    ("Emboss needs a closed sketch area", "tool.refused.engraveOpen"),
    ("the outline is too complex", "tool.refused.engraveComplex"),
    ("the face must be flat, a cylinder, a cone or a ball", "tool.refused.engraveFace"),
    ("the outline is too wide for a ball", "tool.refused.engraveBallWide"),
    ("the ball narrows the outline by up to {percent} % away", "tool.refused.engraveBallNarrows"),
    ("wrap all the way around", "tool.refused.engraveWraps"),
    ("runs all the way round the", "tool.refused.engraveWraps"),
    ("goes past the axis of", "tool.refused.engraveDeep"),
    ("reaches the axis of the inside face", "tool.refused.engraveDeep"),
    ("the engraving cuts through the wall", "tool.refused.engraveThrough"),
    ("runs past the face edge", "tool.refused.engravePastEdge"),
    ("runs past the edge of its face", "tool.refused.engravePastEdge"),
    ("does not fit the face or wall", "tool.refused.engravePastEdge"),
    ("could not be laid on the face and were left out", "tool.refused.engraveLeftOut"),
    ("could not be laid on this face", "tool.refused.engraveRefused"),
    ("no letter could be laid on the face", "tool.refused.engraveRefused"),
    ("could not lay the letters on the face", "tool.refused.engraveRefused"),
    ("the text is empty", "tool.refused.textEmpty"),
    ("removed the whole body", "tool.refused.wholeBody"),
    ("would remove the whole body", "tool.refused.wholeBody"),
    ("the push leaves nothing of", "tool.refused.wholeBody"),
    ("runs past the whole body", "tool.refused.wholeBody"),
    ("can't offset this face by that amount", "tool.refused.offsetFar"),
    ("that offset ran past what this surface can hold", "tool.refused.offsetFar"),
    ("could not move the face that far", "tool.refused.offsetFar"),
    ("meet before it gets that far", "tool.refused.offsetFar"),
    ("past the sharp corner it rounds", "tool.refused.offsetFar"),
    ("it is freeform and wraps around", "tool.refused.pushWraps"),
    ("the face turns back on itself along the axis", "tool.refused.pushWraps"),
    ("it leaves no valid solid", "tool.refused.pushInvalid"),
    ("into a valid solid", "tool.refused.pushInvalid"),
    ("it's a single mesh facet", "tool.refused.facet"),
    ("the face is parallel to the 'up to' surface", "tool.refused.pushParallel"),
    ("'up to' offset reaches back past the face", "tool.refused.endBeforeStart"),
    ("already lies on its 'up to' target", "tool.refused.pushOnTarget"),
    ("the face runs along the axis", "tool.refused.pushSideways"),
    ("do not all run along one axis", "tool.refused.pushNoAxis"),
    ("has no walls around it to run along", "tool.refused.pushNoAxis"),
    ("the offset broke through the outside of", "tool.refused.brokeThrough"),
    ("distance must not be 0", "tool.refused.offsetZero"),
    ("can't round this corner again", "tool.refused.cornerLost"),
    ("can't find the wall again on the sharp corner", "tool.refused.cornerLost"),
    ("the corner's edge is gone", "tool.refused.cornerLost"),
    ("to that size, the result wouldn't be a valid solid", "tool.refused.sizeInvalid"),
    ("would no longer meet it. Turn on Tangent faces follow", "tool.refused.sizeAlone"),
    ("it goes on its own is R{size}", "tool.refused.sizeFollow"),
    ("the tube can't be wider than its ring", "tool.refused.tubeWide"),
    ("the tube radius must be smaller than the ring radius", "tool.refused.tubeWide"),
    ("radius has to stay above zero", "tool.refused.sizeZero"),
    ("that size cuts the body apart", "tool.refused.sizeApart"),
    ("can't resize these faces together", "tool.refused.sizeTogether"),
    ("at that size the face disappears", "tool.refused.sizeVanish"),
    ("would leave a step in the face", "tool.refused.sizeStep"),
    ("the two radii must differ", "tool.refused.coneEqual"),
    ("Revolve: angle must not be 0", "tool.refused.turnZero"),
    ("probably crosses the axis of revolution", "tool.refused.axisCrossed"),
    ("every turn would run into the one before", "tool.refused.pitchLow"),
    ("a climbing revolve needs a profile that sits off to one side", "tool.refused.climbCentered"),
    ("the climbing sweep failed", "tool.refused.climbFailed"),
    ("loft needs at least two profiles", "tool.refused.loftTwo"),
    ("the kernel cannot hold the ends of these profiles", "tool.refused.loftEnds"),
    ("the skin folds over itself with this strength", "tool.refused.loftStrength"),
    ("Loft failed to blend these profiles", "tool.refused.loftFailed"),
    ("so it has nothing to be tangent to", "tool.refused.loftTangent"),
    ("has no curve to follow", "tool.refused.pathEmpty"),
    ("of the path branch,", "tool.refused.pathBranches"),
    ("of the path sketch branch", "tool.refused.pathBranches"),
    ("the path edges branch", "tool.refused.pathBranches"),
    ("pick edges that follow one another", "tool.refused.pathApart"),
    ("the path falls into pieces", "tool.refused.pathApart"),
    ("the path sketch has {n} separate lines of curves", "tool.refused.pathLongest"),
    ("no edge was found for the path", "tool.refused.pathGone"),
    ("its path edges are on is not there", "tool.refused.pathGone"),
    (": pick a path to follow", "tool.refused.pathMissing"),
    ("the path turns straight back on itself", "tool.refused.pathBack"),
    ("the path has a point without a direction", "tool.refused.pathPoint"),
    ("a bend radius of {size} does not fit", "tool.refused.bendRadius"),
    ("a bend radius of {size} is too tight", "tool.refused.bendRadius"),
    ("joins curves that do not lie in one plane", "tool.refused.bendFlat"),
    ("the path bends with a radius of {radius}, a pipe {_} wide needs more than {needs}.", "tool.refused.pipeBend"),
    ("is too short for the corners on its ends", "tool.refused.pipeShort"),
    ("the pipe runs into itself", "tool.refused.pipeSelf"),
    ("leaves no hole in a pipe {_} wide, it has to be thinner than {size}.", "tool.refused.pipeWall"),
    ("the kernel could not build this pipe", "tool.refused.pipeFailed"),
    ("Round it to twist or scale the sweep", "tool.refused.sweepCorner"),
    ("a closed path has no end to twist or scale towards", "tool.refused.sweepClosed"),
    ("to twist or scale it, it is {away} away.", "tool.refused.sweepAway"),
    ("the path starts within the plane of the profile", "tool.refused.sweepFlat"),
    ("the profile folds over itself where the path bends", "tool.refused.sweepFolds"),
    ("the kernel could not build this sweep", "tool.refused.sweepFailed"),
    ("the copies overlap and could not be fused", "tool.refused.copiesOverlap"),
    ("Pattern: {_} must be at most {n} (got", "tool.refused.copiesMany"),
    ("{missed} of {total} copies miss", "tool.refused.copiesMiss"),
    ("the path has room for {fit} over", "tool.refused.copiesRoom"),
    ("the offsets leave nothing of the path", "tool.refused.copiesOffsets"),
    ("this pattern turns about no longer resolves", "tool.refused.copiesAxis"),
    ("has no cut or join to repeat", "tool.refused.copiesNothing"),
    ("to repeat.", "tool.refused.copiesNothing"),
    ("the line never meets the part", "tool.refused.ribMisses"),
    ("the part is open on the far side", "tool.refused.ribOpen"),
    ("lies inside the part, there is nothing to fill", "tool.rib.lineInside"),
    ("needs a thickness greater than 0", "tool.refused.thicknessZero"),
    ("the thickness is zero", "tool.refused.thicknessZero"),
    ("needs a thickness2 greater than 0", "tool.refused.thicknessZero"),
    ("needs a depth greater than 0", "tool.refused.depthZero"),
    ("the depth must be greater than 0", "tool.refused.depthZero"),
    ("has only closed areas, a", "tool.rib.onlyAreas"),
    ("the wall is too thick for curve", "tool.refused.wallCurve"),
    ("the wall is thicker than the radius of", "tool.refused.wallCurve"),
    ("meet at too sharp an angle for a wall", "tool.refused.wallSharp"),
    ("does not close into one outline", "tool.refused.wallOutline"),
    ("the kernel could not merge the wall into the body", "tool.refused.wallMerge"),
    ("is not in sketch", "tool.refused.curveGone"),
    ("has no curves for", "tool.refused.noCurves"),
    ("a sketch it cuts with has no curves", "tool.refused.noCurves"),
    ("this sketch has no curves to divide", "tool.refused.noCurves"),
    (": select faces of one body", "tool.refused.oneBody"),
    ("needs a flat or a regularly-curved face", "tool.refused.regularFace"),
    ("Split needs a plane, face, sketch or body", "tool.refused.splitTool"),
    ("the plane does not intersect the body", "tool.refused.splitMisses"),
    ("the cutters do not go through the body", "tool.refused.splitMisses"),
    ("a cutter ends inside the body", "tool.refused.splitShort"),
    ("a body cannot be cut by itself", "tool.refused.splitSelf"),
    ("the surface of the picked face cannot be used to cut", "tool.refused.splitFailed"),
    ("a body it cuts with is not solid", "tool.refused.splitFailed"),
    ("the kernel could not cut the body this way", "tool.refused.splitFailed"),
    ("could not be imprinted onto the face", "tool.refused.splitFailed"),
    ("no piece lies in front of every cutter", "tool.refused.splitFront"),
    ("these curves don't divide the face", "tool.refused.divideShort"),
    ("there is nothing to separate", "tool.refused.separateOne"),
    ("Separate found no body made of several solids", "tool.refused.separateOne"),
    ("it has to be narrower than the {pitch} mm pitch", "tool.refused.threadWide"),
    ("deeper than the shaft's radius", "tool.refused.threadDeep"),
    ("the thread split the body in two", "tool.refused.threadDeep"),
    ("leaves no length of the face to thread", "tool.refused.threadShort"),
    ("shorter than one groove of this profile", "tool.refused.threadShort"),
    ("has no length along its axis", "tool.refused.threadShort"),
    ("the face must be round, a shaft or a bore", "tool.refused.threadRound"),
    ("could not sweep the thread into the body", "tool.refused.threadFailed"),
    ("select one closed loop without gaps or branches", "tool.refused.patchLoop"),
    ("select a loop that lies in one plane", "tool.refused.patchFlat"),
    ("reselect the boundary edges on one body", "tool.refused.patchPicks"),
    ("its faces do not close into a solid", "tool.refused.freeformFolds"),
    ("its faces could not be sewn", "tool.refused.freeformFolds"),
    ("four sided ones are the most one body can have", "tool.refused.freeformMany"),
    ("an open surface cannot join, cut or intersect", "tool.refused.freeformOpen"),
    ("its faces lie up to {off} mm off the smooth surface", "tool.refused.freeformCoarse"),
    ("in this sketch has a radius of", "tool.refused.sketchZero"),
    ("in this sketch has a zero", "tool.refused.sketchZero"),
    ("no font was found on this device", "tool.refused.noFont"),
    ("no installed font could draw the text", "tool.refused.noFont"),
    ("a mate reference no longer resolves", "tool.refused.mateLost"),
    ("stored geometry is not a valid", "tool.refused.importBroken"),
    ("stored geometry decoded to an empty shape", "tool.refused.importBroken"),
    ("payload is not a valid BREP", "tool.refused.importBroken"),
    ("imported body has no geometry", "tool.refused.importBroken"),
    ("falling back to unnamed bodies", "tool.refused.importNames"),
    ("points {a} and {b} are at the same place", "tool.refused.curveSame"),
    ("needs at least {n} points, it has", "tool.refused.curvePoints"),
    ("the last point is at the same place as the first", "tool.refused.curveClosed"),
    ("the two ends already touch, there is nothing to bridge", "tool.refused.bridgeTouch"),
    ("strength must be more than 0 and at most {most}, it is", "tool.refused.bridgeStrength"),
    ("curve it joins is not there any more", "tool.refused.bridgeGone"),
    ("curve has no free end there", "tool.refused.bridgeClosed"),
    ("end, pick an end that is free", "tool.refused.bridgeMeets"),
    ("both sides are the same, pick another one to cross", "tool.refused.crossSame"),
    ("two planes cross in an endless line", "tool.refused.crossPlanes"),
    ("the kernel could not cross these two", "tool.refused.crossFailed"),
    ("the two do not cross", "tool.refused.crossMisses"),
    ("a body it runs on no longer exists", "tool.refused.bodyGone"),
    ("makes {_} copies, at most {n} are possible", "tool.refused.copiesMany"),
    ("copies, it takes at most {n}: lower its count", "tool.refused.copiesMany"),
    ("which cannot be patterned", "tool.refused.copiesKind"),
    ("names no datum axis above this pattern", "tool.refused.copiesAxisGone"),
    ("must be 0 or more (got", "tool.refused.notNegative"),
    ("the lead-in must not be negative", "tool.refused.notNegative"),
    ("can't take these rounds off together", "tool.refused.roundsTogether"),
    ("turn back on themselves, a rib needs", "tool.refused.ribBack"),
    ("is a construction curve", "tool.refused.wallConstruction"),
    ("a thin wall follows lines, arcs", "tool.refused.wallCurves"),
    ("follows lines and arcs", "tool.refused.ribCurves"),
    ("move the plane to split there", "tool.refused.splitSome"),
    ("move them to split there", "tool.refused.splitSome"),
    ("split {_} into {n} pieces", "tool.refused.bodyPieces"),
    ("is not a closed solid", "tool.refused.surface"),
    ("is a surface, not a solid", "tool.refused.surface"),
    ("is not one clean solid", "tool.refused.notClean"),
    ("has faces that point the wrong way", "tool.refused.notClean"),
    ("the face is not on this body", "tool.refused.faceGone"),
    ("Press/Pull: taper must be between", "tool.refused.taperRange"),
    ("could not store the imported geometry", "tool.refused.importStore"),
    ("the geometry for this imported body is missing", "tool.refused.importBroken"),
    ("with no axis, pick a round or flat face", "tool.refused.mateAxis"),
    ("mechanism: the ground {_} is missing", "tool.refused.mechGround"),
    ("which is missing or was consumed", "tool.refused.bodyGone"),
    ("no longer resolves on", "tool.refused.mateLost"),
    ("a joint joins two bodies", "tool.refused.mechSame"),
    ("is below its lowest value, {limit} {unit}", "tool.refused.mechLow"),
    ("is above its highest value, {limit} {unit}", "tool.refused.mechHigh"),
    ("the joints cannot all be met, {joint} stays", "tool.refused.mechApart"),
    ("it locks near {near} {unit} where", "tool.refused.mechLocks"),
    ("it locks near {near} {unit}", "tool.refused.mechLocks"),
    ("no joint holds the ground", "tool.refused.mechHeld"),
    ("left free besides the drive", "tool.refused.mechFree"),
    ("no drive, the joints were closed as modeled", "tool.refused.mechNoDrive"),
    ("it would collapse the body flat", "tool.refused.scaleZero"),
    ("must be greater than 0", "tool.refused.notPositive"),
    ("at least one radius must be greater", "tool.refused.notPositive"),
    ("radii must not be negative", "tool.refused.notPositive"),
];
/// The two that come as a note, since the body still builds.
const MISSES: &str = "tool.refused.holeMisses";
const SOLID: &str = "tool.refused.wallSolid";

/// The engine's sentence as the app says it, unchanged where it is none of the known ones.
pub(crate) fn plain(message: &str) -> String {
    if let Some((_, rest)) = message.split_once("Shell failed with a wall of ") {
        let size = rest.split("mm").next().and_then(|n| n.parse::<f64>().ok());
        if let Some(size) = size {
            return tr!("tool.refused.wallThick", size = edgedrag::fmt_length(size));
        }
    }
    if message.starts_with("The body came out with no faces") {
        return tr!("document.faceless", far = if message.contains("within 1 km") { "yes" } else { "no" });
    }
    blend(message)
        .or_else(|| super::enclosure::said(message))
        .or_else(|| said(&REASONS, message))
        .unwrap_or_else(|| message.to_owned())
}

/// Why a running fillet or chamfer of `n` edges is refused.
pub(super) fn blend_reason(kind: Treatment, n: usize, code: Option<&str>, message: &str) -> String {
    let coded = edgedrag::refusal_reason(kind, n, code, message);
    if message.ends_with(&coded) {
        Some(plain(message)).filter(|p| p != message).unwrap_or(coded)
    } else {
        coded
    }
}

/// A failed fillet or chamfer, whose sentence names the edges it could not take.
fn blend(message: &str) -> Option<String> {
    let kind = match () {
        _ if ["Fillet failed on ", "can't fillet ", "Fillet changed "].iter().any(|s| message.contains(s)) => {
            Treatment::Fillet
        }
        _ if ["Chamfer failed on ", "can't chamfer ", "Chamfer changed "].iter().any(|s| message.contains(s)) => {
            Treatment::Chamfer
        }
        _ if message.contains("the fillet used its plain rounded section") => return Some(t("tool.fillet.plainHere")),
        _ => return None,
    };
    let has = |part: &str| message.contains(part);
    let n = if has("selected edges") || has("of the edges") { 2 } else { 1 };
    let code = match () {
        _ if has(" is a seam") || has(" are seams") => "edgeIsSeam",
        _ if has("already smooth") => "edgeAlreadySmooth",
        _ if has("faces change along it") || has("cannot maintain continuity along this edge") => {
            return Some(edgedrag::refusal_reason(kind, n, None, message))
        }
        _ if has("a sliver left") => return Some(t("tool.fillet.sliver")),
        _ if has("changed nothing on") => return Some(tr!("tool.fillet.changedNothing", kind = kind.kind(), n = n)),
        _ if has("folds back over") => "blendFoldsOver",
        _ if has("fits up to") || has("maller value") || has("Try a smaller size") => "blendTooLarge",
        _ if has("No size fits") || has("at ANY size") || has("none of the smaller sizes") => "blendHasNoEnd",
        _ if has("mm ") || has("at this size") => return Some(tr!("pick.blendNotAtSize", kind = kind.kind(), n = n)),
        _ => return None,
    };
    Some(edgedrag::refusal_reason(kind, n, Some(code), message))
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

    /// What failed before the edit about to be made beside the running tool, or before the ones still to be built.
    pub(super) fn failed_beside(&self) -> Option<Vec<String>> {
        let sent = self.session.as_ref()?.sent;
        let waiting = self.tool.as_ref()?.beside.as_ref().filter(|(at, _)| *at == sent);
        waiting.map(|(_, failed)| failed.clone()).or_else(|| self.failing())
    }

    /// Has the build of the edit just made beside the running tool say which steps that edit broke. When a value of
    /// the tool was still being built nobody can tell, and no later step is held against the tool.
    pub(super) fn edited_beside(&mut self, failed: Option<Vec<String>>) {
        let sent = self.session.as_ref().map_or(0, |s| s.sent);
        let Some(run) = self.tool.as_mut() else { return };
        run.beside = failed.map(|f| (sent, f));
        if run.beside.is_none() {
            run.failing = None;
        }
    }

    pub(super) fn settle_beside(&mut self) {
        let run = self.tool.as_ref().or_else(|| self.unproved.as_ref().map(|u| &u.run));
        if run.is_none_or(|r| r.beside.is_none()) {
            return;
        }
        let (Some(now), Some(sent)) = (self.failing(), self.session.as_ref().map(|s| s.sent)) else { return };
        let Some(run) = self.tool.as_mut().or(self.unproved.as_mut().map(|u| &mut u.run)) else { return };
        let Some((at, was)) = run.beside.take() else { return };
        run.failing = run.failing.take().filter(|_| at == sent).map(|mut failing| {
            failing.retain(|id| now.contains(id) || !was.contains(id));
            failing.extend(now.into_iter().filter(|id| !was.contains(id)));
            failing
        });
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
        match self.step_refusal(id) {
            Some(why) => Some(why.to_owned()),
            None => self.later_refusal(id, run.failing.as_deref()),
        }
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

    /// An undo or a redo took the step of `key`. A step undone unproved waits, and is proved once a redo brings it back.
    pub(super) fn unproved_stepped(&mut self, undo: bool, key: Option<&str>) {
        let Some(u) = self.unproved.as_mut().filter(|u| key == Some(u.key.as_str())) else { return };
        if undo {
            u.revision = u64::MAX;
        } else if let Some(s) = &self.session {
            u.revision = s.sent;
            self.undo.reopen_last();
        }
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
