//! Merging a new solid into the model and body to body booleans, `_combine` of handler_util.py and
//! `_boolean_into_bodies`, `_do_boolean`, `_noop_eps` and `_sealed_void_diag` of booleans.py.

use std::collections::HashSet;

use fundacad_core::schema::{BooleanFeature, Operation};
use glam::DVec3;
use opencascade::primitives::Shape;
use serde_json::json;

use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, BoolKind, KResult, Kind};
use crate::par::Shared;

/// A change smaller than this counts as nothing happening.
fn noop_eps(reference: f64) -> f64 {
    1e-6f64.max(1e-4 * reference)
}

/// Whether a `change` in volume too small for `noop_eps` is real, which `piece`, the material the operation is about,
/// tells from noise: it is empty when two shapes only touch, however large they are. `least` is the smaller operand.
fn confirmed_by(change: f64, piece: KResult<Shape>, least: f64) -> bool {
    let Ok(piece) = piece else { return false };
    if kernel::count(&piece, Kind::Solid) == 0 {
        return false;
    }
    let held = kernel::volume_precise(&piece).abs();
    held > 1e-6f64.max(1e-6 * least) && (change - held).abs() <= 0.5 * held
}

fn vol(s: &Shape) -> f64 {
    signed_vol(s).abs()
}

fn signed_vol(s: &Shape) -> f64 {
    if kernel::is_null(s) {
        return 0.0;
    }
    crate::bench::phase("volume", || kernel::volume(s))
}

/// Whether a join's volume looks like a real merge: more than the bodies held,
/// less than the bodies plus the whole tool.
fn join_fits(merged: f64, hit: f64, prism: f64) -> bool {
    merged >= hit - noop_eps(hit) && merged > hit + noop_eps(prism) && merged < hit + prism - noop_eps(prism)
}

/// A body's signed volume, from the memo when a feature already measured it.
fn body_vol(ctx: &Ctx, index: usize) -> f64 {
    ctx.known_volume(index).unwrap_or_else(|| signed_vol(ctx.bodies[index].shape()))
}

/// The operand volumes `serial_bool_known` takes for the first of a run of
/// booleans; after that the base is an intermediate nobody measured.
fn first_known(step: usize, base: f64, tool: f64) -> Vec<f64> {
    if step == 0 {
        vec![base, tool]
    } else {
        Vec::new()
    }
}

fn overlap(a: Option<[f64; 6]>, b: Option<[f64; 6]>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    let tol = 1e-6;
    a[0] <= b[3] + tol
        && a[3] >= b[0] - tol
        && a[1] <= b[4] + tol
        && a[4] >= b[1] - tol
        && a[2] <= b[5] + tol
        && a[5] >= b[2] - tol
}

/// How far apart two solids may lie and still touch, in mm.
const TOUCH: f64 = 1e-4;

/// Whether the solids of two shapes really meet. Their boxes do not say so: a ring's holds everything inside the ring.
/// A distance the kernel cannot find counts as a meeting.
fn solids_meet(a: &Shape, b: &Shape) -> bool {
    let (a, b) = (kernel::subshapes(a, Kind::Solid), kernel::subshapes(b, Kind::Solid));
    a.iter().any(|a| b.iter().any(|b| a.distance(b, 0.0).map_or(true, |d| d.inner_solution || d.value <= TOUCH)))
}

/// `_in_slices`: `solid` chopped into `n` slabs across its `rank`th longest axis (0 is the longest), so the kernel
/// meets short intersection curves instead of one long one. Fewer pieces come back when a plane misses, the caller
/// only needs two.
fn in_slices(solid: &Shape, n: usize, rank: usize) -> Vec<Shape> {
    let Some(bb) = kernel::bbox(solid) else {
        return Vec::new();
    };
    let span = [bb[3] - bb[0], bb[4] - bb[1], bb[5] - bb[2]];
    let mut axes = [0usize, 1, 2];
    axes.sort_by(|&a, &b| span[b].total_cmp(&span[a]));
    let axis = axes[rank.min(2)];
    let mut normal = DVec3::ZERO;
    normal[axis] = 1.0;
    let xdir = if axis == 0 { DVec3::Y } else { DVec3::X };
    let mut pieces = vec![solid.clone()];
    for k in 1..n {
        let at = bb[axis] + span[axis] * k as f64 / n as f64;
        let mut cut = Vec::new();
        for piece in &pieces {
            let split = super::split::split_by_plane(piece, normal * at, normal, xdir);
            let mut solids = Vec::new();
            if let Ok((tops, bottoms)) = split {
                for p in tops.iter().chain(bottoms.iter()) {
                    solids.extend(kernel::subshapes(p, Kind::Solid));
                }
            }
            if solids.is_empty() {
                cut.push(piece.clone());
            } else {
                cut.append(&mut solids);
            }
        }
        pieces = cut;
    }
    pieces
}

