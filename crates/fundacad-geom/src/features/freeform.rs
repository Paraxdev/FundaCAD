//! The smooth surface of a cage, as spline faces sewn into a solid or left as a skin.

use fundacad_core::freeform::{MAX_FACES, TOLERANCE};
use fundacad_core::schema::Freeform;
use fundacad_freeform::{patches, Cage};
use opencascade::primitives::{Shape, ShapeType};
use opencascade::sewing::{Sewing, SewingOptions};

use super::boolean::combine;
use super::press_pull::solid_from_shell;
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, BoolKind, Kind};

pub fn handle(ctx: &mut Ctx, f: &Freeform) -> FResult {
    if f.faces.len() > MAX_FACES {
        return Err(Fail::msg(format!(
            "Freeform: {} faces are too many, {MAX_FACES} is the most one body can have.",
            f.faces.len()
        )));
    }
    let center = f.center();
    if !center.iter().all(|v| v.is_finite()) {
        return Err(Fail::msg("Freeform: its origin is not a place."));
    }
    let mut cage = f.cage();
    cage.check().map_err(|e| Fail::msg(format!("Freeform: {e}")))?;
    cage.map_points(|p| std::array::from_fn(|i| p[i] + center[i]));
    if f.keeps_open() || !cage.is_closed() {
        if f.operation.as_ref().is_some_and(|op| op.as_str() != "new") {
            return Err(Fail::msg(
                "Freeform: an open surface cannot join, cut or intersect. Close its open edges, or make it a new body.",
            ));
        }
        let skin = sewn(&cage)?;
        ctx.new_body(skin, Some("Freeform".into()), None);
        return Ok(());
    }
    combine(ctx, &f.id, solid(&cage)?, f.operation.as_ref(), f.targets.as_deref(), None, Some("Freeform"))
}

/// Pieces that do not touch become one body. One turned against the largest is a hollow in it.
fn solid(cage: &Cage) -> FResult<Shape> {
    let mut pieces = cage.pieces();
    pieces.sort_by(|a, b| b.volume().abs().total_cmp(&a.volume().abs()));
    let outward = pieces[0].volume() >= 0.0;
    let (solids, hollows): (Vec<&Cage>, Vec<&Cage>) = pieces.iter().partition(|p| (p.volume() >= 0.0) == outward);
    let made = |of: &[&Cage]| of.iter().map(|p| closed(p)).collect::<FResult<Vec<Shape>>>();
    let (solids, hollows) = (made(&solids)?, made(&hollows)?);
    let mut out = solids[0].clone();
    for (others, kind) in [(&solids[1..], BoolKind::Fuse), (&hollows[..], BoolKind::Cut)] {
        if !others.is_empty() {
            out = kernel::serial_bool(&out, &others.iter().collect::<Vec<_>>(), kind)?;
        }
    }
    Ok(out)
}

fn closed(cage: &Cage) -> FResult<Shape> {
    const OPEN: &str = "Freeform: its faces do not close into a solid. Move apart the points that fold it over.";
    let skin = sewn(cage)?;
    let shells = kernel::subshapes(&skin, Kind::Shell);
    let [shell] = shells.as_slice() else {
        return Err(Fail::msg(OPEN));
    };
    let mut solid = solid_from_shell(shell).ok_or_else(|| Fail::msg(OPEN))?;
    if kernel::inward_solids(&solid) > 0 {
        solid = kernel::turned_outward(&solid)?;
    }
    if kernel::open_edge_count(&solid) > 0 || !solid.is_valid().unwrap_or(false) {
        return Err(Fail::msg(OPEN));
    }
    Ok(solid)
}

fn sewn(cage: &Cage) -> FResult<Shape> {
    let stop = || if crate::cancel::requested() { Err(Fail::msg("cancelled")) } else { Ok(()) };
    let patches = patches(cage, TOLERANCE).map_err(|e| Fail::msg(format!("Freeform: {e}")))?;
    stop()?;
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
