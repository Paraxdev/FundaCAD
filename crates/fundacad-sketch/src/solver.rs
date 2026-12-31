//! The solver model and one planegcs solve, FundaCAD 1's `src/sketch/solver.ts` with the wasm GcsWrapper folded in.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::ffi;

#[derive(Debug, Clone, PartialEq)]
pub struct SPoint {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub fixed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SLine {
    pub id: String,
    pub p1: String,
    pub p2: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SCircle {
    pub id: String,
    pub center: String,
    pub radius: f64,
}

/// `start` to `end` counterclockwise. Arc rules keep the end points on the circle at the sweep angles, so lines can
/// share them.
#[derive(Debug, Clone, PartialEq)]
pub struct SArc {
    pub id: String,
    pub center: String,
    pub start: String,
    pub end: String,
    pub radius: f64,
    pub start_angle: f64,
    pub end_angle: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// A round operand names a circle or an arc, planegcs's Arc derives from Circle.
#[derive(Debug, Clone, PartialEq)]
pub enum SConstraint {
    Coincident {
        a: String,
        b: String,
    },
    Horizontal {
        line: String,
    },
    Vertical {
        line: String,
    },
    Parallel {
        l1: String,
        l2: String,
    },
    Perpendicular {
        l1: String,
        l2: String,
    },
    Equal {
        l1: String,
        l2: String,
    },
    Distance {
        a: String,
        b: String,
        value: f64,
    },
    /// `b.axis - a.axis = value`, signed.
    AxisDistance {
        a: String,
        b: String,
        axis: Axis,
        value: f64,
    },
    P2lDistance {
        p: String,
        line: String,
        value: f64,
    },
    Diameter {
        circle: String,
        value: f64,
    },
    TangentLC {
        line: String,
        circle: String,
    },
    TangentLA {
        line: String,
        arc: String,
    },
    TangentCC {
        c1: String,
        c2: String,
    },
    TangentCA {
        circle: String,
        arc: String,
    },
    TangentAA {
        a1: String,
        a2: String,
    },
    /// Radians.
    AngleLL {
        l1: String,
        l2: String,
        value: f64,
    },
    CircleRadius {
        circle: String,
        value: f64,
    },
    ArcRadius {
        arc: String,
        value: f64,
    },
    EqualRadiusCC {
        c1: String,
        c2: String,
    },
    EqualRadiusCA {
        circle: String,
        arc: String,
    },
    EqualRadiusAA {
        a1: String,
        a2: String,
    },
    PointOnLine {
        p: String,
        line: String,
    },
    PointOnPerpBisector {
        p: String,
        line: String,
    },
    PointOnCircle {
        p: String,
        circle: String,
    },
    PointOnArc {
        p: String,
        arc: String,
    },
    Symmetric {
        a: String,
        b: String,
        line: String,
    },
    RimGap {
        round1: String,
        round2: String,
        value: f64,
    },
    RimLine {
        round: String,
        line: String,
        value: f64,
    },
    RimPoint {
        p: String,
        round: String,
        value: f64,
    },
    /// `outer.radius - inner.radius = value`, signed. c2cdistance's nested branch is unsigned and converges to an
    /// inverted annulus, so wall thickness must use this.
    RadiusDifference {
        inner: String,
        outer: String,
        value: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constraint {
    pub id: String,
    pub c: SConstraint,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Drag {
    pub point: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SolveInput {
    pub points: Vec<SPoint>,
    pub lines: Vec<SLine>,
    pub circles: Vec<SCircle>,
    pub arcs: Vec<SArc>,
    pub constraints: Vec<Constraint>,
    pub drag: Option<Drag>,
    /// Also find what can still move, `free_points` and `free_radii` of the result.
    pub freedom: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SolveResult {
    pub points: HashMap<String, (f64, f64)>,
    /// Solved radii.
    pub circles: HashMap<String, f64>,
    /// Solved radii, the angles follow from the points.
    pub arcs: HashMap<String, f64>,
    pub dof: i32,
    pub ok: bool,
    /// Constraints that cannot all hold, the sketch is inconsistent.
    pub conflicts: Vec<String>,
    /// Constraints removable without changing the DOF, the sketch is over defined.
    pub redundant: Vec<String>,
    pub partially_redundant: Vec<String>,
    /// Points that can still move in x, in y.
    pub free_points: HashMap<String, (bool, bool)>,
    pub free_radii: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolveError {
    UnknownPrimitive(String),
    Duplicate(String),
    Rejected(String),
    Native,
}

impl std::fmt::Display for SolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SolveError::UnknownPrimitive(id) => write!(f, "sketch object {id} not found"),
            SolveError::Duplicate(id) => write!(f, "object with id {id} already exists"),
            SolveError::Rejected(id) => write!(f, "planegcs rejected constraint {id}"),
            SolveError::Native => write!(f, "planegcs failed"),
        }
    }
}

impl std::error::Error for SolveError {}

// Op codes of crates/fundacad-sketch/cpp/gcs_shim.cpp.
mod op {
    pub const P2P_COINCIDENT: i32 = 0;
    pub const HORIZONTAL_L: i32 = 1;
    pub const VERTICAL_L: i32 = 2;
    pub const PARALLEL: i32 = 3;
    pub const PERPENDICULAR_LL: i32 = 4;
    pub const EQUAL_LENGTH: i32 = 5;
    pub const P2P_DISTANCE: i32 = 6;
    pub const DIFFERENCE: i32 = 7;
    pub const P2L_DISTANCE: i32 = 8;
    pub const CIRCLE_DIAMETER: i32 = 9;
    pub const CIRCLE_RADIUS: i32 = 10;
    pub const ARC_RADIUS: i32 = 11;
    pub const TANGENT_LC: i32 = 12;
    pub const TANGENT_LA: i32 = 13;
    pub const TANGENT_CC: i32 = 14;
    pub const TANGENT_CA: i32 = 15;
    pub const TANGENT_AA: i32 = 16;
    pub const L2L_ANGLE_LL: i32 = 17;
    pub const EQUAL_RADIUS_CC: i32 = 18;
    pub const EQUAL_RADIUS_CA: i32 = 19;
    pub const EQUAL_RADIUS_AA: i32 = 20;
    pub const POINT_ON_LINE: i32 = 21;
    pub const POINT_ON_PERP_BISECTOR: i32 = 22;
    pub const POINT_ON_CIRCLE: i32 = 23;
    pub const POINT_ON_ARC: i32 = 24;
    pub const P2P_SYMMETRIC_PPL: i32 = 25;
    pub const C2C_DISTANCE: i32 = 26;
    pub const C2L_DISTANCE: i32 = 27;
    pub const P2C_DISTANCE: i32 = 28;
    pub const ARC_RULES: i32 = 29;
}

const DOG_LEG: i32 = 2;
const SUCCESS: i32 = 0;

#[derive(Clone, Copy)]
enum Geo {
    Point(usize),
    Line(usize, usize),
    Circle(usize, usize),
    Arc { center: usize, start: usize, end: usize, params: usize },
}

struct PendingConstraint {
    op: i32,
    idx: Vec<i32>,
    flags: i32,
    tag: i32,
}

/// Builds the parameter vector in the order the wasm wrapper pushed it, then hands it to planegcs in one piece.
#[derive(Default)]
struct Builder {
    values: Vec<f64>,
    fixed: Vec<u8>,
    geo: HashMap<String, Geo>,
    /// Primitive ids in push order, a constraint's tag is its 1-based position here.
    ids: Vec<String>,
    seen: HashSet<String>,
    pending: Vec<PendingConstraint>,
}

impl Builder {
    fn push_param(&mut self, value: f64, fixed: bool) -> usize {
        self.values.push(value);
        self.fixed.push(u8::from(fixed));
        self.values.len() - 1
    }

    fn register(&mut self, id: &str, g: Option<Geo>) -> Result<(), SolveError> {
        if !self.seen.insert(id.to_string()) {
            return Err(SolveError::Duplicate(id.to_string()));
        }
        if let Some(g) = g {
            self.geo.insert(id.to_string(), g);
        }
        self.ids.push(id.to_string());
        Ok(())
    }

    fn point(&mut self, p: &SPoint) -> Result<(), SolveError> {
        let x = self.push_param(p.x, p.fixed);
        self.push_param(p.y, p.fixed);
        self.register(&p.id, Some(Geo::Point(x)))
    }

    fn point_at(&self, id: &str) -> Result<usize, SolveError> {
        match self.geo.get(id) {
            Some(Geo::Point(i)) => Ok(*i),
            _ => Err(SolveError::UnknownPrimitive(id.to_string())),
        }
    }

    fn geo(&self, id: &str) -> Result<Geo, SolveError> {
        self.geo.get(id).copied().ok_or_else(|| SolveError::UnknownPrimitive(id.to_string()))
    }

    fn pt(idx: &mut Vec<i32>, p: usize) {
        idx.push(p as i32);
        idx.push(p as i32 + 1);
    }

    fn line_idx(&self, id: &str, idx: &mut Vec<i32>) -> Result<(), SolveError> {
        match self.geo(id)? {
            Geo::Line(a, b) => {
                Self::pt(idx, a);
                Self::pt(idx, b);
                Ok(())
            }
            _ => Err(SolveError::UnknownPrimitive(id.to_string())),
        }
    }

    fn circle_idx(&self, id: &str, idx: &mut Vec<i32>) -> Result<(), SolveError> {
        match self.geo(id)? {
            Geo::Circle(c, r) => {
                Self::pt(idx, c);
                idx.push(r as i32);
                Ok(())
            }
            _ => Err(SolveError::UnknownPrimitive(id.to_string())),
        }
    }

    fn arc_idx(&self, id: &str, idx: &mut Vec<i32>) -> Result<(), SolveError> {
        match self.geo(id)? {
            Geo::Arc { center, start, end, params } => {
                Self::pt(idx, center);
                Self::pt(idx, start);
                Self::pt(idx, end);
                idx.extend([params as i32, params as i32 + 1, params as i32 + 2]);
                Ok(())
            }
            _ => Err(SolveError::UnknownPrimitive(id.to_string())),
        }
    }

    /// Returns whether the round is an arc.
    fn round_idx(&self, id: &str, idx: &mut Vec<i32>) -> Result<bool, SolveError> {
        match self.geo(id)? {
            Geo::Circle(..) => self.circle_idx(id, idx).map(|_| false),
            Geo::Arc { .. } => self.arc_idx(id, idx).map(|_| true),
            _ => Err(SolveError::UnknownPrimitive(id.to_string())),
        }
    }

    fn radius_param(&self, id: &str) -> Result<usize, SolveError> {
        match self.geo(id)? {
            Geo::Circle(_, r) => Ok(r),
            Geo::Arc { params, .. } => Ok(params + 2),
            _ => Err(SolveError::UnknownPrimitive(id.to_string())),
        }
    }

    fn constraint(&mut self, id: &str, c: &SConstraint, temporary: bool) -> Result<(), SolveError> {
        let tag = if temporary { -1 } else { self.ids.len() as i32 + 1 };
        let mut idx = Vec::new();
        let mut flags = 0;
        // A driving constraint's numbers become fixed parameters, pushed in the order its operands are read.
        let op = match c {
            SConstraint::Coincident { a, b } => {
                Self::pt(&mut idx, self.point_at(a)?);
                Self::pt(&mut idx, self.point_at(b)?);
                op::P2P_COINCIDENT
            }
            SConstraint::Horizontal { line } => {
                self.line_idx(line, &mut idx)?;
                op::HORIZONTAL_L
            }
            SConstraint::Vertical { line } => {
                self.line_idx(line, &mut idx)?;
                op::VERTICAL_L
            }
            SConstraint::Parallel { l1, l2 } => {
                self.line_idx(l1, &mut idx)?;
                self.line_idx(l2, &mut idx)?;
                op::PARALLEL
            }
            SConstraint::Perpendicular { l1, l2 } => {
                self.line_idx(l1, &mut idx)?;
                self.line_idx(l2, &mut idx)?;
                op::PERPENDICULAR_LL
            }
            SConstraint::Equal { l1, l2 } => {
                self.line_idx(l1, &mut idx)?;
                self.line_idx(l2, &mut idx)?;
                op::EQUAL_LENGTH
            }
            SConstraint::Distance { a, b, value } => {
                Self::pt(&mut idx, self.point_at(a)?);
                Self::pt(&mut idx, self.point_at(b)?);
                idx.push(self.push_param(*value, true) as i32);
                op::P2P_DISTANCE
            }
            SConstraint::AxisDistance { a, b, axis, value } => {
                let off = usize::from(*axis == Axis::Y);
                idx.push((self.point_at(a)? + off) as i32);
                idx.push((self.point_at(b)? + off) as i32);
                idx.push(self.push_param(*value, true) as i32);
                op::DIFFERENCE
            }
            SConstraint::P2lDistance { p, line, value } => {
                Self::pt(&mut idx, self.point_at(p)?);
                self.line_idx(line, &mut idx)?;
                idx.push(self.push_param(*value, true) as i32);
                op::P2L_DISTANCE
            }
            SConstraint::Diameter { circle, value } => {
                self.circle_idx(circle, &mut idx)?;
                idx.push(self.push_param(*value, true) as i32);
                op::CIRCLE_DIAMETER
            }
            SConstraint::TangentLC { line, circle } => {
                self.line_idx(line, &mut idx)?;
                self.circle_idx(circle, &mut idx)?;
                op::TANGENT_LC
            }
            SConstraint::TangentLA { line, arc } => {
                self.line_idx(line, &mut idx)?;
                self.arc_idx(arc, &mut idx)?;
                op::TANGENT_LA
            }
            SConstraint::TangentCC { c1, c2 } => {
                self.circle_idx(c1, &mut idx)?;
                self.circle_idx(c2, &mut idx)?;
                op::TANGENT_CC
            }
            SConstraint::TangentCA { circle, arc } => {
                self.circle_idx(circle, &mut idx)?;
                self.arc_idx(arc, &mut idx)?;
                op::TANGENT_CA
            }
            SConstraint::TangentAA { a1, a2 } => {
                self.arc_idx(a1, &mut idx)?;
                self.arc_idx(a2, &mut idx)?;
                op::TANGENT_AA
            }
            SConstraint::AngleLL { l1, l2, value } => {
                self.line_idx(l1, &mut idx)?;
                self.line_idx(l2, &mut idx)?;
                idx.push(self.push_param(*value, true) as i32);
                op::L2L_ANGLE_LL
            }
            SConstraint::CircleRadius { circle, value } => {
                self.circle_idx(circle, &mut idx)?;
                idx.push(self.push_param(*value, true) as i32);
                op::CIRCLE_RADIUS
            }
            SConstraint::ArcRadius { arc, value } => {
                self.arc_idx(arc, &mut idx)?;
                idx.push(self.push_param(*value, true) as i32);
                op::ARC_RADIUS
            }
            SConstraint::EqualRadiusCC { c1, c2 } => {
                self.circle_idx(c1, &mut idx)?;
                self.circle_idx(c2, &mut idx)?;
                op::EQUAL_RADIUS_CC
            }
            SConstraint::EqualRadiusCA { circle, arc } => {
                self.circle_idx(circle, &mut idx)?;
                self.arc_idx(arc, &mut idx)?;
                op::EQUAL_RADIUS_CA
            }
            SConstraint::EqualRadiusAA { a1, a2 } => {
                self.arc_idx(a1, &mut idx)?;
                self.arc_idx(a2, &mut idx)?;
                op::EQUAL_RADIUS_AA
            }
            SConstraint::PointOnLine { p, line } => {
                Self::pt(&mut idx, self.point_at(p)?);
                self.line_idx(line, &mut idx)?;
                op::POINT_ON_LINE
            }
            SConstraint::PointOnPerpBisector { p, line } => {
                Self::pt(&mut idx, self.point_at(p)?);
                self.line_idx(line, &mut idx)?;
                op::POINT_ON_PERP_BISECTOR
            }
            SConstraint::PointOnCircle { p, circle } => {
                Self::pt(&mut idx, self.point_at(p)?);
                self.circle_idx(circle, &mut idx)?;
                op::POINT_ON_CIRCLE
            }
            SConstraint::PointOnArc { p, arc } => {
                Self::pt(&mut idx, self.point_at(p)?);
                self.arc_idx(arc, &mut idx)?;
                op::POINT_ON_ARC
            }
            SConstraint::Symmetric { a, b, line } => {
                Self::pt(&mut idx, self.point_at(a)?);
                Self::pt(&mut idx, self.point_at(b)?);
                self.line_idx(line, &mut idx)?;
                op::P2P_SYMMETRIC_PPL
            }
            SConstraint::RimGap { round1, round2, value } => {
                if self.round_idx(round1, &mut idx)? {
                    flags |= 1;
                }
                if self.round_idx(round2, &mut idx)? {
                    flags |= 2;
                }
                idx.push(self.push_param(*value, true) as i32);
                op::C2C_DISTANCE
            }
            SConstraint::RimLine { round, line, value } => {
                if self.round_idx(round, &mut idx)? {
                    flags |= 1;
                }
                self.line_idx(line, &mut idx)?;
                idx.push(self.push_param(*value, true) as i32);
                op::C2L_DISTANCE
            }
            SConstraint::RimPoint { p, round, value } => {
                Self::pt(&mut idx, self.point_at(p)?);
                if self.round_idx(round, &mut idx)? {
                    flags |= 1;
                }
                idx.push(self.push_param(*value, true) as i32);
                op::P2C_DISTANCE
            }
            SConstraint::RadiusDifference { inner, outer, value } => {
                idx.push(self.radius_param(inner)? as i32);
                idx.push(self.radius_param(outer)? as i32);
                idx.push(self.push_param(*value, true) as i32);
                op::DIFFERENCE
            }
        };
        self.pending.push(PendingConstraint { op, idx, flags, tag });
        self.register(id, None)
    }

    /// `param2 - param1 = value` with param1 a fixed zero, the pin FundaCAD 1 put on a fully fixed arc's own params.
    fn pin(&mut self, id: &str, param: usize, value: f64) -> Result<(), SolveError> {
        let tag = self.ids.len() as i32 + 1;
        let zero = self.push_param(0.0, true);
        let v = self.push_param(value, true);
        self.pending.push(PendingConstraint {
            op: op::DIFFERENCE,
            idx: vec![zero as i32, param as i32, v as i32],
            flags: 0,
            tag,
        });
        self.register(id, None)
    }

    /// The constraints split into groups that share no free parameter, with the parameters of each in rising order.
    /// The solver's cost grows with the cube of a group, not of the sketch.
    fn parts(&self) -> Vec<Part> {
        fn root(up: &mut [usize], mut i: usize) -> usize {
            while up[i] != i {
                up[i] = up[up[i]];
                i = up[i];
            }
            i
        }
        let mut up: Vec<usize> = (0..self.values.len()).collect();
        let free = |c: &PendingConstraint| {
            c.idx.iter().map(|&i| i as usize).filter(|&i| self.fixed[i] == 0).collect::<Vec<_>>()
        };
        for c in &self.pending {
            let own = free(c);
            for w in own.windows(2) {
                let (a, b) = (root(&mut up, w[0]), root(&mut up, w[1]));
                up[a.max(b)] = a.min(b);
            }
        }
        // planegcs judges a constraint on fixed parameters alone only beside a free one.
        let Some(first) = self.fixed.iter().position(|&f| f == 0) else { return Vec::new() };
        let first = self.pending.iter().find_map(|c| free(c).first().copied()).unwrap_or(first);
        let mut parts: BTreeMap<usize, Part> = BTreeMap::new();
        for (k, c) in self.pending.iter().enumerate() {
            let own = free(c).first().copied().unwrap_or(first);
            let part = parts.entry(root(&mut up, own)).or_default();
            part.pending.push(k);
            part.params.push(own);
            part.params.extend(c.idx.iter().map(|&i| i as usize));
        }
        let mut parts: Vec<Part> = parts.into_values().collect();
        for p in &mut parts {
            p.params.sort_unstable();
            p.params.dedup();
        }
        parts
    }

    /// Everything in one group.
    #[cfg(test)]
    fn whole(&self) -> Vec<Part> {
        vec![Part { params: (0..self.values.len()).collect(), pending: (0..self.pending.len()).collect() }]
    }
}

#[derive(Default)]
struct Part {
    params: Vec<usize>,
    pending: Vec<usize>,
}

struct PartSolve {
    status: i32,
    dof: i32,
    /// Conflicting, redundant and partially redundant.
    tags: [Vec<i32>; 3],
}

impl Part {
    /// Solves this part and writes its parameters into `values`, and into `free` which of them can still move.
    fn solve(&self, b: &Builder, values: &mut [f64], free: Option<&mut [bool]>) -> Result<PartSolve, SolveError> {
        let start: Vec<f64> = self.params.iter().map(|&i| b.values[i]).collect();
        let fixed: Vec<u8> = self.params.iter().map(|&i| b.fixed[i]).collect();
        let n = self.params.len();
        // SAFETY: start and fixed both hold n entries, and fc_gcs_new copies them.
        let h = Native(unsafe { ffi::fc_gcs_new(start.as_ptr(), fixed.as_ptr(), n as i32) });
        if h.0.is_null() {
            return Err(SolveError::Native);
        }
        for &k in &self.pending {
            let c = &b.pending[k];
            let idx: Vec<i32> =
                c.idx.iter().map(|&i| self.params.binary_search(&(i as usize)).map_or(-1, |at| at as i32)).collect();
            // SAFETY: idx holds idx.len() entries, the shim checks every index against the parameter count.
            let r = unsafe { ffi::fc_gcs_add(h.0, c.op, idx.as_ptr(), idx.len() as i32, c.flags, c.tag) };
            if r < 0 {
                let id = if c.tag > 0 { b.ids[c.tag as usize - 1].clone() } else { format!("#{k}") };
                return Err(SolveError::Rejected(id));
            }
        }
        // SAFETY: h is a live handle.
        let status = unsafe { ffi::fc_gcs_solve(h.0, DOG_LEG, i32::from(free.is_some())) };
        // GCS threw, FundaCAD 1's wasm call threw there too and the caller kept the old geometry.
        if status < 0 {
            return Err(SolveError::Native);
        }
        let mut out = vec![0.0; n];
        let mut loose = vec![0u8; n];
        let mut tags = [Vec::new(), Vec::new(), Vec::new()];
        // SAFETY: h is a live handle for the calls below, `out` and `loose` hold n params.
        let dof = unsafe {
            ffi::fc_gcs_apply(h.0);
            ffi::fc_gcs_params(h.0, out.as_mut_ptr());
            ffi::fc_gcs_free_params(h.0, loose.as_mut_ptr());
            for (which, list) in tags.iter_mut().enumerate() {
                let count = ffi::fc_gcs_tags(h.0, which as i32, std::ptr::null_mut(), 0);
                *list = vec![0i32; count.max(0) as usize];
                ffi::fc_gcs_tags(h.0, which as i32, list.as_mut_ptr(), count);
            }
            ffi::fc_gcs_dof(h.0)
        };
        for (&i, v) in self.params.iter().zip(out) {
            values[i] = v;
        }
        if let Some(free) = free {
            for (&i, l) in self.params.iter().zip(loose) {
                free[i] = l != 0;
            }
        }
        Ok(PartSolve { status, dof, tags })
    }
}

struct Native(*mut std::ffi::c_void);

impl Drop for Native {
    fn drop(&mut self) {
        // SAFETY: the handle came from fc_gcs_new and is freed once.
        unsafe { ffi::fc_gcs_free(self.0) }
    }
}

fn build(input: &SolveInput) -> Result<Builder, SolveError> {
    let mut b = Builder::default();
    for p in &input.points {
        b.point(p)?;
    }
    for l in &input.lines {
        let (p1, p2) = (b.point_at(&l.p1)?, b.point_at(&l.p2)?);
        b.register(&l.id, Some(Geo::Line(p1, p2)))?;
    }
    for c in &input.circles {
        let center = b.point_at(&c.center)?;
        let r = b.push_param(c.radius, false);
        b.register(&c.id, Some(Geo::Circle(center, r)))?;
    }
    let fixed: HashSet<&str> = input.points.iter().filter(|p| p.fixed).map(|p| p.id.as_str()).collect();
    for a in &input.arcs {
        let (center, start, end) = (b.point_at(&a.center)?, b.point_at(&a.start)?, b.point_at(&a.end)?);
        let params = b.push_param(a.start_angle, false);
        b.push_param(a.end_angle, false);
        b.push_param(a.radius, false);
        b.register(&a.id, Some(Geo::Arc { center, start, end, params }))?;
        // With all three points fixed, arc rules put 4 equations on the arc's 3 own params, which planegcs reports as
        // redundant, and as a conflict once user geometry is tied to the arc, so pin the params instead.
        if fixed.contains(a.center.as_str()) && fixed.contains(a.start.as_str()) && fixed.contains(a.end.as_str()) {
            b.pin(&format!("{}~start_angle", a.id), params, a.start_angle)?;
            b.pin(&format!("{}~end_angle", a.id), params + 1, a.end_angle)?;
            b.pin(&format!("{}~radius", a.id), params + 2, a.radius)?;
        } else {
            let id = format!("{}_rules", a.id);
            let tag = b.ids.len() as i32 + 1;
            let mut idx = Vec::new();
            b.arc_idx(&a.id, &mut idx)?;
            b.pending.push(PendingConstraint { op: op::ARC_RULES, idx, flags: 0, tag });
            b.register(&id, None)?;
        }
    }
    for c in &input.constraints {
        b.constraint(&c.id, &c.c, false)?;
    }
    if let Some(d) = &input.drag {
        b.point(&SPoint { id: "__drag".into(), x: d.x, y: d.y, fixed: true })?;
        b.constraint("__dragc", &SConstraint::Coincident { a: d.point.clone(), b: "__drag".into() }, true)?;
    }

    Ok(b)
}

pub fn solve_sketch(input: &SolveInput) -> Result<SolveResult, SolveError> {
    let b = build(input)?;
    solve_parts(input, &b, b.parts())
}

/// The old single system, for comparing.
#[cfg(test)]
pub fn solve_whole(input: &SolveInput) -> Result<SolveResult, SolveError> {
    let b = build(input)?;
    solve_parts(input, &b, b.whole())
}

fn solve_parts(input: &SolveInput, b: &Builder, parts: Vec<Part>) -> Result<SolveResult, SolveError> {
    let mut values = b.values.clone();
    let mut loose: Vec<bool> = b.fixed.iter().map(|&f| f == 0).collect();
    let in_parts: HashSet<usize> = parts.iter().flat_map(|p| p.params.iter().copied()).collect();
    // A parameter no constraint names stays where it is.
    let mut dof = (0..loose.len()).filter(|i| loose[*i] && !in_parts.contains(i)).count() as i32;
    let (mut ok, mut over) = (true, 0);
    let mut tags = [Vec::new(), Vec::new(), Vec::new()];
    for p in &parts {
        let r = p.solve(b, &mut values, input.freedom.then_some(&mut loose[..]))?;
        ok &= r.status == SUCCESS;
        dof += r.dof.max(0);
        over += r.dof.min(0);
        for (all, own) in tags.iter_mut().zip(r.tags) {
            all.extend(own);
        }
    }
    // Over constraint only shows in the count once nothing else can move, as planegcs counts it.
    if dof == 0 {
        dof = over;
    }
    let name = |tags: &mut Vec<i32>| -> Vec<String> {
        tags.sort_unstable();
        tags.iter().filter_map(|&t| (t >= 1).then(|| b.ids.get(t as usize - 1).cloned()).flatten()).collect()
    };

    let mut res = SolveResult { dof, ok, ..Default::default() };
    for p in &input.points {
        let i = b.point_at(&p.id)?;
        res.points.insert(p.id.clone(), (values[i], values[i + 1]));
    }
    for c in &input.circles {
        res.circles.insert(c.id.clone(), values[b.radius_param(&c.id)?]);
    }
    for a in &input.arcs {
        res.arcs.insert(a.id.clone(), values[b.radius_param(&a.id)?]);
    }
    if input.freedom {
        for p in &input.points {
            let i = b.point_at(&p.id)?;
            res.free_points.insert(p.id.clone(), (loose[i], loose[i + 1]));
        }
        for id in input.circles.iter().map(|c| &c.id).chain(input.arcs.iter().map(|a| &a.id)) {
            if loose[b.radius_param(id)?] {
                res.free_radii.insert(id.clone());
            }
        }
    }
    res.conflicts = name(&mut tags[0]);
    res.redundant = name(&mut tags[1]);
    res.partially_redundant = name(&mut tags[2]);
    Ok(res)
}