/// `_retried_in_slices`, only where the alternative was to raise. A long swept tool nearly parallel to the face
/// it meets makes OCCT hand the argument back as done, or fuse into a disjoint lump, while the tool in slabs works.
/// A fuse tries two then four slabs across the longest axis with `accept` as its test, a cut two slabs across each
/// axis (see `sliced_cut`). `Ok(None)` is a true miss, an `Err` is the kernel refusing every slicing and says nothing
/// about reach. The flag says no second slicing confirmed how much a cut removes. A cut a second slicing confirmed
/// is the whole cut, so only the others are noted as a fallback to check.
fn retried_in_slices(
    shape: &Shape,
    tool: &Shape,
    kind: BoolKind,
    accept: Option<&dyn Fn(&Shape) -> bool>,
) -> KResult<Option<(Shape, bool)>> {
    let boolean = |a: &Shape, b: &Shape| kernel::serial_bool(a, &[b], kind);
    let got = match (kind, accept) {
        (BoolKind::Cut, None) => {
            let slicing = |rank| Slicing::made(shape, &in_slices(tool, 2, rank), &boolean, &vol);
            let (first, second) = slicings_beside(shape, tool, &slicing);
            let third = std::iter::once_with(|| slicing(2));
            let mut best = sliced_cut(vol(shape), [first, second].into_iter().chain(third))?;
            // The second was cut from a copy, a body keeps its own faces.
            if let Some(c) = best.as_mut().filter(|c| c.attempt == 1) {
                if let Some(Slicing { cut: Ok((own, _)), .. }) = slicing(1) {
                    c.shape = own;
                }
            }
            best.map(|c| (c.shape, c.pieces, c.doubtful, c.confirmed))
        }
        _ => {
            let changed = |s: &Shape| (vol(s) - vol(shape)).abs() > noop_eps(vol(shape));
            let attempts = [2usize, 4].into_iter().map(|n| in_slices(tool, n, 0));
            sliced(shape, attempts, accept.unwrap_or(&changed), &boolean)?.map(|(s, n)| (s, n, false, false))
        }
    };
    Ok(got.map(|(out, pieces, doubtful, confirmed)| {
        if !confirmed {
            kernel::note_fallback(kind, kernel::Rung::Slices(pieces));
        }
        (out, doubtful)
    }))
}

/// How far two slicings may differ in what they cut, as a share of the larger, and still be the same cut. Seam
/// noise between whole cuts is under 0.5 %, the partial ones seen lose 25 % or more.
const SLICINGS_AGREE: f64 = 0.02;

/// What cutting with one slicing's pieces gave, and its volume.
struct Slicing {
    pieces: usize,
    cut: KResult<(Shape, f64)>,
}

impl Slicing {
    /// Nothing when the planes missed the tool.
    fn made(
        shape: &Shape,
        pieces: &[Shape],
        boolean: &dyn Fn(&Shape, &Shape) -> KResult<Shape>,
        volume: &dyn Fn(&Shape) -> f64,
    ) -> Option<Slicing> {
        let cut = || {
            let out = pieces.iter().try_fold(shape.clone(), |out, piece| boolean(&out, piece))?;
            let left = volume(&out);
            Ok((out, left))
        };
        (pieces.len() >= 2).then(|| Slicing { pieces: pieces.len(), cut: cut() })
    }
}

/// The slicings across the two longest axes, side by side, since at least two are always compared. The second works
/// on copies, two threads must not meet in one shape.
fn slicings_beside(
    shape: &Shape,
    tool: &Shape,
    slicing: &dyn Fn(usize) -> Option<Slicing>,
) -> (Option<Slicing>, Option<Slicing>) {
    let (Ok(shape), Ok(tool)) = (kernel::copy_topology(shape), kernel::copy_topology(tool)) else {
        return (slicing(0), slicing(1));
    };
    let copies = Shared((shape, tool));
    let (token, beat) = (crate::cancel::token(), crate::heartbeat::current());
    std::thread::scope(|s| {
        let second = s.spawn(move || {
            let _cancel = crate::cancel::install(token);
            let _beat = crate::heartbeat::install(beat);
            let (shape, tool) = copies.get();
            let boolean = |a: &Shape, b: &Shape| kernel::serial_bool(a, &[b], BoolKind::Cut);
            Shared(kernel::noting_fallbacks(|| Slicing::made(shape, &in_slices(tool, 2, 1), &boolean, &vol)))
        });
        let first = slicing(0);
        let Ok(Shared((second, notes))) = second.join() else {
            return (first, slicing(1));
        };
        for f in notes {
            kernel::note_fallback(f.kind, f.rung);
        }
        (first, second)
    })
}

