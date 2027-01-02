//! The sketch editor's model, free of GPUI: the open sketch, the drawing tools, snapping, the solve and what each
//! click writes, in FundaCAD 1's .funda sketch format. The viewport draws it and feeds it the cursor
//! (viewport/sketching.rs).

pub mod annot;
pub mod areas;
pub mod arrange;
pub mod body_drag;
pub mod curves;
pub mod dim_expr;
pub mod dim_fields;
pub mod dim_flow;
pub mod dim_seed;
pub mod dims;
pub mod divide;
pub mod draw;
pub mod escape;
pub mod fill;
pub mod glyphs;
pub mod graze;
pub mod grid;
pub mod half;
pub mod heads;
pub mod hold;
pub mod infer_along;
pub mod infer_line;
pub mod key_cursor;
pub mod links;
pub mod lists;
pub mod loose;
pub mod menu;
pub mod modify;
pub mod oval;
pub mod pairs;
pub mod palette;
pub mod pattern;
pub mod picks;
pub mod place;
pub mod plane;
pub mod plane_edges;
pub mod point_entry;
pub mod point_refs;
pub mod poles;
pub mod project;
pub mod regions;
pub mod relations;
pub mod rules;
pub mod selection;
pub mod snap;
pub mod solve;
pub mod text;
pub mod tools;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use fundacad_sketch::{DragRefused, Entity};
use glam::DVec2;
use serde_json::{json, Map, Value};

use crate::i18n::{t, tr};

pub use plane::Plane;
use snap::{point_relation, Snap};
use solve::{How, Solved};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Line,
    Rectangle,
    Circle,
    Arc,
    Polygon,
    Spline,
    Bspline,
    Point,
    Slot,
    CenterRectangle,
    Rectangle3,
    Circle2,
    Circle3,
    Ellipse,
    Dimension,
    /// A constraint pick tool, by its .funda type.
    Constrain(&'static str),
    Trim,
    Offset,
    Extend,
    Break,
    Fillet,
    Chamfer,
    Mirror,
    Move,
    Copy,
    Rotate,
    Scale,
    /// A sketch pattern tool, by its .funda type.
    Pattern(&'static str),
    Project,
    Text,
}

impl Tool {
    /// The command that arms it, None for the resting Select.
    pub fn action(self) -> Option<&'static str> {
        Some(match self {
            Tool::Select => return None,
            Tool::Line => "line",
            Tool::Rectangle => "rectangle",
            Tool::Circle => "circle",
            Tool::Arc => "arc",
            Tool::Polygon => "polygon",
            Tool::Spline => "spline",
            Tool::Bspline => "bspline",
            Tool::Point => "point",
            Tool::Slot => "slot",
            Tool::CenterRectangle => "centerRectangle",
            Tool::Rectangle3 => "rectangle3",
            Tool::Circle2 => "circle2",
            Tool::Circle3 => "circle3",
            Tool::Ellipse => "ellipse",
            Tool::Dimension => "dimension",
            Tool::Constrain(kind) => kind,
            Tool::Trim => "trim",
            Tool::Offset => "offset",
            Tool::Extend => "extend",
            Tool::Break => "break",
            Tool::Fillet => "fillet-sketch",
            Tool::Chamfer => "chamfer-sketch",
            Tool::Mirror => "mirror-sketch",
            Tool::Move => "move-sketch",
            Tool::Copy => "copy-sketch",
            Tool::Rotate => "rotate-sketch",
            Tool::Scale => "scale-sketch",
            Tool::Pattern(kind) => kind,
            Tool::Project => "project",
            Tool::Text => "text",
        })
    }

    /// Its sketch.hint key.
    pub fn hint(self) -> &'static str {
        match self {
            Tool::Fillet => "fillet",
            Tool::Chamfer => "chamfer",
            Tool::Mirror => "mirror",
            Tool::Move => "move",
            Tool::Copy => "copy",
            Tool::Rotate => "rotate",
            Tool::Scale => "scale",
            _ => self.action().unwrap_or("select"),
        }
    }

    /// The tools whose clicks are points of a new shape.
    pub fn draws(self) -> bool {
        matches!(
            self,
            Tool::Line
                | Tool::Rectangle
                | Tool::Circle
                | Tool::Arc
                | Tool::Polygon
                | Tool::Spline
                | Tool::Bspline
                | Tool::Point
                | Tool::Slot
                | Tool::CenterRectangle
                | Tool::Rectangle3
                | Tool::Circle2
                | Tool::Circle3
                | Tool::Ellipse
        )
    }

    /// The modify tools, which pick whole shapes.
    pub fn modifies(self) -> bool {
        matches!(
            self,
            Tool::Trim
                | Tool::Offset
                | Tool::Extend
                | Tool::Break
                | Tool::Fillet
                | Tool::Chamfer
                | Tool::Mirror
                | Tool::Move
                | Tool::Copy
                | Tool::Rotate
                | Tool::Scale
        )
    }

    /// FundaCAD 1's prompt for what the tool wants next, actionTables.ts SKETCH_PROMPTS.
    pub fn prompt(self) -> String {
        let hint = self.hint();
        let group = match self {
            Tool::Select | Tool::Line | Tool::Rectangle | Tool::Circle if crate::ui::touch_prompt() => "sketch.touch",
            _ => "sketch.hint",
        };
        crate::i18n::t(&format!("{group}.{hint}"))
    }

    pub fn label(self) -> String {
        crate::i18n::t(match self {
            Tool::Select => "viewControls.select",
            Tool::Line => "tool.line",
            Tool::Rectangle => "tool.rectangle",
            Tool::Circle => "tool.circle",
            Tool::Arc => "tool.arc",
            Tool::Polygon => "tool.polygon",
            Tool::Spline => "tool.spline",
            Tool::Bspline => "tool.bspline",
            Tool::Point => "tool.point",
            Tool::Slot => "tool.slot",
            Tool::CenterRectangle => "tool.centerRectangle",
            Tool::Rectangle3 => "tool.rectangle3",
            Tool::Circle2 => "tool.circle2",
            Tool::Circle3 => "tool.circle3",
            Tool::Ellipse => "tool.ellipse",
            Tool::Dimension => "tool.dimension",
            Tool::Constrain(kind) => return crate::i18n::t(&format!("tool.{kind}")),
            Tool::Pattern(kind) => pattern::label_key(kind),
            Tool::Trim => "tool.trim",
            Tool::Offset => "tool.offset",
            Tool::Extend => "tool.extend",
            Tool::Break => "tool.break",
            Tool::Fillet => "tool.fillet",
            Tool::Chamfer => "tool.chamfer",
            Tool::Mirror => "tool.mirror",
            Tool::Move => "tool.moveRotate",
            Tool::Copy => "tool.copy",
            Tool::Rotate => "tool.rotate",
            Tool::Scale => "tool.scale",
            Tool::Project => "tool.project",
            Tool::Text => "tool.text",
        })
    }

    /// The tools that act on the selection about clicked points.
    pub fn transforms(self) -> bool {
        matches!(self, Tool::Move | Tool::Copy | Tool::Rotate | Tool::Scale)
    }
}

/// A point or a whole shape being dragged: the sketch as it was and the point grabbed.
#[derive(Clone, Debug)]
pub struct Drag {
    pub entities: Vec<Value>,
    /// The constraints as they were, a drag can let soft ones go and Esc brings them back.
    pub constraints: Vec<Value>,
    pub from: DVec2,
    pub moved: bool,
    /// Whether this drag already said that its point is fixed.
    pub told: bool,
    /// Snap anchors less those on shapes holding the grabbed point, which move with it.
    pub anchors: Vec<snap::Cand>,
    /// The shape held by its body, None for a point.
    pub body: Option<body_drag::Body>,
    /// The ellipse held by an end of an axis, and which end.
    pub axis: Option<(String, usize)>,
    /// The press as a Select click, `(at, tolerance, Shift)`, until the pointer travels.
    pub tap: Option<(DVec2, f64, bool)>,
}

/// How far in px a press on a point travels before it drags it.
const DRAG_PX: f64 = 3.0;

