//! Sketch patterns, FundaCAD 1's sketch/pattern.ts and patternFlow.ts: a pattern is an editable definition in the
//! sketch's `patterns`, entity patterns replicate the picked shapes, the presets lay out holes about a clicked centre.
//! The engine expands them for the build (fundacad-geom features/sketch.rs), this expands them for the view.

use std::collections::HashMap;

use glam::DVec2;
use serde_json::{json, Value};

use super::{fresh_id, selection, Editor, Tool};
use crate::i18n::{t, tr};

pub const KINDS: &[&str] = &["patternRect", "patternCircular", "boltCircle", "hexHoles", "honeycomb", "gridHoles"];

/// The patterns that replicate the selection, the rest place holes about a centre.
pub fn replicates(kind: &str) -> bool {
    matches!(kind, "patternRect" | "patternCircular")
}

pub fn label_key(kind: &str) -> &'static str {
    match kind {
        "patternRect" => "tool.rectPattern",
        "patternCircular" => "tool.circularPattern",
        "boltCircle" => "tool.boltCircle",
        "hexHoles" => "tool.hexHoles",
        "honeycomb" => "tool.honeycomb",
        _ => "tool.gridHoles",
    }
}

pub fn kind_of(action: &str) -> Option<&'static str> {
    KINDS.iter().copied().find(|k| *k == action)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    /// A whole number no less than this.
    Count(f64),
    Length,
    Angle,
}

#[derive(Clone, Copy, Debug)]
pub struct FieldDef {
    pub name: &'static str,
    pub label: &'static str,
    pub icon: Option<&'static str>,
    pub unit: Unit,
}

const fn count(name: &'static str, label: &'static str, min: f64) -> FieldDef {
    FieldDef { name, label, icon: None, unit: Unit::Count(min) }
}

const DIAMETER: FieldDef =
    FieldDef { name: "diameter", label: "field.diameter", icon: Some("diameter"), unit: Unit::Length };

const N: FieldDef = count("count", "sketch.pattern.count", 1.);
const RING_N: FieldDef = count("count", "sketch.pattern.count", gizmo::MIN_RING);
const NX: FieldDef = count("countX", "sketch.pattern.countX", 1.);
const NY: FieldDef = count("countY", "sketch.pattern.countY", 1.);
const RINGS: FieldDef = count("rings", "sketch.pattern.rings", 0.);
const ANGLE: FieldDef = FieldDef { name: "angle", label: "field.angle", icon: Some("angle"), unit: Unit::Angle };

/// The popup's fields, patternFlow.ts patternDimDefs.
pub fn fields(kind: &str) -> &'static [FieldDef] {
    match kind {
        "boltCircle" => &[N, DIAMETER],
        "gridHoles" => &[NX, NY, DIAMETER],
        "hexHoles" | "honeycomb" => &[RINGS, DIAMETER],
        "patternCircular" => &[RING_N, ANGLE],
        _ => &[NX, NY],
    }
}

/// A fresh pattern's values, patternFlow.ts defaultPattern.
pub fn defaults(kind: &str, id: &str, c: DVec2, sources: &[String]) -> Value {
    match kind {
        "boltCircle" => json!({"id": id, "type": kind, "cx": c.x, "cy": c.y, "bcd": 40, "count": 6, "diameter": 6}),
        "gridHoles" => json!({"id": id, "type": kind, "cx": c.x, "cy": c.y, "diameter": 6, "countX": 3, "countY": 3,
            "spacingX": 12, "spacingY": 12}),
        "hexHoles" => json!({"id": id, "type": kind, "cx": c.x, "cy": c.y, "diameter": 6, "spacing": 12, "rings": 2}),
        "honeycomb" => json!({"id": id, "type": kind, "cx": c.x, "cy": c.y, "diameter": 12, "spacing": 13, "rings": 2}),
        "patternCircular" => {
            json!({"id": id, "type": kind, "sources": sources, "cx": c.x, "cy": c.y, "count": 6, "angle": 360})
        }
        _ => json!({"id": id, "type": "patternRect", "sources": sources, "countX": 3, "countY": 1, "spacingX": 15,
            "spacingY": 15}),
    }
}