struct SlicedCut {
    shape: Shape,
    /// Which of the attempts it came from.
    attempt: usize,
    pieces: usize,
    doubtful: bool,
    confirmed: bool,
}

/// A long helical tool sliced along its own axis comes back as long helices the kernel still cuts half-way and
/// reports as done, so for a cut the slicings across each axis are compared by the volume they remove. A cut cannot
/// remove too much, so the largest is kept. It is only trusted once a second slicing agrees; with none agreeing after
/// two or more ran, or after the kernel refused another, it is `doubtful`. A lone slicing is trusted when every other
/// axis's planes missed the tool, since nothing contradicts it.
fn sliced_cut(before: f64, attempts: impl IntoIterator<Item = Option<Slicing>>) -> KResult<Option<SlicedCut>> {
    let mut best: Option<(Shape, usize, usize, f64)> = None;
    let (mut ran, mut agreed) = (0, false);
    let mut refused = None;
    for (attempt, slicing) in attempts.into_iter().enumerate() {
        let Some(Slicing { pieces, cut }) = slicing else { continue };
        let (out, left) = match cut {
            Ok(cut) => cut,
            Err(e) => {
                refused = Some(e);
                continue;
            }
        };
        ran += 1;
        let removed = before - left;
        if let Some((.., top)) = &best {
            if (removed - top).abs() <= SLICINGS_AGREE * removed.max(*top) {
                agreed = true;
                break;
            }
        }
        if removed > noop_eps(before) && best.as_ref().is_none_or(|(.., top)| removed > *top) {
            best = Some((out, attempt, pieces, removed));
        }
    }
    match (best, refused) {
        (Some((shape, attempt, pieces, _)), refused) => Ok(Some(SlicedCut {
            attempt,
            pieces,
            doubtful: !agreed && (ran >= 2 || refused.is_some()),
            confirmed: agreed && whole(&shape),
            shape,
        })),
        (None, Some(e)) if ran == 0 => Err(e),
        _ => Ok(None),
    }
}

/// Two slicings can remove the same volume while the kept one carries a skin of no volume on its own seam.
fn whole(shape: &Shape) -> bool {
    crate::bench::phase("sliced_cut_check", || {
        crate::soundness::of(shape).fault().is_none() && shape.is_valid().unwrap_or(false)
    })
}

/// `retried_in_slices` with the slicing and the boolean handed in, and the
/// number of pieces the taken result was made from.
fn sliced(
    shape: &Shape,
    attempts: impl IntoIterator<Item = Vec<Shape>>,
    accept: &dyn Fn(&Shape) -> bool,
    boolean: &dyn Fn(&Shape, &Shape) -> KResult<Shape>,
) -> KResult<Option<(Shape, usize)>> {
    let mut refused = None;
    let mut ran = false;
    for pieces in attempts {
        if pieces.len() < 2 {
            break;
        }
        match pieces.iter().try_fold(shape.clone(), |out, piece| boolean(&out, piece)) {
            Ok(out) if accept(&out) => return Ok(Some((out, pieces.len()))),
            Ok(_) => ran = true,
            Err(e) => refused = Some(e),
        }
    }
    match refused {
        Some(e) if !ran => Err(e),
        _ => Ok(None),
    }
}

const HIDDEN_PROBES: usize = 4;

/// Whether cutting `tool` out of `body` takes material, by the measure the cut itself is held to. Bounding
/// boxes do not say so: a ring's box holds everything inside the ring.
fn cut_bites(body: &Shape, tool: &Shape, tool_vol: f64) -> bool {
    let Ok(left) = kernel::serial_bool(body, &[tool], BoolKind::Cut) else {
        return false;
    };
    let removed = kernel::volume_precise(body).abs() - kernel::volume_precise(&left).abs();
    removed >= noop_eps(tool_vol) || kernel::count(&left, Kind::Solid) > kernel::count(body, Kind::Solid)
}

