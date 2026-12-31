//! Which ways each sketch shape can still move, read off the solver's own count of what the constraints leave free.

use std::collections::HashMap;

use crate::compile::solve_with_freedom;
use crate::model::{Constraint, Entity};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Freedom {
    pub x: bool,
    pub y: bool,
    pub size: bool,
}

/// None while constraints conflict or the solver fails. Shapes the solver never sees (polygons, slots, text) get no
/// entry.
pub fn shape_freedom(entities: &[Entity], constraints: &[Constraint]) -> Option<HashMap<String, Freedom>> {
    let (pass, freedom) = solve_with_freedom(entities, constraints).ok()?;
    (pass.ok && pass.conflicts.is_empty()).then_some(freedom)
}
