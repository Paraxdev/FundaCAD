//! A shape left half drawn when its sketch closed, kept so its notice can bring it back.

use glam::DVec2;
use serde_json::Value;

use super::dim_fields::DimFields;
use super::draw::SMALLEST;
use super::snap::Snap;
use super::{Editor, Tool};

#[derive(Clone, Debug)]
pub struct Half {
    pub feature: String,
    /// The sketch as it was, the clicks may be tied to its shapes.
    entities: Vec<Value>,
    tool: Tool,
    construction: bool,
    polygon_sides: u32,
    tangent_arc: bool,
    clicks: Vec<Snap>,
    chain_start: DVec2,
    cursor: Option<Snap>,
    dims_in: Option<DimFields>,
}

impl Editor {
    /// The shape in flight. A single point nothing was drawn from yet is none, and so is the next line of a chain.
    pub fn half(&self) -> Option<Half> {
        let first = self.clicks.first().filter(|_| self.tool.draws() && !self.chain_going())?;
        let typed = self.dims_in.as_ref().is_some_and(DimFields::touched);
        let drawn =
            typed || self.clicks.len() > 1 || self.cursor.as_ref().is_some_and(|c| c.p.distance(first.p) > SMALLEST);
        drawn.then(|| Half {
            feature: self.feature.clone(),
            entities: self.entities.clone(),
            tool: self.tool,
            construction: self.construction,
            polygon_sides: self.polygon_sides,
            tangent_arc: self.tangent_arc,
            clicks: self.clicks.clone(),
            chain_start: self.chain_start,
            cursor: self.cursor.clone(),
            dims_in: self.dims_in.clone(),
        })
    }

    /// Goes on with `half`, false when the sketch has changed since.
    pub fn take_up(&mut self, half: Half) -> bool {
        if half.feature != self.feature || half.entities != self.entities {
            return false;
        }
        self.tool = half.tool;
        self.construction = half.construction;
        self.polygon_sides = half.polygon_sides;
        self.tangent_arc = half.tangent_arc;
        self.clicks = half.clicks;
        self.chain_start = half.chain_start;
        self.cursor = half.cursor;
        self.dims_in = half.dims_in;
        self.track_dims();
        true
    }
}