pub struct Editor {
    pub feature: String,
    pub name: String,
    pub plane: Plane,
    pub entities: Vec<Value>,
    pub constraints: Vec<Value>,
    pub params: HashMap<String, f64>,
    pub tool: Tool,
    /// The next shape is drawn as construction.
    pub construction: bool,
    pub clicks: Vec<Snap>,
    /// Where the line chain began, the only landing that ends it.
    chain_start: DVec2,
    pub cursor: Option<Snap>,
    pub solved: Solved,
    /// The selected shapes, a rectangle side as `rect~k`.
    pub selected: Vec<String>,
    /// The selected points of shapes, and the origin.
    pub sel_points: Vec<point_refs::PointRef>,
    /// How much further than a pointer's a pick of a point reaches.
    pub reach: f64,
    pub drag: Option<Drag>,
    pub label_drag: Option<place::LabelDrag>,
    pub polygon_sides: u32,
    /// The Arc tool's tangent mode, A again while it is armed.
    pub tangent_arc: bool,
    /// The pick tolerance in mm at the last hover.
    pub pick_tol: f64,
    /// The palette's Snap switch, which FundaCAD 1 aims at the grid lattice only.
    pub snap_grid: bool,
    /// New dimensions measure instead of drive.
    pub reference: bool,
    /// A constraint tool's, Fillet's or Dimension's first pick.
    pub first: Option<String>,
    /// The field the view is to open, taken by it.
    pub dim_ask: Option<dim_flow::DimAsk>,
    pub dim_fresh: Option<dim_flow::DimFresh>,
    /// The point picks of the constraint tools and Dimension so far.
    pub points: Vec<point_refs::PointRef>,
    /// The number a modify tool is waiting for, as typed so far.
    pub entry: Option<String>,
    /// The X and Y box of a draw tool, opened by keys.
    pub point_box: Option<point_entry::PointBox>,
    /// The size fields of a line, rectangle or circle in flight.
    pub dims_in: Option<dim_fields::DimFields>,
    /// Where the last point went, which @dx,dy adds to with no shape in flight.
    pub last_point: Option<DVec2>,
    pub key_walk: key_cursor::KeyWalk,
    // A typed point is placed where it reads, a line from it is not squared to an axis.
    exact: bool,
    /// Ctrl is held, points land where the pointer is.
    pub free: bool,
    /// Where the pointer last was, before any snapping.
    raw: DVec2,
    along: Option<infer_along::Along>,
    /// The origin, once a click of the shape in flight snapped to it.
    pin: Option<DVec2>,
    pub offset: Option<tools::OffsetPick>,
    /// FundaCAD 1's Chain Selection, on by default: Offset takes the whole connected chain of lines and arcs.
    pub offset_chain: bool,
    /// The Dimension menu's Radius or Diameter choice for the circles and arcs it dimensions next.
    pub dim_round: Option<&'static str>,
    /// Fillet's two lines, waiting for the radius.
    pub fillet: Option<(String, String)>,
    pub mirror: Option<tools::Mirror>,
    /// The shape a modify tool would act on under the cursor.
    pub hot: Option<String>,
    /// A line for the status bar the viewport says once.
    pub notice: Option<String>,
    /// The sketch's pattern definitions, the one being placed or edited apart.
    pub patterns: Vec<Value>,
    pub pattern: Option<pattern::Pending>,
    /// The on-canvas gizmo's pose while one of its handles is held.
    pub gizmo: Option<modify::Similarity>,
    /// The outlines of the texts, handed over by the view that asks the engine for them.
    pub texts: Arc<text::Outlines>,
    /// The picked control point, entity id and pole index; it counts only through `selected_pole`.
    pub pole: Option<(String, usize)>,
    /// The model edges lying in the sketch plane, the host face's outline, set by the view from its scene.
    pub plane_edges: Vec<plane_edges::PlaneEdge>,
    pub face_anchors: Vec<snap::Cand>,
    /// The plane edges an Offset click would take, lit under the cursor.
    pub edge_hot: Vec<usize>,
    /// Plane edges an Offset click took, waiting for the view to project them.
    pub edge_ask: Option<Vec<usize>>,
    /// The id of that projection while it is out, a second click would race it and only its reply counts.
    pub edge_wait: Option<u64>,
    /// What `plane_edges` were found from, so the view finds them again only when the scene or plane moved.
    pub edges_key: Option<plane_edges::EdgesKey>,
    /// The areas with what they were found from, since the view asks for them every frame.
    arrangement: Mutex<Option<(RegionKey, Arc<regions::Arrangement>)>>,
    loose: Mutex<Option<loose::Found>>,
}

/// What a sketch's areas follow from.
struct RegionKey {
    solved: Vec<Entity>,
    entities: Vec<Value>,
    patterns: Vec<Value>,
    pending: Option<Value>,
    params: HashMap<String, f64>,
}

impl RegionKey {
    fn of(e: &Editor) -> Self {
        RegionKey {
            solved: e.solved.entities.clone(),
            entities: e.entities.clone(),
            patterns: e.patterns.clone(),
            pending: e.pattern.as_ref().map(|q| q.pat.clone()),
            params: e.params.clone(),
        }
    }

    fn holds(&self, e: &Editor) -> bool {
        self.solved == e.solved.entities
            && self.entities == e.entities
            && self.patterns == e.patterns
            && self.pending.as_ref() == e.pattern.as_ref().map(|q| &q.pat)
            && self.params == e.params
    }
}

pub type Feature = Map<String, Value>;

pub fn feature<'a>(doc: &'a Map<String, Value>, id: &str) -> Option<&'a Feature> {
    doc.get("features")?
        .as_array()?
        .iter()
        .filter_map(Value::as_object)
        .find(|f| f.get("id").and_then(Value::as_str) == Some(id))
}

pub fn feature_mut<'a>(doc: &'a mut Map<String, Value>, id: &str) -> Option<&'a mut Feature> {
    doc.get_mut("features")?
        .as_array_mut()?
        .iter_mut()
        .filter_map(Value::as_object_mut)
        .find(|f| f.get("id").and_then(Value::as_str) == Some(id))
}

fn list(f: &Feature, k: &str) -> Vec<Value> {
    f.get(k).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// An id not yet in `taken`, `<prefix><n>`.
pub fn fresh_id(prefix: &str, taken: &[&str]) -> String {
    (1..).map(|n| format!("{prefix}{n}")).find(|id| !taken.contains(&id.as_str())).expect("an unused id")
}

/// Writes a sketch's patterns into its feature.
pub fn write_patterns(doc: &mut Map<String, Value>, id: &str, patterns: &[Value]) -> Result<(), String> {
    let f = feature_mut(doc, id).ok_or("the sketch is gone")?;
    if patterns.is_empty() {
        f.remove("patterns");
    } else {
        f.insert("patterns".into(), Value::Array(patterns.to_vec()));
    }
    Ok(())
}

/// Writes a sketch's entities and constraints into its feature.
pub fn write(doc: &mut Map<String, Value>, id: &str, entities: &[Value], constraints: &[Value]) -> Result<(), String> {
    let f = feature_mut(doc, id).ok_or("the sketch is gone")?;
    let old_entities = f.insert("entities".into(), Value::Array(entities.to_vec()));
    let old_constraints = if constraints.is_empty() {
        f.remove("constraints")
    } else {
        f.insert("constraints".into(), Value::Array(constraints.to_vec()))
    };

    // The next dimension or shape can reuse a deleted id. Keep its parameter for other expressions,
    // but detach the target only if this edit removed it from this sketch.
    let Some(defs) = doc.get_mut("paramDefs").and_then(Value::as_object_mut) else { return Ok(()) };
    for def in defs.values_mut().filter_map(Value::as_object_mut) {
        let Some(target) = def.get("target").filter(|t| t["sketch"] == id) else { continue };
        let (old, new, key) = match target["kind"].as_str() {
            Some("constraint") => (&old_constraints, constraints, "constraint"),
            Some("entity") => (&old_entities, entities, "entity"),
            _ => continue,
        };
        let Some(item) = target[key].as_str() else { continue };
        let has = |list: &[Value]| list.iter().any(|e| e["id"] == item);
        if !has(new) && old.as_ref().and_then(Value::as_array).is_some_and(|list| has(list)) {
            def.remove("target");
        }
    }
    Ok(())
}

fn ids(vals: &[Value]) -> Vec<&str> {
    vals.iter().filter_map(|v| v.get("id").and_then(Value::as_str)).collect()
}

/// A new sketch feature on `plane` (a named plane or a plane def), at the rollback marker. Its id. A `face`
/// selector and `at` point in a plane def move onto the feature, so the sketch follows that face as in FC1.
pub fn add_sketch(doc: &mut Map<String, Value>, mut plane: Value) -> Result<String, String> {
    let follow: Vec<(&str, Value)> =
        ["face", "at"].into_iter().filter_map(|k| Some((k, plane.as_object_mut()?.remove(k)?))).collect();
    let id = fresh_id("sketch", &crate::tools::taken_ids(doc));
    let fs = doc.entry("features").or_insert_with(|| json!([])).as_array_mut().ok_or("features is not a list")?;
    let n = fs.iter().filter(|f| f.get("type").and_then(Value::as_str) == Some("sketch")).count() + 1;
    let mut f = json!({"id": id, "type": "sketch", "name": format!("Sketch {n}"), "plane": plane, "entities": []});
    for (k, v) in follow {
        f[k] = v;
    }
    crate::tools::insert(doc, f)?;
    Ok(id)
}

/// The outline of a polygon or a slot, the closed shapes that never reach the solver.
/// The number field `k` of `e` as FundaCAD 1's resolveRealEntities reads it, a parameter name by its value.
pub fn field(e: &Value, k: &str, params: &HashMap<String, f64>) -> Option<f64> {
    match e.get(k)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => params.get(s).copied(),
        _ => None,
    }
}

pub fn polygon_points(e: &Value, params: &HashMap<String, f64>) -> Option<Vec<DVec2>> {
    let n = |k: &str| field(e, k, params);
    if e.get("type").and_then(Value::as_str) == Some("slot") {
        let (a, b) = (DVec2::new(n("x1")?, n("y1")?), DVec2::new(n("x2")?, n("y2")?));
        return Some(draw::slot_outline(a, b, n("width")?));
    }
    let (x, y, r, sides, angle) = (n("x")?, n("y")?, n("radius")?, n("sides")?, n("angle").unwrap_or(0.0));
    let k = (sides.round() as usize).max(3);
    Some(
        (0..k)
            .map(|i| {
                DVec2::new(x, y)
                    + DVec2::from_angle(angle.to_radians() + i as f64 / k as f64 * std::f64::consts::TAU) * r
            })
            .collect(),
    )
}

