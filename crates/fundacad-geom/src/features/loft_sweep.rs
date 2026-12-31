//! Loft and sweep, the Python engine's `builder.py` `_handle_loft` and `_handle_sweep`.

use fundacad_core::schema::{Loft, LoftEnd, Sweep};
use glam::DVec3;
use opencascade::primitives::Shape;

use super::{combine, sketch, sweep_turn};
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, Kind, LoftHold};

pub fn loft(ctx: &mut Ctx, f: &Loft) -> FResult {
    let mut sections = Vec::new();
    match f.profiles.as_ref().filter(|p| !p.is_empty()) {
        Some(profiles) => {
            for pr in profiles {
                let entry = ctx
                    .sketches
                    .get(&pr.sketch)
                    .filter(|e| !e.faces.is_empty())
                    .ok_or_else(|| Fail::msg("a loft profile's sketch has no closed area"))?;
                let p = [pr.region[0].get(), pr.region[1].get(), pr.region[2].get()];
                let face = sketch::region_face(ctx, entry, p)
                    .ok_or_else(|| Fail::msg("no profile found under a selected loft area"))?;
                sections.push(face);
            }
        }
        None => {
            for sid in f.sketches.iter().flatten() {
                if let Some(s) = &sketch::require(ctx, sid, "loft")?.sketch {
                    sections.push(s.clone());
                }
            }
        }
    }
    if sections.len() < 2 {
        return Err(Fail::msg("loft needs at least two profiles"));
    }
    if let Some(ends) = held_ends(ctx, f, &sections)? {
        let solid = kernel::loft_held(&sections, ends)
            .map_err(|_| {
                Fail::msg(
                    "Loft: the kernel cannot hold the ends of these profiles. Set both ends to free, or use profiles with flat areas and as many holes each.",
                )
            })?
            .ok_or_else(|| Fail::msg("Loft: the skin folds over itself with this strength, make it smaller."))?;
        return combine(ctx, &f.id, solid, f.operation.as_ref(), f.targets.as_deref(), None, None);
    }
    let solid = kernel::loft(&sections).map_err(|e| {
        Fail::msg(format!(
            "Loft failed to blend these profiles, they may be coincident, identical, or too dissimilar to connect. [{}]",
            e.0
        ))
    })?;
    combine(ctx, &f.id, solid, f.operation.as_ref(), f.targets.as_deref(), None, None)
}

const STRONGEST: f64 = 10.0;

/// What the loft does at its two ends, `None` with both free.
fn held_ends(ctx: &Ctx, f: &Loft, sections: &[Shape]) -> FResult<Option<[LoftHold; 2]>> {
    let mut out = [LoftHold::Free; 2];
    for (i, (end, strength, word)) in
        [(&f.start, &f.start_strength, "start"), (&f.end, &f.end_strength, "end")].into_iter().enumerate()
    {
        let mode = match end {
            None | Some(LoftEnd::Free) => continue,
            Some(LoftEnd::Other(m)) => {
                return Err(Fail::msg(format!("Loft: {word} must be free, straight or tangent (got {m})")))
            }
            Some(mode) => mode,
        };
        let strength = ctx.val_or(strength.as_ref(), 1.0)?;
        if !(strength > 0.0 && strength <= STRONGEST) {
            return Err(Fail::msg(format!(
                "Loft: {word}Strength must be greater than 0 and at most {STRONGEST} (got {strength})"
            )));
        }
        out[i] = if *mode == LoftEnd::Straight {
            LoftHold::Straight(strength)
        } else {
            let profile = if i == 0 { sections.first() } else { sections.last() };
            if !profile.is_some_and(|p| lies_on_a_face(ctx, p)) {
                return Err(Fail::msg(format!(
                    "Loft: the {word} profile does not lie on a flat face of a body, so it has nothing to be tangent to. Set the {word} to free or straight."
                )));
            }
            LoftHold::Tangent(strength)
        };
    }
    Ok((out != [LoftHold::Free; 2]).then_some(out))
}

/// Whether the whole outline of `profile` is on flat faces of one body, in their plane.
fn lies_on_a_face(ctx: &Ctx, profile: &Shape) -> bool {
    const ON_IT: f64 = 1e-4;
    let Some(normal) = kernel::subshapes(profile, Kind::Face).first().and_then(kernel::face_plane_normal) else {
        return false;
    };
    let (normal, points) = (DVec3::from(normal), sweep_turn::outline(profile));
    let on = |face: &Shape, p: &DVec3| kernel::distance_to_point(face, p.to_array()).is_some_and(|d| d < ON_IT);
    ctx.bodies.iter().any(|b| {
        let flat: Vec<Shape> = kernel::subshapes(b.shape(), Kind::Face)
            .into_iter()
            .filter(|f| {
                kernel::face_plane_normal(f).is_some_and(|n| DVec3::from(n).cross(normal).length() < 1e-6)
                    && points.iter().any(|p| on(f, p))
            })
            .collect();
        !points.is_empty() && points.iter().all(|p| flat.iter().any(|f| on(f, p)))
    })
}

pub fn sweep(ctx: &mut Ctx, f: &Sweep) -> FResult {
    let entry = sketch::require(ctx, &f.profile, "sweep")?;
    let profile = match &f.region {
        Some(p) => sketch::sweep_region(ctx, entry, [p[0].get(), p[1].get(), p[2].get()])
            .ok_or_else(|| Fail::msg("no profile found under the selected sweep area"))?,
        None => entry.sketch.clone().ok_or_else(|| Fail::msg("sweep profile has no closed section"))?,
    };
    let Some(path) = sketch::require(ctx, &f.path, "sweep")?.wire.clone() else {
        return Err(Fail::msg("sweep path sketch has no curve to follow"));
    };
    let solid = match sweep_turn::turn_of(ctx, f)? {
        Some(turn) => sweep_turn::sweep(&profile, &entry.plane, &path, turn)?,
        None => kernel::sweep(&profile, &path)?,
    };
    combine(ctx, &f.id, solid, Some(&f.operation), f.targets.as_deref(), None, None)
}
