//! What still moves in a sketch, from the solver's freedom probes, for the palette, the status line and the colors.

use std::collections::HashSet;

use fundacad_sketch::{Entity, Freedom};
use serde_json::Value;

use super::{Editor, Solved};
use crate::i18n::{t, tr};

#[derive(Clone, Debug, PartialEq)]
pub enum Hold {
    Conflict,
    Held,
    /// The shapes that can still move.
    Loose(Vec<String>),
    /// The solver counted without telling which shapes, as in a very large sketch.
    Dof(i32),
}

impl Hold {
    pub fn words(&self) -> String {
        match self {
            Hold::Conflict => t("sketch.relations.conflicting"),
            Hold::Held => t("sketch.relations.fullyDefined"),
            Hold::Loose(ids) => tr!("sketchPalette.status.loose", n = ids.len()),
            Hold::Dof(n) => tr!("sketch.status.dofLeft", n = *n),
        }
    }

    /// Whether the summary of the constraints adds to this. They can be complete while a polygon still moves, and
    /// "Fully defined" under a shape that can still move would deny it.
    pub fn leaves_unsaid(&self, summary: &str) -> bool {
        *self != Hold::Held && summary != self.words() && summary != Hold::Held.words()
    }
}

fn moves(f: &Freedom) -> bool {
    f.x || f.y || f.size
}

impl Solved {
    /// Whether constraints hold the shape. False while that is not known, and for shapes the solver never sees.
    pub fn is_held(&self, id: &str) -> bool {
        self.freedom.as_ref().and_then(|f| f.get(id)).is_some_and(|f| !moves(f))
    }
}

impl Editor {
    /// None while nothing is drawn. Polygons, slots and text always move, no constraint reaches them.
    pub fn hold(&self) -> Option<Hold> {
        if !self.solved.conflicts.is_empty() {
            return Some(Hold::Conflict);
        }
        let mut drawn = (self.entities.iter())
            .filter(|e| !e["type"].as_str().unwrap_or_default().starts_with("pattern"))
            .filter_map(|e| e.get("id").and_then(Value::as_str))
            .peekable();
        drawn.peek()?;
        let Some(freedom) = &self.solved.freedom else {
            return Some(match (self.solved.dof, self.solved.ok) {
                (0, true) => Hold::Held,
                (0, false) => Hold::Conflict,
                (n, _) => Hold::Dof(n),
            });
        };
        let seen: HashSet<&str> =
            (self.solved.entities.iter()).filter(|e| !matches!(e, Entity::Other { .. })).map(Entity::id).collect();
        let mut loose = Vec::new();
        for id in drawn {
            match freedom.get(id) {
                Some(f) if moves(f) => loose.push(id.to_string()),
                Some(_) => {}
                None if seen.contains(id) => return Some(Hold::Dof(self.solved.dof)),
                None => loose.push(id.to_string()),
            }
        }
        Some(match (loose.is_empty(), self.solved.dof) {
            (false, _) => Hold::Loose(loose),
            (true, 0) => Hold::Held,
            (true, n) => Hold::Dof(n),
        })
    }
}

#[cfg(test)]
#[path = "hold_tests.rs"]
mod tests;
