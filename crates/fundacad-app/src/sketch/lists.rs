//! The rows of the palette's Shapes and Dimensions lists.

use std::collections::{HashMap, HashSet};

use fundacad_sketch::Freedom;
use serde_json::{json, Value};

use super::dims::{self, Dim, Look};
use super::place::PlaceAt;
use super::relations::{self, State};
use super::Editor;
use crate::i18n::{t, tr};

#[derive(Clone, Debug, PartialEq)]
pub struct ShapeRow {
    pub id: String,
    pub kind: String,
    /// Its place among the shapes of its kind.
    pub n: usize,
    pub construction: bool,
    /// None while that is not known.
    pub free: Option<Freedom>,
    pub selected: bool,
}

impl ShapeRow {
    pub fn name(&self) -> String {
        dims::nth_name(&self.kind, self.n)
    }

    /// "construction, free in X and size".
    pub fn hint(&self) -> String {
        let construction = self.construction.then(|| t("sketch.name.construction"));
        construction.into_iter().chain(self.free.as_ref().map(free_words)).collect::<Vec<_>>().join(", ")
    }

    pub fn icon(&self) -> &'static str {
        match self.kind.as_str() {
            "line" => "line",
            "rectangle" => "rectangle",
            "circle" => "circle",
            "ellipse" => "ellipse",
            "arc" => "arc",
            "spline" => "spline",
            "bspline" => "bspline",
            "point" => "point",
            "polygon" => "polygon",
            "slot" => "slot",
            "text" => "text",
            _ => "project",
        }
    }
}

fn free_words(f: &Freedom) -> String {
    let size = t("sketchPalette.shape.size");
    let ways: Vec<&str> =
        [(f.x, "X"), (f.y, "Y"), (f.size, size.as_str())].iter().filter(|w| w.0).map(|w| w.1).collect();
    match ways.split_last() {
        None => t("sketchPalette.shape.fixed"),
        Some((last, [])) => tr!("sketchPalette.shape.free", ways = *last),
        Some((last, rest)) => {
            let ways = format!("{} {} {last}", rest.join(", "), t("sketch.relations.and"));
            tr!("sketchPalette.shape.free", ways = ways)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DimRow {
    pub dim: Dim,
    /// Stays the same when a rectangle's side goes over to a constraint, which gives `Dim::key` another path.
    pub slot: String,
    pub state: Option<State>,
    /// The shapes it measures.
    pub shapes: Vec<String>,
}

impl Editor {
    pub fn shape_rows(&self) -> Vec<ShapeRow> {
        let selected: HashSet<String> = self.selected_bases().into_iter().collect();
        let known = self.solved.freedom.as_ref().filter(|_| self.solved.conflicts.is_empty());
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut out = Vec::with_capacity(self.entities.len());
        for e in &self.entities {
            let kind = e["type"].as_str().unwrap_or_default();
            let n = counts.entry(kind).or_default();
            *n += 1;
            let Some(id) = e["id"].as_str().filter(|_| !kind.starts_with("pattern")) else { continue };
            out.push(ShapeRow {
                id: id.to_string(),
                kind: kind.to_string(),
                n: *n,
                construction: kind != "projected" && e["construction"] == true,
                free: known.and_then(|f| f.get(id)).cloned(),
                selected: selected.contains(id),
            });
        }
        out
    }

    /// Every dimension in the drawing order of the shapes, then the ones between shapes.
    pub fn dim_rows(&self) -> Vec<DimRow> {
        let order: HashMap<&str, usize> =
            self.entities.iter().enumerate().filter_map(|(i, e)| Some((e["id"].as_str()?, i))).collect();
        let mut rows: Vec<((usize, usize), DimRow)> = self
            .dims(0.)
            .into_iter()
            .map(|dim| {
                let (at, slot) = match &dim.place_at {
                    Some(PlaceAt::Entity { id, field }) => {
                        let field_at = ["width", "height", "rx", "ry"].iter().position(|f| f == field);
                        let at = (order.get(id.as_str()).copied().unwrap_or(usize::MAX - 1), field_at.unwrap_or(9));
                        (at, format!("{id}.{field}"))
                    }
                    _ => ((usize::MAX, dim.constraint.unwrap_or_default()), dim.key.clone()),
                };
                let state =
                    dim.constraint.and_then(|i| relations::state_of(i, &self.solved.conflicts, &self.solved.over));
                (at, DimRow { shapes: self.measured_by(&dim), slot, state, dim })
            })
            .collect();
        rows.sort_by_key(|(at, _)| *at);
        rows.into_iter().map(|(_, r)| r).collect()
    }

    fn measured_by(&self, dim: &Dim) -> Vec<String> {
        let Some(c) = dim.constraint.and_then(|i| self.constraints.get(i)) else {
            let id = dim.key.strip_prefix("entities.").and_then(|k| k.rsplit_once('.'));
            return id.map(|(id, _)| id.to_string()).into_iter().collect();
        };
        relations::operands(c)
    }

    pub fn delete_shape(&mut self, id: &str) -> Option<String> {
        let mut rest = std::mem::replace(&mut self.selected, vec![id.to_string()]);
        rest.retain(|s| s.split('~').next() != Some(id));
        let said = self.delete_shapes();
        self.selected = rest;
        said
    }

    /// Adds the shape to the selection, or takes it out.
    pub fn toggle_shape(&mut self, id: &str) {
        let was = self.selected.len();
        self.selected.retain(|s| s.split('~').next() != Some(id));
        if self.selected.len() == was {
            self.selected.push(id.to_string());
        }
    }

    /// Lets a dimension measure only, or drive with what it measures now.
    pub fn toggle_driven(&mut self, i: usize) -> Option<String> {
        let dim = self.dims(0.).into_iter().find(|d| d.constraint == Some(i))?;
        let c = self.constraints.get_mut(i)?.as_object_mut()?;
        if dim.driven {
            // Without rays the wedge runs counterclockwise from l1, and lines dragged past each other swap sides.
            if let Look::Angle { s1, s2, rays: None } = dim.look {
                if (s1[1] - s1[0]).perp_dot(s2[1] - s2[0]) < 0. {
                    let (l1, l2) = (c["l1"].take(), c["l2"].take());
                    (c["l1"], c["l2"]) = (l2, l1);
                }
            }
            c.remove("driven");
            c.insert("value".into(), json!((dim.value * 1e6).round() / 1e6));
        } else {
            c.insert("driven".into(), Value::Bool(true));
        }
        self.resolve(false);
        Some(match dim.driven {
            true => tr!("sketch.step.set", what = dim.label),
            false => tr!("sketch.step.reference", what = dim.label),
        })
    }
}

#[cfg(test)]
#[path = "lists_tests.rs"]
mod tests;
