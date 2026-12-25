//! The `beltPulley` feature: the toothed part, its flanges and its hub as one solid.

use crate::fields::Fields;
use crate::fundacad::plugin::types::{BooleanOp, Vec3};
use crate::gear::section;
use crate::maths::P2;
use crate::pulley_maths::{Pulley, FLANGE};
use crate::stand::{one_solid, Shaft, Stand};
use crate::{feature, kernel, Shape};

const Z: Vec3 = (0.0, 0.0, 1.0);

pub fn build(f: &Fields) -> Result<(), String> {
    let p = Pulley::read(f)?;
    let shaft = Shaft::read(f)?;
    shaft.fits(p.root, "the pulley")?;
    shaft.fits_in(|b| p.hub_fits(b))?;
    let stand = Stand::read(f, "Pulley")?;
    let part = stand.put(shaft.cut(solid(&p)?, p.height())?)?;
    feature::add_body(&part, Some("Pulley"));
    Ok(())
}

fn solid(p: &Pulley) -> Result<Shape, String> {
    let from = p.teeth_from();
    let teeth = kernel::prism(&kernel::face_from_wire(&section(p.outline(), from)?)?, (0.0, 0.0, p.length))?;
    let mut round = Vec::new();
    let wide = p.outer + p.flange;
    if p.bottom {
        round.push(turned(&[(0.0, 0.0), (wide, 0.0), (wide, FLANGE), (0.0, FLANGE)])?);
    }
    let top = from + p.length;
    if p.top {
        let rim = top + p.flange;
        round.push(turned(&[(0.0, top), (p.outer, top), (wide, rim), (wide, rim + FLANGE), (0.0, rim + FLANGE)])?);
    }
    if let Some(h) = &p.hub {
        round.push(kernel::make_cylinder((0.0, 0.0, p.hub_from()), Z, h.radius, h.height)?);
    }
    if round.is_empty() {
        return Ok(teeth);
    }
    one_solid(kernel::boolean(BooleanOp::Fuse, &teeth, &round.iter().collect::<Vec<_>>())?)
}

/// A profile of radius and height, all the way round.
pub fn turned(profile: &[P2]) -> Result<Shape, String> {
    let points: Vec<Vec3> = profile.iter().map(|p| (p.0, 0.0, p.1)).collect();
    kernel::revolve(&kernel::polygon_face(&points)?, (0.0, 0.0, 0.0), Z, 360.0)
}