/// What a cut that removed nothing tells the user. `unseen` counts hidden bodies it would have cut, `recorded`
/// says they come from the extrude's own `hiddenBodies`, which showing a body now does not change.
fn cut_missed(extrude: bool, unseen: usize, recorded: bool) -> &'static str {
    match (unseen, recorded) {
        (0, _) if extrude => "Cut removed nothing, the extrude doesn't reach any body. Drag the other way, or use Join.",
        (0, _) => "Cut removed nothing, the shape doesn't reach any body. Move it into one, or use Join.",
        (1, false) => "Cut removed nothing, the only body it reaches is hidden. Show it, or name it as the target.",
        (_, false) => "Cut removed nothing, the only bodies it reaches are hidden. Show one, or name it as the target.",
        (1, true) => "Cut removed nothing, the only body it reaches was hidden when the extrude was made. Drag the other way, or make the extrude again with the body shown.",
        (_, true) => "Cut removed nothing, the only bodies it reaches were hidden when the extrude was made. Drag the other way, or make the extrude again with one shown.",
    }
}

/// `_combine`: merge a solid a feature made as its `operation` and `targets` ask, `name` labelling a new body.
/// Named `targets` are acted on hidden or not, otherwise every reached solid body not in `hidden` (the live eye states
/// unless the caller records its own set).
pub fn combine(
    ctx: &mut Ctx,
    feature_id: &str,
    solid: Shape,
    operation: Option<&Operation>,
    targets: Option<&[String]>,
    hidden: Option<HashSet<String>>,
    name: Option<&str>,
) -> FResult {
    let op = operation.map_or("new", Operation::as_str);
    let targets = targets.filter(|t| !t.is_empty());
    let extrude = ctx.timeline.iter().any(|s| s.id == feature_id && s.kind == "extrude");
    let recorded = extrude && hidden.is_some();
    let hidden = match targets {
        Some(_) => HashSet::new(),
        None => hidden.unwrap_or_else(|| ctx.hidden_bodies.clone()),
    };
    let name = name.map(str::to_owned);
    if op == "new" {
        ctx.new_body(solid, name, None);
        return Ok(());
    }
    let mut candidates: Vec<usize> = (0..ctx.bodies.len()).collect();
    if let Some(targets) = targets {
        let have: HashSet<&str> = ctx.bodies.iter().map(|b| b.id.as_str()).collect();
        let mut missing: Vec<&str> = targets.iter().map(String::as_str).filter(|t| !have.contains(t)).collect();
        missing.sort_unstable();
        missing.dedup();
        if !missing.is_empty() {
            return Err(Fail::msg(format!(
                "no body called {} exists at this point in the timeline, check the ids against the last build.",
                missing.join(", ")
            )));
        }
        candidates.retain(|&i| targets.contains(&ctx.bodies[i].id));
        if let Some(&i) = candidates.iter().find(|&&i| ctx.bodies[i].scan) {
            return Err(ctx.scan_refusal(i, "a join, cut or intersect"));
        }
    }
    // A standalone face can overlap the extrusion but has no volume to
    // cut or join. Keep patches out of automatic targets and hidden probes.
    candidates.retain(|&i| {
        let body = &ctx.bodies[i];
        !body.scan && (targets.is_some() || kernel::count(body.shape(), Kind::Solid) > 0)
    });
    let (skipped, candidates): (Vec<usize>, Vec<usize>) =
        candidates.into_iter().partition(|&i| hidden.contains(&ctx.bodies[i].id));
    let mut hits: Vec<usize> = crate::bench::phase("combine_bbox", || {
        let solid_box = kernel::bbox(&solid);
        candidates.into_iter().filter(|&i| overlap(kernel::bbox(ctx.bodies[i].shape()), solid_box)).collect()
    });
    let prism_signed = signed_vol(&solid);
    let prism_vol = prism_signed.abs();

    match op {
        "join" => {
            if hits.is_empty() {
                if let Some(targets) = targets {
                    return Err(Fail::msg(format!(
                        "Join failed: nothing to join to. This feature targets {}, and the new shape does not reach it.",
                        targets.join(", ")
                    )));
                }
                ctx.new_body(solid, name, None);
                return Ok(());
            }
            // A lone hit stays one even when the shape floats beside it, documents were built on that.
            if targets.is_none() && hits.len() > 1 {
                let met: Vec<usize> =
                    hits.iter().copied().filter(|&i| solids_meet(ctx.bodies[i].shape(), &solid)).collect();
                hits = if met.is_empty() { vec![hits[0]] } else { met };
            }
            let hit_signed: Vec<f64> = hits.iter().map(|&i| body_vol(ctx, i)).collect();
            let mut merged = solid.clone();
            let mut measured = None;
            for (step, &i) in hits.iter().enumerate() {
                let known = first_known(step, prism_signed, hit_signed[0]);
                (merged, measured) =
                    kernel::serial_bool_known(&merged, &[ctx.bodies[i].shape()], BoolKind::Fuse, &known)?;
            }
            let mut signed = measured.unwrap_or_else(|| signed_vol(&merged));
            let mut hit_vol: f64 = hit_signed.iter().map(|v| v.abs()).sum();
            let mut prism_vol = prism_vol;
            if !join_fits(signed.abs(), hit_vol, prism_vol) {
                signed = kernel::volume_precise(&merged);
                hit_vol = hits.iter().map(|&i| kernel::volume_precise(ctx.bodies[i].shape()).abs()).sum();
                prism_vol = kernel::volume_precise(&solid).abs();
            }
            let merged_vol = signed.abs();
            let mut merged_signed = Some(signed);
            // A fuse that really merged has more material than the bodies alone and less than bodies plus tool, the overlap
            // counted once. Outside that window the kernel gave up, so both ways get the sliced retry.
            let merged_properly = |s: &Shape| {
                let v = kernel::volume_precise(s).abs();
                hit_vol + noop_eps(prism_vol) < v && v < hit_vol + prism_vol - noop_eps(prism_vol)
            };
            let repair = |ctx: &Ctx| -> Option<Shape> {
                let mut base = ctx.bodies[hits[0]].shape().clone();
                for &i in &hits[1..] {
                    base = kernel::serial_bool(&base, &[ctx.bodies[i].shape()], BoolKind::Fuse).ok()?;
                }
                retried_in_slices(&base, &solid, BoolKind::Fuse, Some(&merged_properly))
                    .ok()
                    .flatten()
                    .map(|(fixed, _)| fixed)
            };
            let adds_a_little = |ctx: &Ctx| {
                let held: Vec<&Shape> = hits.iter().map(|&i| ctx.bodies[i].shape()).collect();
                let outside = kernel::serial_bool(&solid, &held, BoolKind::Cut);
                confirmed_by(merged_vol - hit_vol, outside, prism_vol.min(hit_vol))
            };
            if merged_vol < hit_vol - noop_eps(hit_vol) {
                // Less than was there before. A union cannot remove material, so the fuse came back wrong, usually because
                // the two shapes meet along a surface rather than crossing.
                match repair(ctx) {
                    Some(fixed) => {
                        merged = fixed;
                        merged_signed = None;
                    }
                    None => return Err(Fail::msg(
                        "Join failed: the result came out smaller than the body it started from. That usually means the two shapes touch along a surface instead of overlapping. Move the profile so it reaches a little way into the body.",
                    )),
                }
            } else if merged_vol <= hit_vol + noop_eps(prism_vol) && !adds_a_little(ctx) {
                return Err(Fail::msg(
                    "Join added no material, the profile is already inside the body. Did you mean Cut?",
                ));
            } else if merged_vol >= hit_vol + prism_vol - noop_eps(prism_vol) {
                // The whole tool volume arrived and none merged, two lumps under one name. A tool that truly misses looks the
                // same, so this only offers the repair and keeps the original when the slices agree they do not meet.
                if let Some(fixed) = repair(ctx) {
                    merged = fixed;
                    merged_signed = None;
                }
            }
            let first_name = ctx.bodies[hits[0]].name.clone();
            let first_id = ctx.bodies[hits[0]].id.clone();
            let consumed: HashSet<String> = hits.iter().map(|&i| ctx.bodies[i].id.clone()).collect();
            let sources = ctx.sources_of(&hits);
            ctx.remove_bodies(&consumed);
            let unified = crate::bench::phase("unify_body", || match merged_signed {
                Some(v) => kernel::unify_body_known(&merged, v),
                None => kernel::unify_body(&merged),
            });
            let kept = merged_signed.filter(|_| kernel::is_equal(&unified, &merged));
            let index = ctx.new_body(unified, Some(first_name), Some(&first_id));
            ctx.bodies[index].sources = sources;
            if let Some(v) = kept {
                ctx.note_volume(index, v);
            }
            let joined = ctx.bodies.last().map(|b| b.id.clone()).into_iter().collect();
            ctx.record_tool(feature_id, BoolKind::Fuse, joined, solid);
            Ok(())
        }
        "cut" => {
            let mut results: Vec<(usize, Shape, Option<f64>)> = Vec::new();
            let mut removed = 0.0;
            let mut parted = false;
            let mut sealed = false;
            for &i in &hits {
                let b = &ctx.bodies[i];
                let before_signed = body_vol(ctx, i);
                let before = before_signed.abs();
                let voids_before = kernel::void_count(b.shape());
                let (newshape, after_signed) =
                    kernel::serial_bool_known(b.shape(), &[&solid], BoolKind::Cut, &[before_signed, prism_signed])?;
                let after_signed = after_signed.unwrap_or_else(|| signed_vol(&newshape));
                let after = after_signed.abs();
                if kernel::void_count(&newshape) > voids_before {
                    sealed = true;
                }
                if after < noop_eps(before) {
                    let label = if b.name.is_empty() { "this body" } else { b.name.as_str() };
                    return Err(Fail::msg(format!(
                        "Cut would remove all of {label}. Shorten it, or select a smaller area."
                    )));
                }
                removed += (before - after).max(0.0);
                parted |= kernel::count(&newshape, Kind::Solid) > kernel::count(b.shape(), Kind::Solid);
                results.push((i, newshape, Some(after_signed)));
            }
            let mut prism_vol = prism_vol;
            let mut small = false;
            if !hits.is_empty() && removed < noop_eps(prism_vol) && !parted {
                removed = 0.0;
                prism_vol = kernel::volume_precise(&solid).abs();
                for (i, shape, measured) in &mut results {
                    let body = ctx.bodies[*i].shape();
                    let before = kernel::volume_precise(body).abs();
                    let after = kernel::volume_precise(shape);
                    let gone = (before - after.abs()).max(0.0);
                    removed += gone;
                    *measured = Some(after);
                    small |= gone > 0.0
                        && confirmed_by(
                            gone,
                            kernel::serial_bool(body, &[&solid], BoolKind::Common),
                            before.min(prism_vol),
                        );
                }
            }
            // A cut through a thin wall removes little next to its tool, and
            // still cut the body it parted.
            if hits.is_empty() || (removed < noop_eps(prism_vol) && !parted && !small) {
                // A cut that removed nothing may not have missed: OCCT sometimes hands a long swept tool's argument straight
                // back, and slicing the tool repairs it, so try that before blaming the caller.
                let mut healed = false;
                let mut refused = None;
                let mut doubtful = false;
                for (i, shape, measured) in &mut results {
                    match retried_in_slices(ctx.bodies[*i].shape(), &solid, BoolKind::Cut, None) {
                        Ok(Some((fixed, unsure))) => {
                            *shape = fixed;
                            *measured = None;
                            healed = true;
                            doubtful |= unsure;
                        }
                        Ok(None) => {}
                        Err(e) => refused = Some(e),
                    }
                }
                if !healed {
                    if let Some(e) = refused {
                        return Err(e.into());
                    }
                    // No shown body lost anything, so the hidden ones are asked directly. Two are enough to pick the wording, and
                    // the probes are capped because a missed preview pays for each one.
                    let solid_box = kernel::bbox(&solid);
                    let unseen = skipped
                        .iter()
                        .filter(|&&i| overlap(kernel::bbox(ctx.bodies[i].shape()), solid_box))
                        .take(HIDDEN_PROBES)
                        .filter(|&&i| cut_bites(ctx.bodies[i].shape(), &solid, prism_vol))
                        .take(2)
                        .count();
                    return Err(Fail::msg(cut_missed(extrude, unseen, recorded)));
                }
                if doubtful {
                    ctx.diagnostics.push(json!({
                        "feature_id": feature_id,
                        "kind": "partialCut",
                        "resolved": 0,
                        "confidence": 0.0,
                        "lossy": false,
                        "reason": "This cut may have left part of its tool uncut: no second way of splitting it for the kernel confirmed how much it removed. Check the result, or cut a shorter length at a time.",
                        "code": "partialCut",
                    }));
                }
            }
            let cut_ids = results.iter().map(|(i, _, _)| ctx.bodies[*i].id.clone()).collect();
            for (i, shape, measured) in results {
                ctx.set_shape(i, shape);
                if let Some(v) = measured {
                    ctx.note_volume(i, v);
                }
            }
            ctx.record_tool(feature_id, BoolKind::Cut, cut_ids, solid.clone());
            if sealed {
                let mut entry = json!({
                    "feature_id": feature_id,
                    "kind": "sealedVoid",
                    "resolved": 0,
                    "confidence": 0.0,
                    "lossy": false,
                    "reason": "This cut closed a cavity inside the body instead of opening its surface. Extrude it further, or make it symmetric.",
                    "code": "sealedVoid",
                });
                if let Some(c) = kernel::center_of_mass(&solid) {
                    let r6 = |v: f64| (v * 1e6).round() / 1e6;
                    entry["at"] = json!([r6(c[0]), r6(c[1]), r6(c[2])]);
                }
                ctx.diagnostics.push(entry);
            }
            Ok(())
        }
        "intersect" => {
            if hits.is_empty() {
                return Err(Fail::msg("Intersect left nothing, the profile doesn't overlap any body."));
            }
            let mut results: Vec<(usize, Shape, f64)> = Vec::new();
            for &i in &hits {
                let b = &ctx.bodies[i];
                let before_signed = body_vol(ctx, i);
                let (newshape, after_signed) =
                    kernel::serial_bool_known(b.shape(), &[&solid], BoolKind::Common, &[before_signed, prism_signed])?;
                let after_signed = after_signed.unwrap_or_else(|| signed_vol(&newshape));
                let after = after_signed.abs();
                if after < noop_eps(before_signed.abs().min(prism_vol)) {
                    return Err(Fail::msg("Intersect would leave the body empty, the profile doesn't overlap it."));
                }
                results.push((i, newshape, after_signed));
            }
            for (i, shape, measured) in results {
                ctx.set_shape(i, shape);
                ctx.note_volume(i, measured);
            }
            Ok(())
        }
        other => Err(Fail::msg(format!("unknown extrude operation: {other}"))),
    }
}