fn r3(v: f64) -> f64 {
    (v * 1e3).round() / 1e3
}

impl Editor {
    pub fn open(doc: &Map<String, Value>, id: &str) -> Option<Self> {
        let f = feature(doc, id)?;
        if f.get("type").and_then(Value::as_str) != Some("sketch") {
            return None;
        }
        let mut plane = Plane::from_spec(f.get("plane")?)?;
        if f.get("face").is_some_and(|v| !v.is_null()) {
            plane = plane.following_face();
        }
        let constraints = with_ids(list(f, "constraints"));
        let mut e = Self {
            feature: id.to_string(),
            name: f.get("name").and_then(Value::as_str).unwrap_or(id).to_string(),
            plane,
            entities: list(f, "entities"),
            constraints,
            params: solve::params(doc),
            tool: Tool::Select,
            construction: false,
            clicks: Vec::new(),
            chain_start: DVec2::ZERO,
            cursor: None,
            solved: Solved::default(),
            selected: Vec::new(),
            sel_points: Vec::new(),
            reach: 1.0,
            drag: None,
            polygon_sides: 6,
            tangent_arc: false,
            pick_tol: snap::PIXEL_TOL,
            snap_grid: true,
            reference: false,
            first: None,
            dim_ask: None,
            dim_fresh: None,
            points: Vec::new(),
            entry: None,
            point_box: None,
            dims_in: None,
            last_point: None,
            key_walk: Default::default(),
            exact: false,
            free: false,
            raw: DVec2::ZERO,
            along: None,
            pin: None,
            offset: None,
            offset_chain: true,
            dim_round: None,
            fillet: None,
            mirror: None,
            hot: None,
            notice: None,
            patterns: list(f, "patterns"),
            pattern: None,
            label_drag: None,
            gizmo: None,
            texts: Default::default(),
            pole: None,
            plane_edges: Vec::new(),
            face_anchors: Vec::new(),
            edge_hot: Vec::new(),
            edge_ask: None,
            edge_wait: None,
            edges_key: None,
            arrangement: Mutex::new(None),
            loose: Mutex::new(None),
        };
        e.resolve(false);
        Some(e)
    }

    /// Reads the document again after an undo or a panel edit, unless a drag is in flight.
    pub fn reload(&mut self, doc: &Map<String, Value>) -> bool {
        if self.drag.is_some() || self.label_drag.is_some() {
            return true;
        }
        let Some(f) = feature(doc, &self.feature) else { return false };
        let (es, cs) = (list(f, "entities"), with_ids(list(f, "constraints")));
        let params = solve::params(doc);
        let ps = list(f, "patterns");
        if ps != self.saved_patterns() {
            self.reload_patterns(ps);
        }
        // Plane edges an offset projected for itself live only in the editor until it commits.
        let added = self.offset.as_ref().map_or(&[][..], |o| &o.added[..]);
        let ours = |e: &&Value| !e.get("id").and_then(Value::as_str).is_some_and(|id| added.iter().any(|a| a == id));
        let same = if added.is_empty() { es == self.entities } else { es.iter().eq(self.entities.iter().filter(ours)) };
        if !same || cs != self.constraints || params != self.params {
            if !added.is_empty() {
                self.offset = None;
                self.entry = None;
            }
            (self.entities, self.constraints, self.params) = (es, cs, params);
            self.clicks.clear();
            self.pole = None;
            self.end_dim();
            let ids: Vec<&str> = self.entities.iter().filter_map(|e| e.get("id").and_then(Value::as_str)).collect();
            self.selected.retain(|s| ids.contains(&selection::base(s)));
            self.resolve(false);
            self.drop_lost_points();
            self.history_moved();
        }
        true
    }

    /// Solves the sketch, keeping the solved positions when `keep`.
    pub fn resolve(&mut self, keep: bool) {
        self.resolve_how(keep, How::Plain);
    }

    fn resolve_how(&mut self, keep: bool, how: How) {
        let (out, mut solved) = solve::solve(&self.entities, &self.constraints, &self.params, how, true);
        if keep && solved.ok {
            self.entities = out;
        }
        self.let_go(&mut solved);
        self.solved = solved;
    }

    /// Drops the soft relations a solve let go of and says so once.
    fn let_go(&mut self, solved: &mut Solved) {
        let gone = solve::drop_released(&mut self.constraints, solved);
        if gone.is_empty() {
            return;
        }
        self.notice = solve::let_go_line(&solve::names_of(&gone));
    }

    /// Makes the soft relation at `i` a hard constraint that an edit no longer lets go of.
    pub fn promote(&mut self, i: usize) -> Option<String> {
        let c = self.constraints.get_mut(i).filter(|c| solve::is_soft(c))?;
        c.as_object_mut()?.remove("soft");
        let rows = relations::constraint_rows(
            &self.entities,
            &self.constraints[i..=i],
            &Default::default(),
            &Default::default(),
        );
        self.resolve(false);
        Some(tr!("sketch.step.keep", step = rows[0].name.clone()))
    }

    /// The sketch's entities and constraints written into its feature.
    #[cfg(test)]
    pub fn write(&self, doc: &mut Map<String, Value>) -> Result<(), String> {
        write(doc, &self.feature, &self.entities, &self.constraints)
    }

    pub fn is_construction(&self, id: &str) -> bool {
        self.entities.iter().any(|e| {
            e.get("id").and_then(Value::as_str) == Some(id)
                && e.get("construction").and_then(Value::as_bool) == Some(true)
        })
    }

    pub fn construction_ids(&self) -> HashSet<String> {
        self.entities
            .iter()
            .filter(|e| e.get("construction").and_then(Value::as_bool) == Some(true))
            .filter_map(|e| e.get("id").and_then(Value::as_str).map(String::from))
            .collect()
    }

    pub fn polygons(&self) -> Vec<(String, Vec<DVec2>)> {
        self.entities
            .iter()
            .filter(|e| matches!(e.get("type").and_then(Value::as_str), Some("polygon" | "slot")))
            .filter_map(|e| Some((e.get("id")?.as_str()?.to_string(), polygon_points(e, &self.params)?)))
            .collect()
    }

    /// The closed areas, polygons included.
    pub fn regions(&self) -> Vec<Vec<DVec2>> {
        self.regions_on(&[])
    }

    /// The closed areas, cut where curves cross as the engine subdivides them, and again along `cuts`, the lines
    /// where the model under the sketch ends.
    pub fn regions_on(&self, cuts: &[Vec<DVec2>]) -> Vec<Vec<DVec2>> {
        let a = self.arrangement();
        if !cuts.is_empty() {
            if let Some(split) = arrange::split_by_footprint(&a.groups, &a.regions, cuts) {
                return split;
            }
        }
        a.regions.clone()
    }

