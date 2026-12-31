//! Where a dimension's label sits, FundaCAD 1's placements: an offset in sketch mm from the dimension's natural
//! anchor, kept on the constraint as `place` or, for a shape's own dimension, on the shape as `dimPlace.<field>`.

use glam::DVec2;
use serde_json::{json, Map, Value};

/// dimensionTool.ts's MIN_PLACE_PX and MAX_PLACE_PX: nearer than this to the geometry is no placement, further is
/// held to the most.
const MIN_PLACE_PX: f64 = 18.;
const MAX_PLACE_PX: f64 = 600.;
/// Under this much movement a press on a label is a click that opens its number.
pub const DRAG_PX: f64 = 4.;

#[derive(Clone, Debug, PartialEq)]
pub enum PlaceAt {
    Entity { id: String, field: &'static str },
    Constraint { id: String },
}

fn by_id<'a>(list: &'a [Value], id: &str) -> Option<&'a Value> {
    list.iter().find(|v| v.get("id").and_then(Value::as_str) == Some(id))
}

fn offset(v: &Value) -> Option<DVec2> {
    Some(DVec2::new(v.get("ox")?.as_f64()?, v.get("oy")?.as_f64()?))
}

/// The stored placement, None when there is none.
pub fn read(entities: &[Value], constraints: &[Value], at: &PlaceAt) -> Option<DVec2> {
    match at {
        PlaceAt::Entity { id, field } => on_entity(by_id(entities, id)?, field),
        PlaceAt::Constraint { id } => offset(by_id(constraints, id)?.get("place")?),
    }
}

pub(super) fn on_entity(e: &Value, field: &str) -> Option<DVec2> {
    offset(e.get("dimPlace")?.get(field)?)
}

/// clampPlace: rounded to 1e-4 mm, held to the most, and None when too near to be a placement.
pub fn clamp(p: DVec2, mm_per_px: f64) -> Option<DVec2> {
    let r4 = |x: f64| (x * 1e4).round() / 1e4;
    if !(mm_per_px > 0.) {
        return Some(DVec2::new(r4(p.x), r4(p.y)));
    }
    let len = p.length();
    if len < MIN_PLACE_PX * mm_per_px {
        return None;
    }
    let s = (MAX_PLACE_PX * mm_per_px).min(len) / len;
    Some(DVec2::new(r4(p.x * s), r4(p.y * s)))
}

/// Writes or, for None, drops the placement. An emptied `dimPlace` goes too, as FundaCAD 1 keeps the file.
pub fn write(entities: &mut [Value], constraints: &mut [Value], at: &PlaceAt, p: Option<DVec2>) {
    let (list, id) = match at {
        PlaceAt::Entity { id, .. } => (entities, id),
        PlaceAt::Constraint { id } => (constraints, id),
    };
    let Some(item) = list.iter_mut().find(|v| v.get("id").and_then(Value::as_str) == Some(id.as_str())) else {
        return;
    };
    let Some(o) = item.as_object_mut() else { return };
    let v = p.map(|p| json!({"ox": p.x, "oy": p.y}));
    match at {
        PlaceAt::Constraint { .. } => match v {
            Some(v) => drop(o.insert("place".into(), v)),
            None => drop(o.remove("place")),
        },
        PlaceAt::Entity { field, .. } => {
            let mut dp = o.get("dimPlace").and_then(Value::as_object).cloned().unwrap_or_else(Map::new);
            match v {
                Some(v) => drop(dp.insert((*field).into(), v)),
                None => drop(dp.remove(*field)),
            }
            if dp.is_empty() {
                o.remove("dimPlace");
            } else {
                o.insert("dimPlace".into(), Value::Object(dp));
            }
        }
    }
}

/// A label press, a click until it moves `DRAG_PX`, then a drag of its placement.
#[derive(Clone, Debug)]
pub struct LabelDrag {
    pub key: String,
    pub at: Option<PlaceAt>,
    /// The press in the window and on the plane, sketch mm.
    pub start_px: DVec2,
    pub from: DVec2,
    /// The label's placement when pressed, stored or default.
    pub base: DVec2,
    /// The stored placement when pressed.
    pub stored: Option<DVec2>,
    pub moved: bool,
}

/// How a label press ended.
#[derive(Debug, PartialEq)]
pub enum LabelEnd {
    /// It never moved, its number opens.
    Click(String),
    /// Its placement changed, one undo step.
    Placed,
    /// It moved and came back, nothing to record.
    Unchanged,
}

impl LabelDrag {
    /// Past the click distance, the placement for the pointer at `px` on the window and `p` on the plane.
    pub fn to(&mut self, px: DVec2, p: DVec2) -> Option<DVec2> {
        if !self.moved && px.distance(self.start_px) < DRAG_PX {
            return None;
        }
        self.moved = true;
        Some(self.base + p - self.from)
    }
}

impl super::Editor {
    pub fn label_release(&mut self) -> Option<LabelEnd> {
        let ld = self.label_drag.take()?;
        if !ld.moved {
            return Some(LabelEnd::Click(ld.key));
        }
        let now = ld.at.as_ref().and_then(|at| read(&self.entities, &self.constraints, at));
        Some(if now == ld.stored { LabelEnd::Unchanged } else { LabelEnd::Placed })
    }

    /// Esc mid drag: the label goes back where it was, true when a press was in flight.
    pub fn label_cancel(&mut self) -> bool {
        let Some(ld) = self.label_drag.take() else { return false };
        if let Some(at) = ld.at.filter(|_| ld.moved) {
            write(&mut self.entities, &mut self.constraints, &at, ld.stored);
        }
        true
    }
}
