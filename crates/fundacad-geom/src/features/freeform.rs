//! The smooth surface of a cage, as spline faces sewn into a solid or left as a skin.

use fundacad_core::freeform::{within_limit, MAX_FACES, TOLERANCE};
use fundacad_core::schema::Freeform;
use fundacad_freeform::{patches, Cage};
use opencascade::primitives::{Shape, ShapeType};
use opencascade::sewing::{Sewing, SewingOptions};

use super::boolean::combine;
use super::press_pull::solid_from_shell;
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, BoolKind, Kind};

pub fn handle(ctx: &mut Ctx, f: &Freeform) -> FResult {
    if !within_limit(&f.faces) {
        return Err(Fail::msg(format!(
            "Freeform: {} faces with {} sides are too many, {MAX_FACES} four sided ones are the most one body can have.",
            f.faces.len(),
            f.faces.iter().map(Vec::len).sum::<usize>()
        )));
    }
    let center = f.center();
    if !center.iter().all(|v| v.is_finite()) {
        return Err(Fail::msg("Freeform: its origin is not a place."));
    }
    let mut cage = f.cage();
    cage.check().map_err(|e| Fail::msg(format!("Freeform: {e}")))?;
    cage.map_points(|p| std::array::from_fn(|i| p[i] + center[i]));
    let mut off = 0.0;
    if f.keeps_open() || !cage.is_closed() {
        if f.operation.as_ref().is_some_and(|op| op.as_str() != "new") {
            return Err(Fail::msg(
                "Freeform: an open surface cannot join, cut or intersect. Close its open edges, or make it a new body.",
            ));
        }
        let skin = sewn(&cage, &mut off)?;
        let merged = merged(&skin);
        let kept = merged.is_valid().unwrap_or(false) && close(merged.surface_area(), skin.surface_area());
        let skin = if kept { merged } else { skin };
        note(ctx, &f.id, off);
        ctx.new_body(skin, Some("Freeform".into()), None);
        return Ok(());
    }
    let solid = solid(&cage, &mut off)?;
    note(ctx, &f.id, off);
    combine(ctx, &f.id, solid, f.operation.as_ref(), f.targets.as_deref(), None, Some("Freeform"))
}

/// How far its faces may lie off the smooth surface, more on a body so large that nobody could tell.
fn tolerance(cage: &Cage) -> f64 {
    let ends = |i: usize| {
        let along = cage.points.iter().map(|p| p[i]);
        along.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
    };
    let size = (0..3).map(ends).map(|(lo, hi)| hi - lo).fold(0.0, f64::max);
    TOLERANCE.max(size * 1e-5)
}

fn note(ctx: &mut Ctx, id: &str, off: f64) {
    if off > 0.0 {
        ctx.advise(id, "freeformCoarse", format!("its faces lie up to {off:.3} mm off the smooth surface"));
    }
}

/// Pieces that do not touch become one body. One turned against the largest is a hollow in it.
fn solid(cage: &Cage, off: &mut f64) -> FResult<Shape> {
    let mut pieces = cage.pieces();
    pieces.sort_by(|a, b| b.volume().abs().total_cmp(&a.volume().abs()));
    let outward = pieces[0].volume() >= 0.0;
    let (solids, hollows): (Vec<&Cage>, Vec<&Cage>) = pieces.iter().partition(|p| (p.volume() >= 0.0) == outward);
    let mut made = |of: &[&Cage]| of.iter().map(|p| closed(p, off)).collect::<FResult<Vec<Shape>>>();
    let (solids, hollows) = (made(&solids)?, made(&hollows)?);
    let mut out = solids[0].clone();
    for (others, kind) in [(&solids[1..], BoolKind::Fuse), (&hollows[..], BoolKind::Cut)] {
        if !others.is_empty() {
            out = kernel::serial_bool(&out, &others.iter().collect::<Vec<_>>(), kind)?;
        }
    }
    Ok(out)
}

fn closed(cage: &Cage, off: &mut f64) -> FResult<Shape> {
    const OPEN: &str = "Freeform: its faces do not close into a solid. Move apart the points that fold it over.";
    let skin = sewn(cage, off)?;
    let shells = kernel::subshapes(&skin, Kind::Shell);
    let [shell] = shells.as_slice() else {
        return Err(Fail::msg(OPEN));
    };
    let sound = |shell: &Shape| {
        let mut solid = solid_from_shell(shell)?;
        if kernel::inward_solids(&solid) > 0 {
            solid = kernel::turned_outward(&solid).ok()?;
        }
        (kernel::open_edge_count(&solid) == 0 && solid.is_valid().unwrap_or(false)).then_some(solid)
    };
    let plain = sound(shell).ok_or_else(|| Fail::msg(OPEN))?;
    let volume = kernel::volume(&plain);
    Ok(sound(&merged(shell)).filter(|s| close(kernel::volume(s), volume)).unwrap_or(plain))
}

/// Flat pieces side by side as one face. Their points are stored to a millionth of a millimeter, so on a slope they
/// are that far off one plane.
fn merged(skin: &Shape) -> Shape {
    kernel::merge_faces(skin, 5e-6, 1e-5)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= b.abs() * 1e-4
}

/// `off` keeps the furthest a face lies off the smooth surface, where that is more than it should.
fn sewn(cage: &Cage, off: &mut f64) -> FResult<Shape> {
    let stop = || if crate::cancel::requested() { Err(Fail::msg("cancelled")) } else { Ok(()) };
    let tolerance = tolerance(cage);
    let patches = patches(cage, tolerance, &crate::cancel::requested)
        .map_err(|e| Fail::msg(format!("Freeform: {e}")))?
        .ok_or_else(|| Fail::msg("cancelled"))?;
    if patches.deviation > tolerance {
        *off = off.max(patches.deviation);
    }
    let mut faces = Vec::with_capacity(patches.faces.len());
    for p in &patches.faces {
        faces.push(kernel::face_bicubic(&p.poles, p.spans)?);
    }
    stop()?;
    if let [one] = faces.as_slice() {
        return Ok(one.clone());
    }
    let progress = crate::cancel::progress();
    let options = SewingOptions { tolerance: 1e-5, ..SewingOptions::default() };
    let out = Sewing::run(faces.iter(), options, &progress.start())
        .map_err(|e| Fail::msg(format!("Freeform: its faces could not be sewn ({e})")))?
        .shape();
    stop()?;
    match kernel::children(&out).as_slice() {
        [one] if out.shape_type() == ShapeType::Compound => Ok(one.clone()),
        _ => Ok(out),
    }
}