    /// The pattern copies and the closed areas they bound with the sketch's own shapes, found again only when what
    /// they follow from changed.
    pub fn arrangement(&self) -> Arc<regions::Arrangement> {
        let mut cache = self.arrangement.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, a)) = cache.as_ref().filter(|(key, _)| key.holds(self)) {
            return a.clone();
        }
        let a = Arc::new(self.arrange());
        *cache = Some((RegionKey::of(self), a.clone()));
        a
    }

    fn arrange(&self) -> regions::Arrangement {
        let copies = self.derived_bounds();
        let mut cons = self.construction_ids();
        cons.extend(copies.construction.iter().cloned());
        let entities: Cow<[Entity]> = if copies.entities.is_empty() {
            Cow::Borrowed(&self.solved.entities)
        } else {
            Cow::Owned(self.solved.entities.iter().chain(&copies.entities).cloned().collect())
        };
        let polygons: Vec<Vec<DVec2>> = (self.polygons().into_iter().chain(copies.polygons.iter().cloned()))
            .filter(|(id, _)| !cons.contains(id))
            .map(|(_, p)| p)
            .collect();
        let open = loose::unmet_ends(&self.solved.entities, &entities, &cons, &polygons);
        let mut out = regions::regions(&entities, &cons);
        out.extend(polygons.iter().cloned());
        let mut groups: Vec<arrange::Group> = regions::curves(&entities, &cons)
            .iter()
            .map(|(l, curved)| if *curved { arrange::Group::curved(l) } else { arrange::Group::of(l) })
            .collect();
        groups.extend(polygons.into_iter().map(|mut p| {
            p.extend(p.first().copied());
            arrange::Group::of(&p)
        }));
        if !arrange::dense(&groups) && arrange::crossing(&groups) {
            let cells = arrange::trace(&arrange::planarize(&groups));
            // Fewer cells than closed outlines means the walk lost one, keep the outlines then.
            if cells.len() >= out.len() {
                out = cells;
            }
        }
        regions::Arrangement { copies, groups, regions: out, open }
    }

    /// A world point inside each area a whole sketch extrude fills, nested outlines left as holes.
    pub fn fill_points(&self) -> Vec<[f64; 3]> {
        regions::fill_points(&self.regions()).into_iter().map(|p| self.plane.to_3d(p).to_array()).collect()
    }

    /// The undo label when a pending pattern was kept.
    pub fn set_tool(&mut self, tool: Tool) -> Option<String> {
        if tool != self.tool {
            self.tangent_arc = false;
            self.dim_round = None;
        }
        self.tool = tool;
        self.key_walk = Default::default();
        self.clicks.clear();
        self.dims_in = None;
        self.first = None;
        self.dim_fresh = None;
        self.points.clear();
        self.select_only(Vec::new());
        self.hot = None;
        self.edge_hot.clear();
        self.edge_wait = None;
        self.cancel_modify();
        self.mirror = (tool == Tool::Mirror).then(tools::Mirror::default);
        // FC1's flushPending: a pattern still being placed or edited is kept, an edited one is out of the list.
        self.pattern.take().and_then(|q| q.place(&mut self.patterns))
    }

    pub fn escape_state(&self) -> escape::State {
        escape::State {
            dragging: self.drag.is_some(),
            pending: !self.clicks.is_empty()
                || self.first.is_some()
                || !self.points.is_empty()
                || self.entry.is_some()
                || self.point_box.is_some()
                || self.pattern.is_some()
                || self.mirror.as_ref().is_some_and(|m| !m.objects.is_empty() || m.line.is_some()),
            selection: !self.selected.is_empty() || !self.sel_points.is_empty(),
            armed: self.tool != Tool::Select,
        }
    }

    /// Esc: peels one layer, false when none is left and the caller finishes the sketch.
    pub fn escape(&mut self) -> bool {
        if self.tool == Tool::Mirror && self.mirror.is_some() && self.drag.is_none() {
            self.mirror_cancel();
            return true;
        }
        match escape::action(self.escape_state()) {
            escape::Action::CancelDrag => {
                if let Some(d) = self.drag.take() {
                    (self.entities, self.constraints) = (d.entities, d.constraints);
                    self.notice = None;
                    self.resolve(false);
                }
            }
            escape::Action::CancelPending => {
                self.clicks.clear();
                self.first = None;
                self.dim_fresh = None;
                self.points.clear();
                self.cancel_modify();
                self.dims_in = None;
            }
            escape::Action::ClearSelection => self.select_only(Vec::new()),
            escape::Action::ArmSelect => drop(self.set_tool(Tool::Select)),
            escape::Action::Close => return false,
        }
        true
    }

    pub fn hover(&mut self, raw: DVec2, px_per_mm: f64) {
        self.key_walk = Default::default();
        self.raw = raw;
        self.pick_tol = snap::PIXEL_TOL / px_per_mm;
        self.cursor = Some(
            if self.free
                || matches!(self.tool, Tool::Select | Tool::Dimension | Tool::Constrain(_))
                || (self.tool.modifies() && !self.tool.transforms())
            {
                Snap::free(raw)
            } else {
                let es = &self.solved.entities;
                let drawn = snap::candidates(es, &self.plane);
                let anchors = drawn.iter().chain(&self.face_anchors);
                let mut s = snap::snap(raw, anchors, &snap::curves(es), px_per_mm, self.snap_grid);
                self.snap_origin(&mut s);
                s
            },
        );
        if let Some(c) = self.pick_candidate(raw, self.pick_tol * self.reach) {
            self.cursor = Some(c);
        }
        self.follow_along(raw);
        if self.tool.modifies() {
            self.hot = (self.offset.is_none() && !self.tool.transforms())
                .then(|| self.modify_hit(raw, snap::PIXEL_TOL / px_per_mm))
                .flatten();
            self.edge_hot = self.plane_edge_pick(raw, snap::PIXEL_TOL / px_per_mm);
            self.offset_follow(raw);
        }
        // A held gizmo handle follows the pointer itself, a snap to the copies it moves would make it jump.
        let held = self.pattern.as_ref().is_some_and(|q| q.grip.is_some());
        if let Some(p) = self.cursor.as_ref().map(|c| if held { raw } else { c.p }).filter(|_| self.pattern.is_some()) {
            self.pattern_follow(p, pattern::CENTRE_GRAB_PX / px_per_mm);
        }
        self.track_dims();
    }

    /// Ctrl went down or up with the pointer at rest, false when nothing on screen follows from it.
    pub fn set_free(&mut self, free: bool, px_per_mm: f64) -> bool {
        if std::mem::replace(&mut self.free, free) == free
            || self.cursor.is_none()
            || self.drag.is_some()
            || self.key_walk.engaged
            || self.point_box.is_some()
        {
            return false;
        }
        self.hover(self.raw, px_per_mm);
        true
    }

    /// The snap lattice at the last hover, 0 with grid snap off.
    fn infer_step(&self) -> f64 {
        if self.snap_grid {
            snap::grid_step(snap::PIXEL_TOL / self.pick_tol)
        } else {
            0.0
        }
    }

    /// The axis a line from `a` to `end` is drawn along, and its end squared to it. As in FundaCAD 1 the side that
    /// closes a chain takes only an axis it already runs on, squaring it would pull it off the start.
    fn line_axis(&self, a: DVec2, end: DVec2, step: f64) -> Option<(&'static str, DVec2)> {
        if self.free && !self.exact {
            return None;
        }
        let tol = if self.closes_chain(end) { 0.0 } else { infer_line::INFER_TOL_DEG };
        snap::axis_of(a, end, step, tol)
    }

    fn closes_chain(&self, end: DVec2) -> bool {
        end.distance(self.chain_start) < 1e-3
    }

    /// The axis the line being drawn would be constrained to, for the H or V tag by the cursor.
    pub fn line_axis_hint(&self) -> Option<&'static str> {
        if self.tool != Tool::Line || self.dims_end().is_some() {
            return None;
        }
        let (a, end) = (self.clicks.first()?.p, self.cursor.as_ref()?);
        let (k, b) = self.line_axis(a, end.p, self.infer_step())?;
        (!self.exact || b == end.p).then_some(k)
    }

    /// Moves the end of the line being drawn onto the way out of the curve it starts on, else onto the parallel or
    /// perpendicular of a line near it. A real point or
    /// curve under the pointer is kept, and only named when it lies on that direction already.
    fn follow_along(&mut self, raw: DVec2) {
        self.along = None;
        let turned = self.dims_in.as_ref().is_some_and(|d| d.held(dim_fields::Name::Angle).is_some());
        if self.tool != Tool::Line || self.free || turned {
            return;
        }
        let (Some(a), Some(at)) = (self.clicks.first().map(|c| c.p), self.cursor.as_ref()) else { return };
        let squared = |p| snap::axis_of(a, p, 0.0, infer_line::INFER_TOL_DEG).is_some();
        if squared(raw) || self.line_axis(a, at.p, self.infer_step()).is_some() {
            return;
        }
        let spans = self.solved.entities.iter().flat_map(|e| {
            let lines = match e {
                Entity::Rectangle { id, .. } => (0..4).map(|k| format!("{id}~{k}")).collect(),
                _ => vec![e.id().to_string()],
            };
            lines.into_iter().filter_map(|l| dims::span_of(std::slice::from_ref(e), &l).map(|(p, q)| (l, p, q)))
        });
        let on = self.goes_on().filter(|_| a.distance(raw) > self.pick_tol);
        let on = on.and_then(|(dir, prev)| infer_along::infer_on(a, raw, dir, prev));
        let Some((along, end)) = on.or_else(|| infer_along::infer_along(a, raw, self.pick_tol, spans)) else { return };
        if !along.holds(a, at.p) {
            let loose = match at.kind {
                snap::Kind::Free => true,
                snap::Kind::Grid | snap::Kind::Align => raw.distance(end) < raw.distance(at.p),
                _ => false,
            };
            if !loose || squared(end) {
                return;
            }
            self.cursor = Some(Snap { kind: snap::Kind::Align, ..Snap::free(end) });
        }
        self.along = Some(along);
    }

    /// The line the one being drawn runs along or square to as shown, and the ends it is shown with.
    pub fn along_hint(&self) -> Option<(&infer_along::Along, DVec2, DVec2)> {
        let along = self.along.as_ref().filter(|_| self.tool == Tool::Line)?;
        let a = self.clicks.first()?.p;
        let b = self.dims_end().or_else(|| Some(self.cursor.as_ref()?.p))?;
        along.holds(a, b).then_some((along, a, b))
    }

    pub fn track_dims(&mut self) {
        let pts: Vec<DVec2> = self.clicks.iter().map(|c| c.p).collect();
        let Some(c) = self.cursor.as_ref().map(|c| c.p).filter(|_| !pts.is_empty()) else {
            self.dims_in = None;
            return;
        };
        match &mut self.dims_in {
            Some(d) if d.pts == pts => d.track(self.tool, c),
            before => {
                let width = before
                    .as_ref()
                    .filter(|d| self.tool == Tool::Rectangle3 && pts.len() == 2 && d.pts[..] == pts[..1])
                    .and_then(|d| d.held(dim_fields::Name::Width));
                *before =
                    dim_fields::DimFields::new(self.tool, &pts, c).map(|d| dim_fields::DimFields { edge: width, ..d });
            }
        }
        self.show_sides();
    }

    fn show_sides(&mut self) {
        let sides = f64::from(self.polygon_sides);
        // While a count is typed the field keeps the one from before, which a refused count goes back to.
        if let Some(f) = self.sides_field().filter(|f| f.text.is_none()) {
            f.live = sides;
        }
    }

    fn sides_field(&mut self) -> Option<&mut dim_fields::DimField> {
        self.dims_in.as_mut()?.fields.iter_mut().find(|f| f.name == dim_fields::Name::Sides)
    }

    /// Plus and minus step a polygon's sides, false when the character belongs to a radius being typed.
    pub fn step_sides(&mut self, ch: Option<&str>) -> bool {
        let by = match ch {
            Some("+") => 1,
            Some("-") => -1,
            _ => return false,
        };
        let Some(d) = &self.dims_in else { return false };
        if d.fields[d.focus].name == dim_fields::Name::Radius && d.fields[d.focus].text.is_some() {
            return false;
        }
        let Some(f) = self.sides_field() else { return false };
        (f.text, f.value) = (None, None);
        let sides = self.polygon_sides.saturating_add_signed(by);
        self.polygon_sides = sides.clamp(*dim_fields::SIDES.start(), *dim_fields::SIDES.end());
        self.show_sides();
        if let Some(d) = &mut self.dims_in {
            d.problem = None;
        }
        true
    }

    fn polygon_to(&self, a: DVec2, b: DVec2) -> Value {
        let d = b - a;
        json!({"type": "polygon", "x": a.x, "y": a.y, "radius": d.length(), "sides": self.polygon_sides, "angle": d.y.atan2(d.x).to_degrees()})
    }

    /// Where the shape in flight ends once its locked size fields are taken, None while none is locked.
    pub fn dims_end(&self) -> Option<DVec2> {
        let d = self.dims_in.as_ref().filter(|d| d.touched())?;
        let c = self.cursor.as_ref()?.p;
        Some(dim_fields::end(self.tool, &d.pts, c, |n| d.held(n)))
    }

    /// The ids a new shape must not take, those of patterns and of the shapes they name among them, since a pattern
    /// copies whatever carries its source's id.
    fn taken(&self) -> Vec<&str> {
        let open = self.pattern.iter().map(|q| &q.pat);
        let named = self.patterns.iter().chain(open).flat_map(|p| {
            let sources = p.get("sources").and_then(Value::as_array).into_iter().flatten();
            sources.chain(p.get("id")).filter_map(Value::as_str)
        });
        ids(&self.entities).into_iter().chain(ids(&self.constraints)).chain(named).collect()
    }

    fn add_entity(&mut self, prefix: &str, mut e: Value) -> String {
        let id = fresh_id(prefix, &self.taken());
        e["id"] = json!(id);
        if self.construction {
            e["construction"] = json!(true);
        }
        self.entities.push(e);
        id
    }

    fn relate(&mut self, id: &str, p: i64, at: &Snap) {
        if let Some(c) = point_relation(id, p, &at.r) {
            self.push_soft(c);
        }
    }

    /// Records a snap's soft relation under an id of its own, so its glyph keeps its key as others come and go.
    pub(super) fn push_soft(&mut self, mut c: Value) {
        c["id"] = json!(fresh_id("r", &self.taken()));
        c["soft"] = json!(true);
        self.constraints.push(c);
    }

    /// The shape the clicks so far and the cursor make, as document JSON without an id.
    pub fn preview(&self) -> Option<Value> {
        let a = self.clicks.first()?.p;
        if let Some(b) = self.dims_end() {
            if let Some(pv) = self.draw_preview(a, b) {
                return pv;
            }
            return Some(match self.tool {
                Tool::Line => json!({"type": "line", "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y}),
                Tool::Rectangle => {
                    let (c, s) = ((a + b) / 2.0, (b - a).abs());
                    json!({"type": "rectangle", "x": c.x, "y": c.y, "width": s.x, "height": s.y})
                }
                Tool::Arc => {
                    let e = self.clicks.get(1)?.p;
                    json!({"type": "arc", "x1": a.x, "y1": a.y, "x2": e.x, "y2": e.y, "mx": b.x, "my": b.y})
                }
                Tool::Polygon => self.polygon_to(a, b),
                _ => json!({"type": "circle", "x": a.x, "y": a.y, "radius": a.distance(b)}),
            });
        }
        let end = self.cursor.as_ref()?.p;
        if let Some(pv) = self.draw_preview(a, end) {
            return pv;
        }
        Some(match (self.tool, self.clicks.len()) {
            (Tool::Line, _) => {
                let b = self.line_axis(a, end, self.infer_step()).map_or(end, |(_, b)| b);
                json!({"type": "line", "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y})
            }
            (Tool::Rectangle, _) => {
                let (c, s) = ((a + end) / 2.0, (end - a).abs());
                json!({"type": "rectangle", "x": c.x, "y": c.y, "width": s.x, "height": s.y})
            }
            (Tool::Circle, _) => json!({"type": "circle", "x": a.x, "y": a.y, "radius": a.distance(end)}),
            (Tool::Polygon, _) => self.polygon_to(a, end),
            (Tool::Arc, 1) => json!({"type": "line", "x1": a.x, "y1": a.y, "x2": end.x, "y2": end.y}),
            (Tool::Arc, _) => {
                let b = self.clicks[1].p;
                json!({"type": "arc", "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y, "mx": end.x, "my": end.y})
            }
            _ => return None,
        })
    }

    /// A click with the current tool. What the click added, as an undo label, None while the shape is unfinished.
    #[cfg(test)]
    pub fn click(&mut self, raw: DVec2, px_per_mm: f64) -> Option<String> {
        self.click_with(raw, px_per_mm, false)
    }

    /// A click with Shift held or not, which in Select adds or removes the shape instead of picking it alone.
    pub fn click_with(&mut self, raw: DVec2, px_per_mm: f64, shift: bool) -> Option<String> {
        self.hover(raw, px_per_mm);
        let at = self.cursor.clone()?;
        self.point_box = None;
        if let Some(p) = self.dims_end() {
            return self.place_typed(p);
        }
        let r = self.click_at(at, raw, px_per_mm, shift);
        self.track_dims();
        r
    }

    fn click_at(&mut self, at: Snap, raw: DVec2, px_per_mm: f64, shift: bool) -> Option<String> {
        self.key_walk = Default::default();
        if point_entry::opens(self.tool) {
            self.last_point = Some(at.p);
        }
        if self.clicks.is_empty() {
            self.pin = None;
        }
        if self.tool.draws() && at.label == Some(snap::Name::Origin) {
            self.pin = Some(at.p);
        }
        if let Some(r) = self.draw_click(at.clone()) {
            return r;
        }
        match self.tool {
            Tool::Select => {
                self.select_at(raw, snap::PIXEL_TOL / px_per_mm, shift);
                None
            }
            Tool::Dimension => self.dim_click(raw, snap::PIXEL_TOL / px_per_mm * self.reach),
            Tool::Pattern(_) => self.pattern_click(raw, at.p, snap::PIXEL_TOL / px_per_mm),
            Tool::Project | Tool::Text => None,
            Tool::Constrain(kind) if picks::KINDS.contains(&kind) => {
                self.pick_click(kind, raw, snap::PIXEL_TOL / px_per_mm * self.reach)
            }
            Tool::Constrain(kind) => self.rule_click(kind, raw, snap::PIXEL_TOL / px_per_mm * self.reach),
            Tool::Trim
            | Tool::Offset
            | Tool::Extend
            | Tool::Break
            | Tool::Fillet
            | Tool::Chamfer
            | Tool::Mirror
            | Tool::Move
            | Tool::Copy
            | Tool::Rotate
            | Tool::Scale => {
                let tol = snap::PIXEL_TOL / px_per_mm;
                let hit = self.modify_hit(raw, tol);
                self.modify_click(raw, hit, tol)
            }
            _ if self.clicks.is_empty() => {
                self.chain_start = at.p;
                self.clicks.push(at);
                None
            }
            Tool::Line => {
                let a = self.clicks[0].clone();
                let step = if self.snap_grid { snap::grid_step(px_per_mm) } else { 0.0 };
                let (axis, b) = self
                    .line_axis(a.p, at.p, step)
                    .filter(|(_, b)| !self.exact || *b == at.p)
                    .map_or((None, at.p), |(k, b)| (Some(k), b));
                if a.p.distance(b) < draw::SMALLEST {
                    self.too_small();
                    return None;
                }
                let along = self.along.take().filter(|w| axis.is_none() && w.holds(a.p, b));
                let r = |v: f64| r3(v);
                let id = self.add_entity(
                    "line",
                    json!({"type": "line", "x1": r(a.p.x), "y1": r(a.p.y), "x2": r(b.x), "y2": r(b.y)}),
                );
                self.relate(&id, 0, &a);
                if at.r.is_some() && axis.is_none_or(|_| at.p == b) {
                    self.relate(&id, 1, &at);
                }
                if let Some(k) = axis {
                    self.push_soft(json!({"type": k, "line": id}));
                }
                if let Some(w) = along {
                    self.push_soft(w.constraint(&id));
                }
                let closes = self.closes_chain(b);
                self.clicks = if closes {
                    Vec::new()
                } else {
                    vec![Snap {
                        p: b,
                        kind: snap::Kind::Endpoint,
                        r: Some(snap::Ref::Point { entity: id.clone(), at: 1 }),
                        guides: Vec::new(),
                        label: None,
                    }]
                };
                self.finish(&id)
            }
            Tool::Rectangle => {
                let a = self.clicks[0].clone();
                let (c, s) = ((a.p + at.p) / 2.0, (at.p - a.p).abs());
                if s.x < draw::SMALLEST || s.y < draw::SMALLEST {
                    self.too_small();
                    return None;
                }
                self.clicks.clear();
                let id = self.add_entity(
                    "rect",
                    json!({"type": "rectangle", "x": r3(c.x), "y": r3(c.y), "width": r3(s.x), "height": r3(s.y)}),
                );
                let corner = |p: DVec2| -> i64 {
                    match (p.x > c.x, p.y > c.y) {
                        (false, false) => 0,
                        (true, false) => 1,
                        (true, true) => 2,
                        (false, true) => 3,
                    }
                };
                self.relate(&id, corner(a.p), &a);
                self.relate(&id, corner(at.p), &at);
                self.keep_typed(&id, a.p);
                self.finish(&id)
            }
            Tool::Circle | Tool::Polygon => {
                let a = self.clicks[0].clone();
                let rad = a.p.distance(at.p);
                if rad < draw::SMALLEST {
                    self.too_small();
                    return None;
                }
                if let Some(d) = self.dims_in.as_mut().filter(|d| d.sides_refused()) {
                    d.problem = Some(dim_fields::sides_range());
                    self.notice = d.problem.clone();
                    return None;
                }
                self.clicks.clear();
                let id = if self.tool == Tool::Circle {
                    let id = self.add_entity(
                        "circle",
                        json!({"type": "circle", "x": r3(a.p.x), "y": r3(a.p.y), "radius": r3(rad)}),
                    );
                    self.relate(&id, 0, &a);
                    self.keep_typed(&id, a.p);
                    id
                } else {
                    let d = at.p - a.p;
                    let e = json!({"type": "polygon", "x": r3(a.p.x), "y": r3(a.p.y), "radius": r3(rad), "sides": self.polygon_sides, "angle": r3(d.y.atan2(d.x).to_degrees())});
                    self.add_entity("polygon", e)
                };
                self.finish(&id)
            }
            Tool::Arc if self.clicks.len() == 1 => {
                if self.clicks[0].p.distance(at.p) >= draw::SMALLEST {
                    self.clicks.push(at);
                } else {
                    self.too_small();
                }
                None
            }
            Tool::Arc => {
                let (a, b) = (self.clicks[0].clone(), self.clicks[1].clone());
                if draw::circle3(a.p, b.p, at.p).is_none() {
                    self.notice = Some(t("sketch.keys.straight"));
                    return None;
                }
                self.clicks.clear();
                let r = r3;
                let e = json!({"type": "arc", "x1": r(a.p.x), "y1": r(a.p.y), "x2": r(b.p.x), "y2": r(b.p.y), "mx": r(at.p.x), "my": r(at.p.y)});
                let id = self.add_entity("arc", e);
                self.relate(&id, 0, &a);
                self.relate(&id, 1, &b);
                self.keep_typed(&id, a.p);
                self.finish(&id)
            }
            _ => None,
        }
    }

    fn too_small(&mut self) {
        self.notice = Some(t("sketch.keys.tooSmall"));
    }

    /// FC1 lockTypedDims: a size typed or Tab locked while drawing `id` from `from` stays on it as a dimension.
    pub(super) fn keep_typed(&mut self, id: &str, from: DVec2) {
        let Some(d) = self.dims_in.as_ref().filter(|d| d.pts.first() == Some(&from)) else { return };
        let edge = d.edge.map(|_| dim_fields::Name::Width);
        let locked: Vec<_> = edge.into_iter().chain(d.fields.iter().filter(|f| f.locked).map(|f| f.name)).collect();
        let radius = d.held(dim_fields::Name::Radius);
        let Some(e) = self.entities.iter().find(|e| e["id"] == id).cloned() else { return };
        let size = |k: &str| e[k].as_f64().unwrap_or_default();
        for name in locked {
            let dim_id = fresh_id("d", &self.taken());
            let c = match name {
                dim_fields::Name::Width => {
                    json!({"type": "distance", "id": dim_id, "line": format!("{id}~0"), "value": size("width")})
                }
                dim_fields::Name::Height => {
                    json!({"type": "distance", "id": dim_id, "line": format!("{id}~1"), "value": size("height")})
                }
                dim_fields::Name::Diameter => {
                    json!({"type": "diameter", "id": dim_id, "circle": id, "value": r3(size("radius") * 2.0)})
                }
                // The stored ends are rounded, so the arc through them can miss the typed radius by a micron.
                dim_fields::Name::Radius => {
                    let Some(r) = radius else { continue };
                    json!({"type": "radius", "id": dim_id, "e": id, "value": r3(r)})
                }
                _ => continue,
            };
            self.constraints.push(c);
        }
    }

    /// FC1 pinOriginPoint: the point of `id` drawn on the origin snap stays there.
    fn pin_origin(&mut self, id: &str) {
        let Some(o) = self.pin.take() else { return };
        if let Some((p, _)) = self.fix_points(id).into_iter().find(|(_, q)| q.distance(o) < 1e-3) {
            self.constraints.push(json!({"type": "fix", "e": id, "p": p}));
        }
    }

    /// The points of `id` a Fix can hold, also the ones the solver does not know: a rectangle's and a polygon's center
    /// and the ends of a slot.
    pub fn fix_points(&self, id: &str) -> Vec<(i64, DVec2)> {
        let Some(e) = self.entities.iter().find(|e| e["id"] == id) else { return Vec::new() };
        let mut out: Vec<_> =
            solve::resolve(std::slice::from_ref(e), &self.params).iter().flat_map(body_drag::refs).collect();
        let more: &[(i64, &str, &str)] = match e["type"].as_str() {
            Some("rectangle") => &[(fundacad_sketch::model::RECT_CENTER, "x", "y")],
            Some("polygon") => &[(0, "x", "y")],
            Some("slot") => &[(0, "x1", "y1"), (1, "x2", "y2")],
            _ => &[],
        };
        let at = |x: &str, y: &str| Some(DVec2::new(field(e, x, &self.params)?, field(e, y, &self.params)?));
        out.extend(more.iter().filter_map(|(p, x, y)| Some((*p, at(x, y)?))));
        out
    }

    fn finish(&mut self, id: &str) -> Option<String> {
        self.pin_origin(id);
        self.resolve(true);
        Some(tr!("step.label.add", step = dims::shape_name(&self.entities, id)))
    }

    /// The shape under `p` within `tol` mm, a rectangle side named `<rect>~<k>`.
    pub fn nearest(&self, p: DVec2, tol: f64) -> Option<String> {
        let seg = |a: DVec2, b: DVec2| {
            let d = b - a;
            let t = ((p - a).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
            (a + d * t).distance(p)
        };
        let poly = |pts: &[DVec2], closed: bool| {
            let n = pts.len();
            if n < 2 {
                return pts.first().map_or(f64::INFINITY, |q| q.distance(p));
            }
            (0..n - usize::from(!closed)).map(|i| seg(pts[i], pts[(i + 1) % n])).fold(f64::INFINITY, f64::min)
        };
        let mut best: Option<(String, f64)> = None;
        for e in &self.solved.entities {
            let (id, d) = match e {
                Entity::Rectangle { id, .. } => {
                    let pts = regions::outline(e).unwrap_or_default();
                    let (k, d) = (0..4)
                        .map(|k| (k, seg(pts[k], pts[(k + 1) % 4])))
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .unwrap_or((0, f64::INFINITY));
                    (format!("{id}~{k}"), d)
                }
                Entity::Circle { id, x, y, radius } => (id.clone(), (DVec2::new(*x, *y).distance(p) - radius).abs()),
                _ => match regions::path(e).or_else(|| curves::pick_path(e)) {
                    Some(pts) => (e.id().to_string(), poly(&pts, false)),
                    None => continue,
                },
            };
            if d <= tol && best.as_ref().is_none_or(|(_, b)| d < *b) {
                best = Some((id, d));
            }
        }
        for (id, pts) in self.polygons() {
            let d = poly(&pts, true);
            if d <= tol && best.as_ref().is_none_or(|(_, b)| d < *b) {
                best = Some((id, d));
            }
        }
        best.map(|(id, _)| id)
    }

    /// Adds the dimension the Dimension tool puts on a shape: a length, a diameter or an arc radius.
    pub fn dimension(&mut self, id: &str) -> Option<String> {
        let base = id.split('~').next().unwrap_or(id);
        let e = self.solved.entities.iter().find(|e| e.id() == base)?.clone();
        let dim_id = fresh_id("d", &self.taken());
        let mut c = match &e {
            Entity::Circle { .. } | Entity::Arc { .. } if self.dim_round.is_some() => {
                let r = e.as_round()?.1;
                match self.dim_round {
                    Some("radius") => json!({"type": "radius", "id": dim_id, "e": id, "value": r3(r)}),
                    _ => json!({"type": "diameter", "id": dim_id, "circle": id, "value": r3(r * 2.0)}),
                }
            }
            Entity::Circle { radius, .. } => {
                json!({"type": "diameter", "id": dim_id, "circle": id, "value": r3(radius * 2.0)})
            }
            Entity::Arc { .. } => json!({"type": "radius", "id": dim_id, "e": id, "value": r3(e.as_round()?.1)}),
            Entity::Rectangle { width, height, .. } => {
                let k: usize = id.split('~').nth(1)?.parse().ok()?;
                json!({"type": "distance", "id": dim_id, "line": id, "value": r3(if k % 2 == 0 { *width } else { *height })})
            }
            Entity::Line { x1, y1, x2, y2, .. } => {
                json!({"type": "distance", "id": dim_id, "line": id, "value": r3((x2 - x1).hypot(y2 - y1))})
            }
            _ => return None,
        };
        let key = c.get("line").or(c.get("circle")).or(c.get("e")).cloned();
        let ty = c["type"].clone();
        let same = |o: &Value| o["type"] == ty && o.get("line").or(o.get("circle")).or(o.get("e")).cloned() == key;
        if let Some(i) = self.constraints.iter().position(same) {
            self.dim_round = None;
            self.ask_same(i);
            return None;
        }
        if self.reference {
            c["driven"] = json!(true);
        }
        self.constraints.push(c);
        self.ask_new();
        self.dim_round = None;
        self.resolve(true);
        Some(tr!("sketch.step.dimension", name = dims::shape_name(&self.entities, base)))
    }

    pub fn dims(&self, gap: f64) -> Vec<dims::Dim> {
        dims::dims(&self.entities, &self.constraints, &self.solved.entities, &self.params, gap)
    }

    /// Sets the number at `key` (a `Dim::key`) and solves with drawn axes held. Refused when the sketch cannot take it.
    pub fn set_dim(&mut self, key: &str, value: f64) -> Result<String, String> {
        let turns = key.starts_with("entities.") && key.ends_with(".angle");
        let id = key.strip_prefix("constraints.").and_then(|k| k.strip_suffix(".value"));
        // These two run from the first point to the second, below zero is the other way.
        let signed = id.is_some_and(|id| {
            self.constraints.iter().any(|c| c["id"] == id && (c["type"] == "hDistance" || c["type"] == "vDistance"))
        });
        if !value.is_finite() || (value <= 0.0 && !turns && !signed) {
            return Err(tr!("sketch.problem.notSize", value = value));
        }
        let mut parts = key.splitn(3, '.');
        let (Some(list), Some(id), Some(field)) = (parts.next(), parts.next(), parts.next()) else {
            return Err(format!("no dimension {key}"));
        };
        let (mut es, mut cs) = (self.entities.clone(), self.constraints.clone());
        let target = if list == "entities" { &mut es } else { &mut cs };
        let item = target
            .iter_mut()
            .find(|e| e.get("id").and_then(Value::as_str) == Some(id))
            .ok_or_else(|| format!("no {id}"))?;
        let stored = if field == "diameter" && list == "entities" { "radius" } else { field };
        if let Some(name) = item.get(stored).and_then(Value::as_str) {
            return Err(tr!("sketch.problem.boundParameter", name = name));
        }
        match field {
            "diameter" if list == "entities" => item["radius"] = json!(value / 2.0),
            "length" if list == "entities" => {
                if let Some(name) = ["x1", "y1", "x2", "y2"].iter().find_map(|k| item.get(*k).and_then(Value::as_str)) {
                    return Err(tr!("sketch.problem.boundParameter", name = name));
                }
                let end = |k: [&str; 2]| Some(DVec2::new(item.get(k[0])?.as_f64()?, item.get(k[1])?.as_f64()?));
                let slot = (item.get("type").and_then(Value::as_str) == Some("slot"))
                    .then(|| end(["x1", "y1"]).zip(end(["x2", "y2"])))
                    .flatten();
                let (a, b) =
                    slot.or_else(|| dims::span_of(&self.solved.entities, id)).ok_or_else(|| format!("no line {id}"))?;
                let along = (b - a).try_normalize().unwrap_or(DVec2::X) * value;
                // The solver leaves a slot alone, so its fixed second end has to stay here.
                let fixed = |p: i64| self.constraints.iter().any(|c| c["type"] == "fix" && c["e"] == id && c["p"] == p);
                let (a, b) = if slot.is_some() && fixed(1) && !fixed(0) { (b - along, b) } else { (a, a + along) };
                (item["x1"], item["y1"], item["x2"], item["y2"]) = (json!(a.x), json!(a.y), json!(b.x), json!(b.y));
            }
            _ => item[field] = json!(value),
        }
        let anchor = self.dims(0.0).into_iter().find(|d| d.key == key).map(|d| d.from);
        let (out, mut solved) = solve::solve(&es, &cs, &self.params, How::Typed(anchor), true);
        if !solved.ok || !solved.conflicts.is_empty() {
            return Err(t("sketch.problem.conflicts"));
        }
        let slot = es.iter().any(|e| {
            e.get("id").and_then(Value::as_str) == Some(id) && e.get("type").and_then(Value::as_str) == Some("slot")
        });
        if field == "length"
            && !slot
            && dims::span_of(&solved.entities, id).is_none_or(|(a, b)| (a.distance(b) - value).abs() > 1e-6)
        {
            return Err(t("sketch.problem.conflicts"));
        }
        self.entities = out;
        self.constraints = cs;
        self.let_go(&mut solved);
        self.solved = solved;
        Ok(tr!(
            "sketch.step.set",
            what = self.dims(0.0).iter().find(|d| d.key == key).map_or(key.to_string(), |d| d.label.clone())
        ))
    }

    /// Construction on the selected shapes, else for the next shapes drawn. As FundaCAD 1's toggleConstruction, a
    /// selection holding any normal shape goes to construction and an all construction one back to normal.
    pub fn toggle_construction(&mut self) -> Option<String> {
        let ids = self.selected_bases();
        if ids.is_empty() {
            self.construction = !self.construction;
            return None;
        }
        let on = !ids.iter().all(|id| self.is_construction(id));
        for e in self
            .entities
            .iter_mut()
            .filter(|e| e.get("id").and_then(Value::as_str).is_some_and(|id| ids.iter().any(|i| i == id)))
        {
            if on {
                e["construction"] = json!(true);
            } else if let Some(o) = e.as_object_mut() {
                o.remove("construction");
            }
        }
        Some(tr!("sketch.step.construction", on = if on { "yes" } else { "no" }, name = self.names_of(&ids)))
    }

    /// One shape's name, or how many shapes there are.
    fn names_of(&self, ids: &[String]) -> String {
        match ids {
            [one] => dims::shape_name(&self.entities, one),
            _ => tr!("selection.count.item", n = ids.len()),
        }
    }

    /// Horizontal or vertical on the selected line.
    pub fn constrain(&mut self, kind: &str) -> Option<String> {
        let line = self.single()?;
        if !matches!(self.solved.entities.iter().find(|e| e.id() == line), Some(Entity::Line { .. })) {
            return None;
        }
        self.constraints.push(json!({"type": kind, "line": line}));
        self.resolve(true);
        Some(tr!("sketch.step.align", kind = kind, name = dims::shape_name(&self.entities, &line)))
    }

    /// Deletes one constraint, as the palette's Relations list does.
    pub fn delete_constraint(&mut self, i: usize) -> Option<String> {
        if i >= self.constraints.len() {
            return None;
        }
        let rows = relations::constraint_rows(
            &self.entities,
            &self.constraints[i..=i],
            &Default::default(),
            &Default::default(),
        );
        self.constraints.remove(i);
        self.resolve(false);
        Some(tr!("step.label.delete", n = 1, step = rows[0].name.clone()))
    }

    /// The Delete key: a picked pole goes before the shapes, and a refused pole delete deletes nothing.
    pub fn delete_selected(&mut self) -> Option<String> {
        if self.pattern.is_none() && self.tool == Tool::Select && self.selected_pole().is_some() {
            return self.delete_pole();
        }
        self.delete_shapes()
    }

    /// Deletes the selected shapes and every constraint naming them.
    pub fn delete_shapes(&mut self) -> Option<String> {
        if self.pattern.is_some() {
            return self.pattern_delete();
        }
        let ids = self.selected_bases();
        self.select_only(Vec::new());
        let label = match ids.as_slice() {
            [] => return None,
            [one] => tr!("step.label.delete", n = 1, step = dims::shape_name(&self.entities, one)),
            _ => tr!("sketch.menu.delete", n = ids.len()),
        };
        self.entities.retain(|e| !e.get("id").and_then(Value::as_str).is_some_and(|id| ids.iter().any(|i| i == id)));
        for id in &ids {
            self.drop_constraints_on(id);
        }
        self.pattern_sources_became(&ids, &[]);
        self.resolve(false);
        Some(label)
    }

    /// The patterns copying the shapes `ids` copy `pieces` in their place, and one left with nothing to copy goes too.
    fn pattern_sources_became(&mut self, ids: &[String], pieces: &[String]) {
        let before = self.patterns.len();
        self.patterns.retain_mut(|p| {
            let Some(sources) = p.get_mut("sources").and_then(Value::as_array_mut) else { return true };
            let ours = |s: &Value| ids.iter().any(|id| s == id);
            let Some(at) = sources.iter().position(ours) else { return true };
            sources.retain(|s| !ours(s));
            sources.splice(at..at, pieces.iter().map(|p| json!(p)));
            !sources.is_empty()
        });
        let gone = before - self.patterns.len();
        if gone > 0 {
            self.notice = Some(tr!("sketch.mode.patternsRemoved", n = gone));
        }
    }

    /// Drops every constraint naming the shape `base` or one of its sides.
    fn drop_constraints_on(&mut self, base: &str) {
        let names = |c: &Value| {
            c.as_object().is_some_and(|o| {
                o.iter()
                    .filter(|(k, _)| *k != "id" && *k != "type")
                    .any(|(_, v)| v.as_str().is_some_and(|s| s.split('~').next() == Some(base)))
                    || o.get("pairs").and_then(Value::as_array).is_some_and(|ps| {
                        ps.iter()
                            .flat_map(|p| [&p["src"], &p["cpy"]])
                            .any(|s| s.as_str().is_some_and(|s| s.split('~').next() == Some(base)))
                    })
            })
        };
        self.constraints.retain(|c| !names(c));
    }

    /// Grabs the point nearest `p` within `tol` mm for a drag.
    pub fn drag_start(&mut self, p: DVec2, tol: f64) -> bool {
        let best =
            self.solved.entities.iter().flat_map(grab_points).min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
        let Some(from) = best.filter(|q| q.distance(p) <= tol) else { return false };
        let still: Vec<Entity> = (self.solved.entities.iter())
            .filter(|e| !grab_points(e).iter().any(|q| q.distance(from) <= 1e-9))
            .cloned()
            .collect();
        let mut anchors = snap::candidates(&still, &self.plane);
        anchors.extend_from_slice(&self.face_anchors);
        let (entities, constraints) = (self.entities.clone(), self.constraints.clone());
        let axis = self.axis_end_at(from);
        let (moved, told, body, tap) = (false, false, None, None);
        self.drag = Some(Drag { entities, constraints, from, moved, told, anchors, body, axis, tap });
        true
    }

    /// The press at `p` that grabbed a point also selects, once it lifts without having moved. A selected spline stays
    /// selected, its handles go with it.
    pub fn drag_taps(&mut self, p: DVec2, tol: f64, shift: bool) {
        let handle = self.pole.is_some()
            || self.point_pick(p, tol).is_some_and(|(id, _)| {
                self.is_selected(&id)
                    && matches!(self.solved_entity_of(&id), Some(Entity::Spline { .. } | Entity::Bspline { .. }))
            });
        if let Some(d) = self.drag.as_mut().filter(|_| !handle) {
            d.tap = Some((p, tol, shift));
        }
    }

    /// The unselected spline whose inner fit point the drag just grabbed. Its handles show only once it is selected.
    pub fn grabbed_spline(&self) -> Option<String> {
        let from = self.drag.as_ref()?.from;
        let inner = |e: &Entity| {
            matches!(e, Entity::Spline { .. })
                && e.dim_ref_points().iter().all(|(_, q)| DVec2::new(q.x, q.y).distance(from) > 1e-9)
                && grab_points(e).iter().any(|q| q.distance(from) <= 1e-9)
        };
        self.solved.entities.iter().find(|e| inner(e) && !self.is_selected(e.id())).map(|e| e.id().to_string())
    }

    /// A Select drag to `raw`, pulled onto an anchor it is near unless `free` (Ctrl held).
    pub fn drag_snapped(&mut self, raw: DVec2, px_per_mm: f64, free: bool) {
        let Some(d) = &mut self.drag else { return };
        if d.tap.is_some_and(|(p, ..)| p.distance(raw) * px_per_mm < DRAG_PX) {
            return;
        }
        d.tap = None;
        if d.body.is_some() {
            return self.body_to(raw, px_per_mm);
        }
        let s = (!free).then(|| snap::drag_snap(raw, &d.anchors, px_per_mm)).flatten();
        let to = s.as_ref().map_or(raw, |s| s.p);
        self.cursor = Some(s.unwrap_or_else(|| Snap::free(raw)));
        self.drag_to(to);
    }

    /// Solves the sketch with the grabbed point at `p`, live.
    pub fn drag_to(&mut self, p: DVec2) {
        let Some(d) = &mut self.drag else { return };
        if let Some((id, k)) = d.axis.clone() {
            return self.drag_axis(&id, k, p);
        }
        d.moved = true;
        let how = How::Drag(d.from, p, self.pick_tol);
        let (out, mut solved) = solve::solve(&d.entities, &self.constraints, &self.params, how, false);
        if let (Some(why), false) = (solved.refused, d.told) {
            d.told = true;
            self.notice = Some(match why {
                DragRefused::Fix => t("sketch.mode.pointFixed"),
                DragRefused::Projected => t("sketch.projectedFixed"),
            });
        }
        if solved.ok {
            self.entities = out;
            self.let_go(&mut solved);
            let freedom = self.solved.freedom.take();
            self.solved = Solved { freedom, ..solved };
        }
    }

    /// The pointer holds a point, a label or a handle, and an undo under it would step the wrong change.
    pub fn held(&self) -> bool {
        self.drag.is_some()
            || self.label_drag.is_some()
            || self.gizmo.is_some()
            || self.pattern.as_ref().is_some_and(|q| q.grip.is_some() || q.centre_drag)
    }

    /// Ends a drag, the undo label when it moved anything.
    pub fn drag_end(&mut self) -> Option<String> {
        let d = self.drag.take()?;
        if !d.moved {
            if let Some((p, tol, shift)) = d.tap {
                self.select_at(p, tol, shift);
            }
            return None;
        }
        self.resolve(false);
        let label = if d.body.is_some() { "tool.move" } else { "sketch.step.drag" };
        (d.entities != self.entities || d.constraints != self.constraints).then(|| t(label))
    }
}

/// The points of `e` a drag can take. A spline's inner fit points carry no reference index, constraints name only its ends.
fn grab_points(e: &Entity) -> Vec<DVec2> {
    match e {
        Entity::Spline { points, .. } => points.iter().map(|q| DVec2::new(q.x, q.y)).collect(),
        Entity::Ellipse { x, y, .. } => {
            let ends = oval::Oval::of(e).map(|o| o.quadrants());
            ends.into_iter().flatten().chain([DVec2::new(*x, *y)]).collect()
        }
        _ => e.dim_ref_points().into_iter().map(|(_, q)| DVec2::new(q.x, q.y)).collect(),
    }
}

/// Dimensions without an id get one, so the inspector and the labels can name them.
fn with_ids(mut cs: Vec<Value>) -> Vec<Value> {
    let mut taken: Vec<String> =
        cs.iter().filter_map(|c| c.get("id").and_then(Value::as_str).map(String::from)).collect();
    for c in cs.iter_mut().filter(|c| (c.get("value").is_some() || solve::is_soft(c)) && c.get("id").is_none()) {
        let refs: Vec<&str> = taken.iter().map(String::as_str).collect();
        let id = fresh_id(if solve::is_soft(c) { "r" } else { "d" }, &refs);
        c["id"] = json!(id);
        taken.push(id);
    }
    cs
}

/// A new extrude of the sketch, every closed area, `distance` mm. Its id.
/// `regions` are world points, one inside each area to extrude, as FC1 wrote them.
pub fn add_extrude(
    doc: &mut Map<String, Value>,
    sketch: &str,
    distance: f64,
    regions: &[[f64; 3]],
) -> Result<String, String> {
    let mut f = json!({"type": "extrude", "sketch": sketch, "distance": distance, "operation": "new"});
    if !regions.is_empty() {
        f["regions"] = json!(regions);
    }
    add_feature(doc, "extrude", f)
}

/// A new full revolve of the sketch about `axis` (an `{origin, dir}` line in world mm). Its id.
pub fn add_revolve(
    doc: &mut Map<String, Value>,
    sketch: &str,
    axis: Value,
    regions: &[[f64; 3]],
) -> Result<String, String> {
    let mut f = json!({"type": "revolve", "sketch": sketch, "axis": axis, "angle": 360, "operation": "new"});
    if !regions.is_empty() {
        f["regions"] = json!(regions);
    }
    add_feature(doc, "revolve", f)
}

fn add_feature(doc: &mut Map<String, Value>, ty: &str, mut f: Value) -> Result<String, String> {
    let id = fresh_id(ty, &crate::tools::taken_ids(doc));
    let fs = doc.entry("features").or_insert_with(|| json!([])).as_array_mut().ok_or("features is not a list")?;
    let n = fs.iter().filter(|f| f.get("type").and_then(Value::as_str) == Some(ty)).count() + 1;
    let mut word = ty.to_string();
    word[..1].make_ascii_uppercase();
    f["id"] = json!(id);
    f["name"] = json!(format!("{word} {n}"));
    crate::tools::insert(doc, f)?;
    Ok(id)
}

#[cfg(test)]
mod annot_tests;
#[cfg(test)]
mod dim_fields_tests;
#[cfg(test)]
mod dim_keep_tests;
#[cfg(test)]
mod dims_tests;
#[cfg(test)]
mod glyphs_tests;
#[cfg(test)]
mod grid_tests;
#[cfg(test)]
mod heads_tests;
#[cfg(test)]
mod infer_along_tests;
#[cfg(test)]
mod infer_line_tests;
#[cfg(test)]
mod key_cursor_tests;
#[cfg(test)]
mod palette_tests;
#[cfg(test)]
mod place_tests;
#[cfg(test)]
mod point_entry_tests;
#[cfg(test)]
mod relations_tests;
#[cfg(test)]
mod snap_tests;
#[cfg(test)]
mod soft_tests;
#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