/// Fuses `parts` that already lie against the body, which keeps its id. False when they do not touch it.
/// `combine` takes a tool that shares no volume with the body for one the kernel failed to merge, so not that.
pub(super) fn join_flush(ctx: &mut Ctx, feature_id: &str, index: usize, parts: &[Shape]) -> FResult<bool> {
    let [first, rest @ ..] = parts else { return Ok(false) };
    let tool = if rest.is_empty() {
        first.clone()
    } else {
        kernel::serial_bool(first, &rest.iter().collect::<Vec<_>>(), BoolKind::Fuse)?
    };
    let body = ctx.bodies[index].shape().clone();
    let merged = kernel::serial_bool(&body, &[&tool], BoolKind::Fuse)?;
    if kernel::count(&merged, Kind::Solid) > kernel::count(&body, Kind::Solid) {
        return Ok(false);
    }
    let (had, added) = (kernel::volume_precise(&body).abs(), kernel::volume_precise(&tool).abs());
    if (kernel::volume_precise(&merged).abs() - had - added).abs() > noop_eps(had + added) {
        return Err(Fail::msg(
            "Join failed: the kernel could not merge the wall into the body, change its thickness a little",
        ));
    }
    let id = ctx.bodies[index].id.clone();
    ctx.set_shape(index, kernel::unify_body(&merged));
    ctx.record_tool(feature_id, BoolKind::Fuse, vec![id], tool);
    Ok(true)
}