/// A number or a parameter's name, resolved.
pub fn num(v: Option<&Value>, params: &HashMap<String, f64>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => params.get(s).copied(),
        _ => None,
    }
}

fn r1(v: f64) -> f64 {
    (v * 10.).round() / 10.
}

/// patternDrag.ts CENTRE_GRAB_PX, how far from the centre dot a press still grabs it.
pub const CENTRE_GRAB_PX: f64 = 12.;

/// patternDrag.ts snapAngleDeg, 15° steps.
pub fn snap_angle(deg: f64) -> f64 {
    let v = (deg / 15.).round() * 15.;
    if v == 0. {
        0.
    } else {
        v
    }
}

/// patternDrag.ts patternSweepDeg: the turn from the source to the cursor about the centre, kept growing past ±180
/// from the last reading, snapped to 15° and to a full turn within 8°.
pub fn sweep(c: DVec2, src: DVec2, p: DVec2, prev: Option<f64>) -> Option<f64> {
    let v = turn(c, src, p, prev)?;
    if 360. - v.abs() <= 8. {
        return Some(360f64.copysign(v));
    }
    Some(((v.clamp(-360., 360.) / 15.).round() * 15.).clamp(-360., 360.))
}

/// The turn from the source to the cursor about the centre, unsnapped, kept growing past ±180 from `prev`. It runs at
/// most half a turn past a full one, so circling on holds the full turn rather than jumping back.
pub fn turn(c: DVec2, src: DVec2, p: DVec2, prev: Option<f64>) -> Option<f64> {
    let (s, q) = (src - c, p - c);
    if s.length() <= 1e-6 || q.length() <= 1e-6 {
        return None;
    }
    let mut raw = (q.y.atan2(q.x) - s.y.atan2(s.x)).to_degrees();
    while raw > 180. {
        raw -= 360.;
    }
    while raw <= -180. {
        raw += 360.;
    }
    let Some(prev) = prev.filter(|p| p.is_finite()).map(|p| p.clamp(-TURN_SLACK, TURN_SLACK)) else { return Some(raw) };
    Some((raw + 360. * ((prev - raw) / 360.).round()).clamp(-TURN_SLACK, TURN_SLACK))
}

const TURN_SLACK: f64 = 540.;

/// Where a shape sits, its centre or anchor, patternFlow's sourcePoint.
pub fn anchor(e: &Value, params: &HashMap<String, f64>) -> Option<DVec2> {
    let n = |k: &str| num(e.get(k), params);
    if let (Some(x), Some(y)) = (n("x"), n("y")) {
        return Some(DVec2::new(x, y));
    }
    if let (Some(x1), Some(y1), Some(x2), Some(y2)) = (n("x1"), n("y1"), n("x2"), n("y2")) {
        return Some(DVec2::new(x1 + x2, y1 + y2) / 2.);
    }
    let first = e.get("points").or_else(|| e.get("poles"))?.as_array()?.first()?;
    Some(DVec2::new(num(first.get("x"), params)?, num(first.get("y"), params)?))
}

/// A copy of `e` with every coordinate resolved and run through `f`, its id `id`.
fn mapped(e: &Value, id: &str, params: &HashMap<String, f64>, f: &dyn Fn(DVec2) -> DVec2) -> Value {
    let mut out = e.clone();
    out["id"] = json!(id);
    for (kx, ky) in [("x", "y"), ("x1", "y1"), ("x2", "y2"), ("mx", "my")] {
        if let (Some(x), Some(y)) = (num(e.get(kx), params), num(e.get(ky), params)) {
            let q = f(DVec2::new(x, y));
            out[kx] = json!(q.x);
            out[ky] = json!(q.y);
        }
    }
    for k in ["points", "poles"] {
        if let Some(pts) = e.get(k).and_then(Value::as_array) {
            let moved: Vec<Value> = pts
                .iter()
                .filter_map(|p| Some(f(DVec2::new(num(p.get("x"), params)?, num(p.get("y"), params)?))))
                .map(|q| json!({"x": q.x, "y": q.y}))
                .collect();
            out[k] = json!(moved);
        }
    }
    for k in ["width", "height", "radius", "sides", "angle"] {
        if let Some(v) = num(e.get(k), params) {
            out[k] = json!(v);
        }
    }
    out
}

