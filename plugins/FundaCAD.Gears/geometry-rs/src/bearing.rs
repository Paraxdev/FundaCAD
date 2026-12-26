//! The `printedBearing` feature: two rings and the rollers they hold.

use crate::bearing_maths::Bearing;
use crate::fields::Fields;
use crate::pulley::turned;
use crate::stand::Stand;
use crate::{feature, kernel, Shape};

pub fn build(f: &Fields) -> Result<(), String> {
    let b = Bearing::read(f)?;
    let stand = Stand::read(f, "Printed bearing")?;
    let roller = turned(&b.roller_profile())?;
    let rollers =
        b.places().map(|(x, y)| kernel::translate(&roller, (x, y, 0.0))).collect::<Result<Vec<Shape>, _>>()?;
    let rollers = kernel::compound(&rollers.iter().collect::<Vec<_>>());
    let parts = [
        (turned(&b.outer_ring())?, f.body("outerRing", "Outer ring")),
        (turned(&b.inner_ring())?, f.body("innerRing", "Inner ring")),
        (rollers, f.body("rollers", "Rollers")),
    ];
    for (part, name) in parts {
        feature::add_body(&stand.put(part)?, Some(&name));
    }
    Ok(())
}