/// `_do_boolean`: the target keeps its id, tools are consumed unless kept.
pub fn do_boolean(ctx: &mut Ctx, f: &BooleanFeature) -> FResult {
    let op = f.operation.as_str();
    let (kind, label) = match op {
        "union" | "join" => (BoolKind::Fuse, "Union"),
        "subtract" | "cut" => (BoolKind::Cut, "Subtract"),
        "intersect" => (BoolKind::Common, "Intersect"),
        _ => return Err(Fail::msg(format!("unknown boolean operation: {op}"))),
    };
    let target = match f.target.as_deref().filter(|t| !t.is_empty()) {
        Some(t) => ctx.find_body(t),
        None => ctx.bodies.iter().position(|b| !b.scan),
    };
    let Some(target) = target else {
        ctx.skip_feature(&f.id, "boolean", "target body already consumed or missing");
        return Ok(());
    };
    if ctx.bodies[target].scan {
        return Err(ctx.scan_refusal(target, "a boolean"));
    }
    let target_id = ctx.bodies[target].id.clone();
    let tool_ids: Vec<String> = match f.tools.as_ref().filter(|t| !t.is_empty()) {
        Some(t) => t.clone(),
        None => ctx.bodies.iter().filter(|b| b.id != target_id && !b.scan).map(|b| b.id.clone()).collect(),
    };
    if tool_ids.iter().all(|id| id == &target_id) {
        return Err(Fail::msg("Boolean: a body cannot be both the target and the tool."));
    }
    let mut missing: Vec<&str> = Vec::new();
    let tools: Vec<usize> = tool_ids
        .iter()
        .filter_map(|id| {
            let found = ctx.find_body(id);
            if found.is_none() {
                missing.push(id);
            }
            found
        })
        .filter(|&i| ctx.bodies[i].id != target_id)
        .collect();
    if let Some(&t) = tools.iter().find(|&&t| ctx.bodies[t].scan) {
        return Err(ctx.scan_refusal(t, "a boolean"));
    }
    if tools.is_empty() {
        ctx.skip_feature(&f.id, "boolean", "tool bodies already consumed or missing");
        return Ok(());
    }
    if !missing.is_empty() {
        ctx.advise(
            &f.id,
            "toolsMissing",
            format!("{} no longer in the model, the other tools were applied", missing.join(", ")),
        );
    }
    let before_signed = body_vol(ctx, target);
    let before = before_signed.abs();
    let tool_signed: Vec<f64> = tools.iter().map(|&t| body_vol(ctx, t)).collect();
    let mut shape = ctx.bodies[target].shape().clone();
    let mut measured = None;
    for (step, &t) in tools.iter().enumerate() {
        let known = first_known(step, before_signed, tool_signed[0]);
        (shape, measured) = kernel::serial_bool_known(&shape, &[ctx.bodies[t].shape()], kind, &known)?;
    }
    let mut shape_signed = measured.unwrap_or_else(|| signed_vol(&shape));
    let mut before = before;
    let mut tool_vol: f64 = tool_signed.iter().map(|v| v.abs()).sum();
    if kind == BoolKind::Cut && shape_signed.abs() >= before - noop_eps(tool_vol.min(before)) {
        shape_signed = kernel::volume_precise(&shape);
        before = kernel::volume_precise(ctx.bodies[target].shape()).abs();
        tool_vol = tools.iter().map(|&t| kernel::volume_precise(ctx.bodies[t].shape()).abs()).sum();
    }
    let after = shape_signed.abs();
    let small = || {
        let body = ctx.bodies[target].shape();
        let pieces = tools
            .iter()
            .map(|&t| kernel::serial_bool(body, &[ctx.bodies[t].shape()], BoolKind::Common))
            .filter(|p| p.as_ref().is_ok_and(|p| kernel::count(p, Kind::Solid) > 0));
        let taken = pieces.reduce(|all, p| kernel::serial_bool(&all?, &[&p?], BoolKind::Fuse));
        taken.is_some_and(|p| confirmed_by(before - after, p, tool_vol.min(before)))
    };
    if kind == BoolKind::Cut && after >= before - noop_eps(tool_vol.min(before)) && !small() {
        return Err(Fail::msg(format!("{label} removed nothing, no tool body overlaps the one being kept.")));
    }
    if kind == BoolKind::Cut && after < noop_eps(before) {
        return Err(Fail::msg(format!("{label} would remove the whole body, the tools cover all of it.")));
    }
    let smallest = tool_signed.iter().map(|v| v.abs()).fold(before, f64::min);
    if kind == BoolKind::Common && after < noop_eps(smallest) {
        return Err(Fail::msg(format!("{label} would leave nothing, the tools don't overlap the body.")));
    }
    let result = if kind == BoolKind::Fuse { kernel::unify_body_known(&shape, shape_signed) } else { shape.clone() };
    let kept = kernel::is_equal(&result, &shape);
    ctx.set_shape(target, result);
    if kept {
        ctx.note_volume(target, shape_signed);
    }
    let keep_tools = f.extra.get("keepTools").is_some_and(truthy);
    if !(f.keep_originals.unwrap_or(false) || keep_tools) {
        if kind == BoolKind::Fuse {
            let sources = ctx.sources_of(&tools);
            ctx.bodies[target].sources.extend(sources);
        }
        let consumed: HashSet<String> = tools.iter().map(|&i| ctx.bodies[i].id.clone()).collect();
        ctx.remove_bodies(&consumed);
    }
    Ok(())
}

fn truthy(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Null => false,
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        serde_json::Value::String(s) => !s.is_empty(),
        serde_json::Value::Array(a) => !a.is_empty(),
        serde_json::Value::Object(o) => !o.is_empty(),
    }
}

#[cfg(test)]
#[path = "boolean_tests.rs"]
mod tests;
