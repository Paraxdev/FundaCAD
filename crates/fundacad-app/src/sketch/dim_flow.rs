//! What a click of the Dimension tool does: one shape is dimensioned at once and its field opens, a second shape while
//! that field is untouched turns the dimension into one between both.

use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::{dim_seed::same_target, Editor};
use crate::i18n::t;

/// How the document takes up a dimension the tool just made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DimStep {
    New,
    /// The step before made the single dimension this one replaces.
    Swap,
    /// The step before is not wanted, the pair had its dimension already.
    Back,
    /// It was there before.
    Same,
}

/// A dimension whose field should open, by its `Dim::key`.
#[derive(Clone, Debug, PartialEq)]
pub struct DimAsk {
    pub key: String,
    pub step: DimStep,
}

/// The dimension the tool made last, until its value is set or it is left.
#[derive(Clone, Debug)]
pub struct DimFresh {
    pub key: String,
    /// The entities and constraints without it, None for a dimension a second pick does not replace.
    before: Option<(Vec<Value>, Vec<Value>)>,
}

fn key_of(c: &Value) -> String {
    format!("constraints.{}.value", c["id"].as_str().unwrap_or_default())
}

impl Editor {
    pub(super) fn dim_click(&mut self, p: DVec2, tol: f64) -> Option<String> {
        let (fresh, first) = (self.dim_fresh.take(), self.first.take());
        let id = self.dim_hit(p, tol)?;
        // A radius or diameter asked for in the menu is for this shape alone.
        if let Some(first) = first.filter(|f| *f != id && self.dim_round.is_none()) {
            if let Some(label) = self.dim_pair(&first, &id, fresh) {
                return label;
            }
        }
        self.dim_one(&id)
    }

    fn dim_hit(&self, p: DVec2, tol: f64) -> Option<String> {
        let point = self.solved.entities.iter().filter_map(|e| match e {
            Entity::Point { id, x, y } => Some((id, DVec2::new(*x, *y).distance(p))),
            _ => None,
        });
        let point = point.filter(|(_, d)| *d <= tol).min_by(|a, b| a.1.total_cmp(&b.1));
        point.map(|(id, _)| id.clone()).or_else(|| self.nearest(p, tol))
    }

    /// Dimensions one shape and keeps it as the first of a pair.
    pub(super) fn dim_one(&mut self, id: &str) -> Option<String> {
        let before = (self.entities.clone(), self.constraints.clone());
        self.dim_ask = None;
        let label = self.dimension(id);
        self.first = self.dim_op(id).map(|_| id.to_string());
        match &self.dim_ask {
            Some(ask) if label.is_some() => {
                self.dim_fresh = Some(DimFresh { key: ask.key.clone(), before: Some(before) });
            }
            None if self.first.is_some() => self.notice = Some(t("sketch.dim.pickSecond")),
            _ => {}
        }
        label
    }

    /// The dimension between two shapes, None when they have none and the second is to be dimensioned alone.
    fn dim_pair(&mut self, first: &str, id: &str, fresh: Option<DimFresh>) -> Option<Option<String>> {
        let now = (self.entities.clone(), self.constraints.clone());
        let before = fresh.and_then(|f| f.before);
        let swaps = before.is_some();
        if let Some(before) = before {
            (self.entities, self.constraints) = before;
            self.resolve(false);
        }
        let pair = self.dim_op(first).zip(self.dim_op(id)).and_then(|(a, b)| self.pair_dimension(a, b));
        let Some(pair) = pair else {
            if swaps {
                (self.entities, self.constraints) = now;
                self.resolve(false);
            }
            return None;
        };
        if let Some(key) = self.constraints.iter().find(|k| same_target(&pair.0, k)).map(key_of) {
            self.dim_ask = Some(DimAsk { key, step: if swaps { DimStep::Back } else { DimStep::Same } });
            return Some(None);
        }
        let label = self.push_dimension(pair, &[first, id]);
        self.ask_new();
        if let (Some(ask), true) = (&mut self.dim_ask, swaps) {
            ask.step = DimStep::Swap;
        }
        Some(label)
    }

    /// Asks for the field of the dimension that was just added.
    pub(super) fn ask_new(&mut self) {
        let Some(key) = self.constraints.last().map(key_of) else { return };
        self.dim_fresh = Some(DimFresh { key: key.clone(), before: None });
        self.dim_ask = Some(DimAsk { key, step: DimStep::New });
    }

    pub(super) fn ask_same(&mut self, i: usize) {
        self.dim_ask = Some(DimAsk { key: key_of(&self.constraints[i]), step: DimStep::Same });
    }

    /// The last dimension is settled, the next click starts another.
    pub fn end_dim(&mut self) {
        self.dim_fresh = None;
        if self.tool == super::Tool::Dimension {
            self.first = None;
        }
    }
}

/// The corner a rectangle side starts at, or a shape's first point, as a point a distance names.
pub(super) fn start_of(line: &str) -> (&str, Value) {
    match super::dims::edge(line) {
        Some((r, k)) => (r, json!(k)),
        None => (line, json!(0)),
    }
}

#[cfg(test)]
#[path = "dim_flow_tests.rs"]
mod tests;