/// pattern.ts rotated: a rectangle becomes four lines.
fn rotated(e: &Value, c: DVec2, deg: f64, id: &str, params: &HashMap<String, f64>) -> Vec<Value> {
    let rot = DVec2::from_angle(deg.to_radians());
    let f = |p: DVec2| c + rot.rotate(p - c);
    if e.get("type").and_then(Value::as_str) == Some("rectangle") {
        let n = |k: &str| num(e.get(k), params).unwrap_or(0.);
        let (m, h) = (DVec2::new(n("x"), n("y")), DVec2::new(n("width"), n("height")) / 2.);
        let own = DVec2::from_angle(n("angle").to_radians());
        let corners =
            [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(sx, sy)| f(m + own.rotate(h * DVec2::new(sx, sy))));
        let cons = e.get("construction").cloned();
        return (0..4)
            .map(|i| {
                let (a, b) = (corners[i], corners[(i + 1) % 4]);
                let mut l =
                    json!({"type": "line", "id": format!("{id}.{i}"), "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y});
                if let Some(c) = &cons {
                    l["construction"] = c.clone();
                }
                l
            })
            .collect();
    }
    let mut out = mapped(e, id, params, &f);
    if matches!(e.get("type").and_then(Value::as_str), Some("polygon" | "text" | "ellipse")) {
        out["angle"] = json!(num(e.get("angle"), params).unwrap_or(0.) + deg);
    }
    vec![out]
}

/// pattern.ts hexagonLines: a pointy top hexagon as six lines.
fn hexagon(c: DVec2, r: f64, id: &str) -> Vec<Value> {
    let v: Vec<DVec2> = (0..6)
        .map(|k| c + DVec2::from_angle(std::f64::consts::FRAC_PI_6 + k as f64 * std::f64::consts::FRAC_PI_3) * r)
        .collect();
    (0..6)
        .map(|k| {
            let (a, b) = (v[k], v[(k + 1) % 6]);
            json!({"type": "line", "id": format!("{id}.{k}"), "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y})
        })
        .collect()
}

/// Whether a pattern repeats its copies on the other side of its sources too.
pub fn symmetric(pat: &Value) -> bool {
    pat.get("symmetric").and_then(Value::as_bool) == Some(true)
}

/// A ring's copies as steps from the sources, the other side after when symmetric, skipping any that lands on a turn
/// already taken, so a symmetric half turn does not stack its two end copies. The engine's expand_pattern matches.
pub fn ring_steps(count: i64, step: f64, symmetric: bool) -> Vec<i64> {
    let on = |d: i64| {
        let d = (d as f64 * step).rem_euclid(360.);
        d < 1e-6 || d > 360. - 1e-6
    };
    let back = if symmetric { 1 - count..0 } else { 0..0 };
    // Few steps make a whole turn or few copies fit in one, so the shorter list keeps a long ring quick.
    let turns: Vec<i64> = (1..2 * count).filter(|d| on(*d)).collect();
    let mut kept = vec![false; 2 * count.max(0) as usize];
    let mut out: Vec<i64> = Vec::new();
    for k in (1..count).chain(back.rev()) {
        let taken = match turns.len() < out.len() {
            true => turns.iter().flat_map(|d| [k - d, k + d]).any(|j| j.abs() < count && kept[(j + count) as usize]),
            false => out.iter().any(|&j| on(k - j)),
        };
        if !on(k) && !taken {
            kept[(k + count) as usize] = true;
            out.push(k);
        }
    }
    out
}

/// The most copies a typed count makes, FundaCAD's own limit, far past what a sketch stays usable with.
const MOST: f64 = 5_000.;
/// Rings of holes about one, which come to just under `MOST`.
const MOST_RINGS: f64 = 40.;
/// The engine refuses a pattern of more, see its expand_pattern.
const MOST_DRAWN: f64 = 100_000.;

/// How many copies of its sources a pattern lays out, worked out before one is made.
fn places(pat: &Value, params: &HashMap<String, f64>) -> f64 {
    let n = |k: &str| num(pat.get(k), params).unwrap_or(0.).round();
    let c = |k: &str| n(k).max(1.);
    let sides = if symmetric(pat) { 2. } else { 1. };
    match pat.get("type").and_then(Value::as_str).unwrap_or("") {
        "patternRect" => sides * c("countX") * sides * c("countY"),
        "patternCircular" => sides * c("count"),
        "boltCircle" => c("count"),
        "gridHoles" => c("countX") * c("countY"),
        "hexHoles" | "honeycomb" => 3. * n("rings").max(0.) * (n("rings").max(0.) + 1.) + 1.,
        _ => 0.,
    }
}

/// pattern.ts expandPattern: the derived shapes, ids `<pattern id>#<n>`, the sources themselves left out.
pub fn expand(pat: &Value, entities: &[Value], params: &HashMap<String, f64>) -> Vec<Value> {
    let n = |k: &str| num(pat.get(k), params).unwrap_or(0.);
    let pid = pat.get("id").and_then(Value::as_str).unwrap_or("pattern");
    let mut k = 0;
    let mut did = || {
        k += 1;
        format!("{pid}#{}", k - 1)
    };
    let sources: Vec<&Value> = pat
        .get("sources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|id| entities.iter().find(|e| e.get("id").and_then(Value::as_str) == Some(id)))
        .filter(|e| e.get("type").and_then(Value::as_str) != Some("projected"))
        .collect();
    if places(pat, params) * sources.len().max(1) as f64 > MOST_DRAWN {
        return Vec::new();
    }
    let c = DVec2::new(n("cx"), n("cy"));
    let hole = |id: String, p: DVec2, r: f64| json!({"type": "circle", "id": id, "x": p.x, "y": p.y, "radius": r});
    let mut out = Vec::new();
    match pat.get("type").and_then(Value::as_str).unwrap_or("") {
        "patternRect" => {
            let (cx, cy) = (n("countX").round().max(1.) as usize, n("countY").round().max(1.) as usize);
            let rot = DVec2::from_angle(n("angle").to_radians());
            let back = |c: usize| if symmetric(pat) { 1 - c as i64 } else { 0 };
            for i in back(cx)..cx as i64 {
                for j in back(cy)..cy as i64 {
                    if i == 0 && j == 0 {
                        continue;
                    }
                    let d = DVec2::new(i as f64 * n("spacingX"), j as f64 * n("spacingY"));
                    let d = if n("angle") != 0. { rot.rotate(d) } else { d };
                    for s in &sources {
                        out.push(mapped(s, &did(), params, &|p| p + d));
                    }
                }
            }
        }
        "patternCircular" => {
            let count = n("count").round().max(1.);
            let total = n("angle");
            let full = total != 0. && (total.abs() - 360.).abs() < 1e-6;
            let step = if full { total / count } else { total / (count - 1.).max(1.) };
            for i in ring_steps(count as i64, step, symmetric(pat) && !full) {
                for s in &sources {
                    out.extend(rotated(s, c, i as f64 * step, &did(), params));
                }
            }
        }
        "boltCircle" => {
            let count = n("count").round().max(1.) as usize;
            for i in 0..count {
                let a = i as f64 / count as f64 * std::f64::consts::TAU;
                out.push(hole(did(), c + DVec2::from_angle(a) * n("bcd") / 2., n("diameter") / 2.));
            }
        }
        "gridHoles" => {
            let (nx, ny) = (n("countX").round().max(1.), n("countY").round().max(1.));
            for i in 0..nx as usize {
                for j in 0..ny as usize {
                    let o = DVec2::new(
                        (i as f64 - (nx - 1.) / 2.) * n("spacingX"),
                        (j as f64 - (ny - 1.) / 2.) * n("spacingY"),
                    );
                    out.push(hole(did(), c + o, n("diameter") / 2.));
                }
            }
        }
        ty @ ("hexHoles" | "honeycomb") => {
            let rings = n("rings").round().max(0.) as i64;
            let (s, r) = (n("spacing"), n("diameter") / 2.);
            let h = s * 3f64.sqrt() / 2.;
            for q in -rings..=rings {
                for rr in (-rings).max(-q - rings)..=rings.min(-q + rings) {
                    let p = c + DVec2::new(s * (q as f64 + rr as f64 / 2.), h * rr as f64);
                    if ty == "honeycomb" {
                        out.extend(hexagon(p, r, &did()));
                    } else {
                        out.push(hole(did(), p, r));
                    }
                }
            }
        }
        _ => {}
    }
    out
}

/// Where a pattern's badge sits, glyphs.ts patternGlyphs: its first source for a rectangular one, else its centre.
pub fn badge(pat: &Value, entities: &[Value], params: &HashMap<String, f64>) -> Option<(DVec2, &'static str)> {
    let ty = pat.get("type").and_then(Value::as_str)?;
    let icon = if matches!(ty, "patternCircular" | "boltCircle") { "patternCircular" } else { "patternRect" };
    let at =
        if ty == "patternRect" {
            pat.get("sources")?.as_array()?.iter().filter_map(Value::as_str).find_map(|id| {
                anchor(entities.iter().find(|e| e.get("id").and_then(Value::as_str) == Some(id))?, params)
            })?
        } else {
            DVec2::new(num(pat.get("cx"), params)?, num(pat.get("cy"), params)?)
        };
    Some((at, icon))
}

/// Equal values, a number compared by its value so `6` and `6.0` match.
pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

/// A pattern being placed or edited.
#[derive(Clone, Debug)]
pub struct Pending {
    pub pat: Value,
    /// The first click, what the cursor's offset is measured from.
    pub centre: DVec2,
    /// When editing, the pattern as it was, Esc puts it back.
    pub original: Option<Value>,
    /// The circular sweep's last reading.
    pub sweep: Option<f64>,
    /// Fields typed in, the cursor leaves them alone.
    pub typed: Vec<String>,
    /// When editing, where the pattern sat in the list.
    pub slot: Option<usize>,
    /// The circular pattern's centre dot is being dragged.
    pub centre_drag: bool,
    /// The gizmo handle being dragged.
    pub grip: Option<gizmo::Grip>,
    /// A new count keeps the step between copies, else the copies spread over the same sweep or length.
    pub keep_step: bool,
}

impl Pending {
    pub fn kind(&self) -> &str {
        self.pat.get("type").and_then(Value::as_str).unwrap_or("patternRect")
    }

    pub fn label(&self) -> String {
        let step = t(label_key(self.kind()));
        match self.original {
            Some(_) => tr!("step.label.editStep", step = step),
            None => tr!("step.label.add", step = step),
        }
    }

    /// The undo label, none for an edit that changed nothing.
    pub fn undo_label(&self) -> Option<String> {
        (!self.original.as_ref().is_some_and(|o| same(o, &self.pat))).then(|| self.label())
    }

    /// Back into the list, an edited pattern at its old place.
    pub fn place(self, patterns: &mut Vec<Value>) -> Option<String> {
        let label = self.undo_label();
        match self.slot {
            Some(i) => patterns.insert(i.min(patterns.len()), self.pat),
            None => patterns.push(self.pat),
        }
        label
    }

    pub fn id(&self) -> &str {
        self.pat.get("id").and_then(Value::as_str).unwrap_or("")
    }

    pub fn value(&self, name: &str) -> Option<f64> {
        self.pat.get(name).and_then(Value::as_f64)
    }

    /// patternFlow.ts move: the cursor's offset from the centre sizes a hole preset's spatial value. The patterns that
    /// replicate shapes change only through their gizmo's handles.
    pub fn follow(&mut self, p: DVec2, source: Option<DVec2>, _dot: f64) {
        if let Some(g) = self.grip {
            self.drag(g, p, source);
            return;
        }
        if self.centre_drag && self.kind() == "patternCircular" {
            self.pat["cx"] = json!(p.x);
            self.pat["cy"] = json!(p.y);
            self.centre = p;
            // The next reading takes the turn nearest the kept angle, so leaving the dot does not flip its sign.
            self.sweep = self.value("angle");
            return;
        }
        let d = p - self.centre;
        let r = d.length();
        let kind = self.kind().to_string();
        let pat = &mut self.pat;
        match kind.as_str() {
            "boltCircle" if r > 1. => pat["bcd"] = json!(r1(2. * r)),
            "gridHoles" if r > 1. => {
                pat["spacingX"] = json!(r1(r / 1.5));
                pat["spacingY"] = json!(r1(r / 1.5));
            }
            "hexHoles" | "honeycomb" if r > 1. => pat["spacing"] = json!(r1(r / 2.)),
            _ => {}
        }
    }

    /// A typed field: a count as its chip sets it, a sweep as its handle does, a diameter kept positive.
    pub fn set(&mut self, name: &str, v: f64) -> bool {
        let Some(def) = fields(self.kind()).iter().find(|f| f.name == name) else { return false };
        if !v.is_finite() {
            return false;
        }
        let changed = match def.unit {
            Unit::Count(_) if replicates(self.kind()) => self.set_count(name, v),
            Unit::Angle if self.kind() == "patternCircular" => self.set_sweep(v),
            Unit::Length if v <= 0. => return false,
            Unit::Count(min) => self.put(name, v.round().clamp(min, self.most(name))),
            _ => self.put(name, v),
        };
        if changed && !self.typed.iter().any(|t| t == name) {
            self.typed.push(name.to_string());
        }
        changed
    }

    /// The highest count a field takes, a pattern that already holds more keeps it.
    pub fn most(&self, name: &str) -> f64 {
        let now = |k: &str| self.value(k).unwrap_or(1.).max(1.);
        let sources = self.pat.get("sources").and_then(Value::as_array).map_or(1, Vec::len).max(1) as f64;
        let most = match name {
            "rings" => MOST_RINGS,
            "countX" => (MOST / sources / now("countY")).floor(),
            "countY" => (MOST / sources / now("countX")).floor(),
            _ => (MOST / sources).floor(),
        };
        most.max(now(name))
    }

    fn put(&mut self, name: &str, v: f64) -> bool {
        if self.value(name) == Some(v) {
            return false;
        }
        self.pat[name] = json!(v);
        true
    }
}

impl Editor {
    pub fn pattern_kind(&self) -> Option<&'static str> {
        match self.tool {
            Tool::Pattern(k) => Some(k),
            _ => None,
        }
    }

    fn pattern_source_point(&self, sources: &[String]) -> Option<DVec2> {
        sources.iter().find_map(|id| anchor(self.entities.iter().find(|e| e["id"] == id.as_str())?, &self.params))
    }

    fn pattern_sources(p: &Value) -> Vec<String> {
        p.get("sources")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect()
    }

    /// Arming Circular Pattern with shapes picked starts it at once about their centre, patternFlow.ts begin.
    pub fn pattern_begin(&mut self) {
        let Some(kind) = self.pattern_kind() else { return };
        if self.pattern.is_some() || kind != "patternCircular" {
            return;
        }
        let ids = self.selected_bases();
        let pts: Vec<DVec2> = ids.iter().filter_map(|id| self.pattern_source_point(std::slice::from_ref(id))).collect();
        if pts.is_empty() {
            return;
        }
        let c = pts.iter().sum::<DVec2>() / pts.len() as f64;
        self.pattern_start(kind, c);
    }

    fn pattern_id(&self) -> String {
        let mut taken = self.taken();
        taken.extend(self.patterns.iter().filter_map(|p| p["id"].as_str()));
        fresh_id("pattern", &taken)
    }

    fn pattern_start(&mut self, kind: &str, c: DVec2) {
        let id = self.pattern_id();
        let pat = defaults(kind, &id, c, &self.selected_bases());
        self.pattern = Some(Pending {
            pat,
            centre: c,
            original: None,
            sweep: None,
            typed: Vec::new(),
            slot: None,
            centre_drag: false,
            grip: None,
            keep_step: kind != "patternCircular",
        });
    }

    /// A click with a pattern tool: picks shapes for an entity pattern, places the pattern, then commits it.
    pub fn pattern_click(&mut self, raw: DVec2, at: DVec2, tol: f64) -> Option<String> {
        let kind = self.pattern_kind()?;
        if self.pattern.is_some() {
            return self.pattern_commit();
        }
        if replicates(kind) {
            if let Some(hit) = self.nearest(raw, tol) {
                let base = selection::base(&hit).to_string();
                if !self.is_projected(&base) {
                    match self.selected.iter().position(|s| selection::base(s) == base) {
                        Some(i) => drop(self.selected.remove(i)),
                        None => self.selected.push(base),
                    }
                }
                return None;
            }
            if self.selected.is_empty() {
                let ids = self.loop_ids_at(raw, tol);
                if !ids.is_empty() {
                    self.selected = ids.into_iter().filter(|id| !self.is_projected(id)).collect();
                }
                return None;
            }
        }
        self.pattern_start(kind, at);
        None
    }

    /// sketchMode.ts entitiesAlongLoop: the shapes the smallest closed profile around `p` runs along.
    pub fn loop_ids_at(&self, p: DVec2, tol: f64) -> Vec<String> {
        let area =
            |o: &[DVec2]| o.iter().zip(o.iter().cycle().skip(1)).map(|(a, b)| a.perp_dot(*b)).sum::<f64>().abs() / 2.;
        let regions = self.regions();
        let Some(ring) = regions
            .iter()
            .filter(|o| o.len() > 2 && super::regions::contains(o, p))
            .min_by(|a, b| area(a).total_cmp(&area(b)))
        else {
            return Vec::new();
        };
        // Midpoints, since a corner is as near the one side as the other.
        let step = (ring.len() / 24).max(1);
        let mut ids: Vec<String> = Vec::new();
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)).step_by(step) {
            if let Some(hit) = self.nearest((*a + *b) / 2., tol) {
                let base = selection::base(&hit).to_string();
                if !ids.contains(&base) {
                    ids.push(base);
                }
            }
        }
        ids
    }

    fn is_projected(&self, id: &str) -> bool {
        self.entities.iter().any(|e| e["id"] == id && e["type"] == "projected")
    }

    /// patternFlow.ts grabCentre: a press within `tol` of a circular pattern's centre dot drags the centre.
    pub fn pattern_grab(&mut self, p: DVec2, tol: f64) -> bool {
        let Some(q) = self.pattern.as_mut().filter(|q| q.kind() == "patternCircular") else { return false };
        q.centre_drag = q.centre.distance(p) <= tol;
        q.centre_drag
    }

    /// Ends a centre drag, true when one was in flight.
    pub fn pattern_release(&mut self) -> bool {
        self.pattern.as_mut().is_some_and(|q| std::mem::take(&mut q.centre_drag) | q.grip.take().is_some())
    }

    pub fn pattern_follow(&mut self, p: DVec2, dot: f64) {
        let src =
            self.pattern.as_ref().map(|q| Self::pattern_sources(&q.pat)).and_then(|s| self.pattern_source_point(&s));
        if let Some(q) = &mut self.pattern {
            q.follow(p, src, dot);
        }
    }

    /// The pending pattern into the sketch, one undo step, and back to Select as FC1's one pattern per invocation.
    pub fn pattern_commit(&mut self) -> Option<String> {
        let q = self.pattern.take()?;
        let label = q.place(&mut self.patterns);
        self.selected.clear();
        self.set_tool(Tool::Select);
        label
    }

    /// The patterns as the document keeps them while one is open: that one as it was, in its place.
    pub fn saved_patterns(&self) -> Vec<Value> {
        let mut out = self.patterns.clone();
        if let Some((slot, was)) = self.pattern.as_ref().and_then(|q| Some((q.slot?, q.original.clone()?))) {
            out.insert(slot.min(out.len()), was);
        }
        out
    }

    /// Takes the document's patterns after an undo or another edit. The open one stays open as long as it still is what
    /// was opened, else the values typed for it are for a pattern that is gone.
    pub(super) fn reload_patterns(&mut self, saved: Vec<Value>) {
        self.patterns = saved;
        let Some(mut q) = self.pattern.take() else { return };
        let at = self.patterns.iter().position(|p| p["id"] == q.pat["id"]);
        match &q.original {
            None => {
                if at.is_some() {
                    q.pat["id"] = json!(self.pattern_id());
                }
            }
            Some(was) => match at.filter(|i| self.patterns[*i] == *was) {
                Some(i) => {
                    self.patterns.remove(i);
                    q.slot = Some(i);
                }
                None => {
                    self.set_tool(Tool::Select);
                    return;
                }
            },
        }
        self.pattern = Some(q);
    }

    /// Esc while a pattern is pending: an edit goes back as it was, a fresh one stays at its current values. None when
    /// nothing was pending.
    pub fn pattern_escape(&mut self) -> Option<Option<String>> {
        let q = self.pattern.as_ref()?;
        if let Some(original) = q.original.clone() {
            let slot = q.slot.unwrap_or(self.patterns.len()).min(self.patterns.len());
            self.pattern = None;
            self.patterns.insert(slot, original);
            self.set_tool(Tool::Select);
            return Some(None);
        }
        Some(self.pattern_commit())
    }

    /// Delete while a pattern is pending removes it.
    pub fn pattern_delete(&mut self) -> Option<String> {
        let q = self.pattern.take()?;
        self.set_tool(Tool::Select);
        let label = tr!("step.label.delete", n = 1, step = t(label_key(q.kind())));
        q.original.map(|_| label)
    }

    /// Reopens pattern `id` with its values, as a click on its badge does.
    pub fn pattern_edit(&mut self, id: &str) {
        let Some(i) = self.patterns.iter().position(|p| p["id"] == id) else { return };
        let pat = self.patterns.remove(i);
        let Some(kind) = pat["type"].as_str().and_then(kind_of) else {
            self.patterns.insert(i, pat);
            return;
        };
        self.set_tool(Tool::Pattern(kind));
        let n = |k: &str| num(pat.get(k), &self.params).unwrap_or(0.);
        let centre = DVec2::new(n("cx"), n("cy"));
        self.pattern = Some(Pending {
            pat: pat.clone(),
            centre,
            original: Some(pat),
            sweep: None,
            typed: Vec::new(),
            slot: Some(i),
            centre_drag: false,
            grip: None,
            keep_step: kind != "patternCircular",
        });
    }

    /// Every pattern's derived shapes, the pending one included, for the view.
    pub fn derived(&self) -> Vec<Value> {
        self.patterns
            .iter()
            .chain(self.pattern.as_ref().map(|q| &q.pat))
            .flat_map(|p| expand(p, &self.entities, &self.params))
            .collect()
    }

    /// The copies as shapes that bound areas, FundaCAD 1's resolveEntities.
    pub fn derived_bounds(&self) -> super::regions::Copies {
        let derived = self.derived();
        let id = |d: &Value| d.get("id").and_then(Value::as_str).map(String::from);
        let construction = derived.iter().filter(|d| d["construction"] == true).filter_map(id).collect();
        let (shapes, curves): (Vec<Value>, Vec<Value>) =
            derived.into_iter().partition(|d| matches!(d["type"].as_str(), Some("polygon" | "slot")));
        let polygons = shapes.iter().filter_map(|d| Some((id(d)?, super::polygon_points(d, &self.params)?))).collect();
        super::regions::Copies { entities: super::solve::resolve(&curves, &self.params), polygons, construction }
    }

    /// The pattern badges, a pattern's id and icon at its spot.
    pub fn pattern_badges(&self) -> Vec<(String, DVec2, &'static str)> {
        self.patterns
            .iter()
            .filter_map(|p| {
                let (at, icon) = badge(p, &self.entities, &self.params)?;
                Some((p["id"].as_str()?.to_string(), at, icon))
            })
            .collect()
    }

    /// The pattern tools' prompt, which words itself as shapes are picked, sketchMode.ts patternPickPrompt.
    pub fn pattern_prompt(&self) -> Option<String> {
        let kind = self.pattern_kind()?;
        Some(match &self.pattern {
            Some(q) if q.original.is_some() => t("sketch.pattern.edit"),
            Some(_) if kind == "patternCircular" => t("sketch.pattern.sweep"),
            Some(_) if kind == "patternRect" => t("sketch.pattern.arrows"),
            _ if !replicates(kind) => self.tool.prompt(),
            _ if self.selected.is_empty() => t("sketch.pattern.pick"),
            _ if kind == "patternCircular" => tr!("sketch.pattern.pickedCentre", n = self.selected.len()),
            _ => tr!("sketch.pattern.picked", n = self.selected.len()),
        })
    }
}

#[cfg(test)]
#[path = "pattern_tests.rs"]
mod tests;

#[path = "pattern_gizmo.rs"]
pub mod gizmo;
