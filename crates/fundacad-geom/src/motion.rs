//! How far a joint's or a mechanism's one value runs each way before two parts meet, the `motionRange` op.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use fundacad_engine::error_result;
use fundacad_protocol::JobResult;
use glam::DVec3;
use serde_json::{json, Map, Value};

use crate::builder::{BuiltBody, Rebuild, Watch};
use crate::inspect::{bbox, overlap, rebuild_request};
use crate::kernel::{self, BoolKind};
use crate::soundness;

/// How deep in mm two parts are into each other before they meet, past what a boolean leaves of two that only touch.
const DEEP: f64 = 1e-3;
/// Parts this deep into each other where the motion starts never stop it, as a pin modelled tight in its hole.
const PRESSED: f64 = 0.02;
/// How closely, in mm or degrees, halving pins the contact down.
const FINE: f64 = 5e-4;
const TURN: f64 = 360.0;
/// One pair can take long in silence, the engine ends a job that says nothing for a minute.
const SLOW: Duration = Duration::from_secs(300);

/// One direction, as far as it is known.
#[derive(Clone)]
struct Side {
    /// The furthest value found clear.
    at: f64,
    /// A value past the stop, halved toward `at`.
    past: Option<f64>,
    /// What `past` ran into: `contact`, or `stuck` where the linkage locks. `free` with nothing in the way.
    end: &'static str,
    done: bool,
    /// What is left of a full step, less after other parts outran the driven one.
    slow: f64,
    pair: Option<[(String, String); 2]>,
}

impl Side {
    fn read(v: &Value, rest: f64) -> Self {
        let id = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
        let end = ["contact", "free", "stuck"].into_iter().find(|e| v["end"] == *e).unwrap_or_default();
        Self {
            at: v["at"].as_f64().unwrap_or(rest),
            past: v["past"].as_f64(),
            end,
            done: v["done"] == true,
            slow: v["slow"].as_f64().unwrap_or(1.0),
            pair: v["a"].is_string().then(|| [(id("a"), id("aName")), (id("b"), id("bName"))]),
        }
    }

    fn wire(&self) -> Value {
        let mut out = json!({"at": self.at, "end": self.end, "done": self.done});
        if let Some(p) = self.past.filter(|_| !self.done) {
            out["past"] = json!(p);
        }
        if self.slow < 1.0 && !self.done {
            out["slow"] = json!(self.slow);
        }
        if let Some([a, b]) = &self.pair {
            for (k, v) in [("a", &a.0), ("aName", &a.1), ("b", &b.0), ("bName", &b.1)] {
                out[k] = json!(v);
            }
        }
        out
    }
}

struct Search<'a> {
    req: Map<String, Value>,
    feature: usize,
    id: String,
    field: &'a str,
    watch: &'a dyn Watch,
    rest: Vec<BuiltBody>,
    /// The line it turns about or slides along.
    axis: (DVec3, DVec3),
    turns: bool,
    /// The body the value moves, and those its whole way passes by.
    driven: String,
    beside: HashSet<String>,
    /// How large the scene is.
    size: f64,
    movers: HashSet<String>,
    /// How deep a pair that met is into each other where the motion starts.
    pressed: HashMap<(String, String), f64>,
    checks: usize,
}

enum Look {
    Clear(Vec<BuiltBody>),
    Meets([(String, String); 2]),
    Stuck,
}

fn corners(b: &[f64; 6]) -> impl Iterator<Item = DVec3> + '_ {
    (0..8).map(|k| DVec3::from_array(std::array::from_fn(|i| if k >> i & 1 == 0 { b[i] } else { b[i + 3] })))
}

/// How far apart two boxes stand along the axis that parts them most, 0 where they overlap.
fn gap(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    (0..3).map(|i| (a[i] - b[i + 3]).max(b[i] - a[i + 3])).fold(0.0, f64::max)
}

fn thin(b: &[f64; 6]) -> f64 {
    (0..3).map(|i| b[i + 3] - b[i]).fold(f64::INFINITY, f64::min)
}

fn large(b: &[f64; 6]) -> f64 {
    DVec3::new(b[3] - b[0], b[4] - b[1], b[5] - b[2]).length()
}

/// Whether nothing in box `a` can meet box `b` however far it turns about or slides along the axis.
fn passes_by((at, dir): (DVec3, DVec3), turns: bool, a: &[f64; 6], b: &[f64; 6]) -> bool {
    if !turns {
        return (0..3).any(|i| dir[i].abs() < 1e-9 && (a[i] - b[i + 3]).max(b[i] - a[i + 3]) > -DEEP);
    }
    let dir = dir.normalize_or_zero();
    let along = |b: &[f64; 6]| {
        let on = corners(b).map(|c| (c - at).dot(dir));
        on.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
    };
    let off = |p: DVec3| (p - at).cross(dir).length();
    let round = |b: &[f64; 6]| {
        let (lo, hi) = (DVec3::new(b[0], b[1], b[2]), DVec3::new(b[3], b[4], b[5]));
        (off((lo + hi) / 2.0) - (hi - lo).length() / 2.0, corners(b).map(off).fold(0.0, f64::max))
    };
    let apart = |(lo, hi): (f64, f64), (from, to): (f64, f64)| (lo - to).max(from - hi) > -DEEP;
    apart(along(a), along(b)) || apart(round(a), round(b))
}

/// About how deep the two are into each other.
fn depth(a: &BuiltBody, b: &BuiltBody) -> f64 {
    let (Ok(a), Ok(b)) = (soundness::material(&a.shape), soundness::material(&b.shape)) else { return 0.0 };
    let common =
        kernel::copy(&a).and_then(|a| kernel::copy(&b).and_then(|b| kernel::boolean_op(&a, &[&b], BoolKind::Common)));
    let Ok(common) = common else { return 0.0 };
    let volume = kernel::volume(&common).abs();
    if volume > 1e-9 {
        2.0 * volume / kernel::area(&common).max(1e-12)
    } else {
        0.0
    }
}

impl Search<'_> {
    /// The document with the value set, whatever limits the step has.
    fn build(&self, value: Option<f64>) -> Result<Rebuild, JobResult> {
        let mut req = self.req.clone();
        if let Some(v) = value {
            req["document"]["features"][self.feature][self.field] = json!(v);
        }
        rebuild_request(&req, self.watch).map(|(_, r)| r)
    }

    /// Why the step itself does not build.
    fn refusal(&self, r: &Rebuild) -> Option<String> {
        r.errors.iter().find(|e| e.feature_id.as_deref() == Some(&self.id)).map(|e| e.message.clone())
    }

    /// Notes which bodies are not where they rest.
    fn note_movers(&mut self, bodies: &[BuiltBody]) {
        // Every rebuild hands out copies of the shapes, so those never compare the same.
        let rest: HashMap<&str, (u64, u64)> = self.rest.iter().map(|b| (b.id.as_str(), b.identity)).collect();
        for b in bodies {
            if !self.movers.contains(&b.id) && rest.get(b.id.as_str()) != Some(&b.identity) {
                self.movers.insert(b.id.clone());
            }
        }
    }

    /// The pairs that move against each other.
    fn pairs(&self, bodies: &[BuiltBody]) -> Vec<(usize, usize)> {
        let moves: Vec<bool> = bodies.iter().map(|b| self.movers.contains(&b.id)).collect();
        let of = |i: usize| (0..bodies.len()).filter(move |&j| j != i).map(move |j| (i, j));
        let one = |&(i, j): &(usize, usize)| !moves[j] || i < j;
        (0..bodies.len()).filter(|&i| moves[i]).flat_map(of).filter(one).collect()
    }

    fn key(a: &BuiltBody, b: &BuiltBody) -> (String, String) {
        if a.id < b.id {
            (a.id.clone(), b.id.clone())
        } else {
            (b.id.clone(), a.id.clone())
        }
    }

    fn passes(&self, a: &BuiltBody, b: &BuiltBody) -> bool {
        let still = |i: &str| self.beside.contains(i) && !self.movers.contains(i);
        (a.id == self.driven && still(&b.id))
            || (b.id == self.driven && still(&a.id))
            || self.pressed.get(&Self::key(a, b)).is_some_and(|d| *d > PRESSED)
    }

    /// How far a part may travel from here and still not jump over another.
    fn travel(&self, bodies: &[BuiltBody], boxes: &[[f64; 6]]) -> f64 {
        let apart = self.pairs(bodies).into_iter().filter(|&(i, j)| !self.passes(&bodies[i], &bodies[j]));
        let step = |(i, j): (usize, usize)| {
            let (a, b) = (&boxes[i], &boxes[j]);
            // Two thin parts side by side would take thousands of steps past each other.
            let least = large(a).max(large(b)) / 400.0;
            (gap(a, b).max(thin(a).min(thin(b))) / 2.0).max(least)
        };
        apart.map(step).fold(self.size / 8.0, f64::min).max(self.size / 1e5)
    }

    /// The change of the value that takes the parts `travel` mm at most, as far as the driven one tells.
    fn change(&self, bodies: &[BuiltBody], boxes: &[[f64; 6]], travel: f64) -> f64 {
        if !self.turns {
            return travel;
        }
        let (at, dir) = self.axis;
        let moving = bodies.iter().zip(boxes).filter(|(b, _)| self.movers.contains(&b.id));
        let far = moving.flat_map(|(_, b)| corners(b)).map(|c| (c - at).cross(dir).length()).fold(1e-6, f64::max);
        (travel / far).to_degrees().min(15.0)
    }

    fn look(&mut self, value: f64) -> Result<Look, JobResult> {
        self.checks += 1;
        let r = self.build(Some(value))?;
        if self.refusal(&r).is_some() {
            return Ok(Look::Stuck);
        }
        self.note_movers(&r.bodies);
        let boxes: Vec<[f64; 6]> = r.bodies.iter().map(|b| bbox(&b.shape)).collect();
        let mut near = self.pairs(&r.bodies);
        near.retain(|&(i, j)| overlap(&boxes[i], &boxes[j], -DEEP) && !self.passes(&r.bodies[i], &r.bodies[j]));
        let work = crate::par::Shared((&r.bodies, &near));
        let deep = crate::heartbeat::while_running(SLOW, || {
            crate::par::map_indexed(near.len(), move |k| {
                let (bodies, near) = work.get();
                depth(&bodies[near[k].0], &bodies[near[k].1])
            })
        });
        let mut worst: Option<(f64, usize)> = None;
        for (k, d) in deep.into_iter().enumerate().filter(|(_, d)| *d > DEEP) {
            let (a, b) = (&r.bodies[near[k].0], &r.bodies[near[k].1]);
            let key = Self::key(a, b);
            let before = match self.pressed.get(&key) {
                Some(d) => *d,
                None => {
                    let of = |id: &str| self.rest.iter().find(|b| b.id == id);
                    let d = of(&a.id).zip(of(&b.id)).map_or(0.0, |(a, b)| depth(a, b));
                    self.pressed.insert(key, d);
                    d
                }
            };
            if before <= PRESSED && d > before + DEEP && worst.is_none_or(|(w, _)| d > w) {
                worst = Some((d, k));
            }
        }
        Ok(match worst {
            Some((_, k)) => Look::Meets([near[k].0, near[k].1].map(|i| {
                let b = &r.bodies[i];
                (b.id.clone(), b.name.clone())
            })),
            None => Look::Clear(r.bodies),
        })
    }

    /// Walks one side on from where the motion starts until it ends or `late`.
    fn walk(&mut self, side: &mut Side, way: f64, from: f64, late: &dyn Fn(usize) -> bool) -> Result<(), JobResult> {
        let bound = from + way * if self.turns { TURN } else { self.size * 2.0 };
        let mut here: Option<Vec<BuiltBody>> = None;
        while !side.done && !late(self.checks) {
            if let Some(past) = side.past {
                if (past - side.at).abs() <= FINE {
                    side.at = if way > 0.0 { rounded(side.at, way).max(from) } else { rounded(side.at, way).min(from) };
                    side.done = true;
                    break;
                }
                let mid = (side.at + past) / 2.0;
                self.settle(side, mid)?;
                continue;
            }
            if (bound - side.at) * way <= 0.0 {
                (side.end, side.done) = ("free", true);
                break;
            }
            let bodies = match here.take() {
                Some(b) => b,
                None => self.build(Some(side.at))?.bodies,
            };
            let boxes: Vec<[f64; 6]> = bodies.iter().map(|b| bbox(&b.shape)).collect();
            let travel = self.travel(&bodies, &boxes);
            let step = self.change(&bodies, &boxes, travel) * side.slow;
            let next = if way > 0.0 { (side.at + step).min(bound) } else { (side.at - step).max(bound) };
            let was = side.at;
            if let Some(after) = self.settle(side, next)? {
                // A linkage's other parts can outrun the driven one.
                let ran = after.iter().zip(&bodies).filter(|(a, b)| a.id == b.id).flat_map(|(a, b)| {
                    let (a, b) = (bbox(&a.shape), bbox(&b.shape));
                    (0..6).map(move |i| (a[i] - b[i]).abs())
                });
                if ran.fold(0.0, f64::max) > travel * 2.0 && side.slow > 0.05 {
                    (side.at, side.slow) = (was, side.slow / 2.0);
                    here = Some(bodies);
                } else {
                    side.slow = f64::min(side.slow * 1.5, 1.0);
                    here = Some(after);
                }
            }
        }
        Ok(())
    }

    /// Takes `value` as clear, giving what is built there, or as past the stop.
    fn settle(&mut self, side: &mut Side, value: f64) -> Result<Option<Vec<BuiltBody>>, JobResult> {
        match self.look(value)? {
            Look::Clear(bodies) => {
                side.at = value;
                return Ok(Some(bodies));
            }
            Look::Meets(pair) => (side.end, side.pair) = ("contact", Some(pair)),
            Look::Stuck => (side.end, side.pair) = ("stuck", None),
        }
        side.past = Some(value);
        Ok(None)
    }
}

/// The body the step's value moves about a line that stays, None in a chain that does not start on the ground.
fn driven(step: &Value) -> Option<&str> {
    if step["type"] == "joint" {
        return step["moving"].as_str();
    }
    let joint = step["joints"].as_array()?.iter().find(|j| j["id"] == step["drive"])?;
    let [a, b] = [&joint["a"]["body"], &joint["b"]["body"]].map(Value::as_str);
    let ground = step["ground"].as_str();
    if b == ground {
        a
    } else {
        b.filter(|_| a == ground)
    }
}

/// To a hundredth, back toward where the motion started unless the contact is on it.
fn rounded(v: f64, way: f64) -> f64 {
    let near = (v * 100.0).round() / 100.0;
    if (near - v).abs() <= FINE * 2.0 {
        near
    } else {
        (v * way * 100.0).floor() / 100.0 * way
    }
}

/// `document`, `feature` and `field`, `value` to start from another than the step's, the last reply as `so_far` to go on
/// from it, and `budget` in milliseconds after which it answers with what it has. `done` once both sides ended.
pub fn motion_range_result(req: &Map<String, Value>, watch: &dyn Watch) -> JobResult {
    range(req, watch).map_or_else(|e| e, JobResult::Json)
}

fn range(req: &Map<String, Value>, watch: &dyn Watch) -> Result<Map<String, Value>, JobResult> {
    let start = Instant::now();
    let _beat = crate::heartbeat::install(watch.heartbeat());
    let _cancel = crate::cancel::install(watch.cancel_token());
    let id = req.get("feature").and_then(Value::as_str).unwrap_or_default();
    let field = match req.get("field").and_then(Value::as_str) {
        Some("angle") => "angle",
        Some("offset") => "offset",
        _ => return Err(error_result("`field` is offset or angle")),
    };
    let features = req.get("document").and_then(|d| d["features"].as_array());
    let found = features.and_then(|f| f.iter().position(|f| f["id"] == id).map(|i| (i, &f[i])));
    let Some((feature, step)) = found.filter(|(_, f)| f["type"] == "joint" || f["type"] == "mechanism") else {
        return Err(error_result(&format!("{id} is not a joint or a mechanism")));
    };
    // A step further down may take the driven body off its line again.
    let later = json!(features.map_or(&[][..], |f| &f[feature + 1..])).to_string();
    let held = match &step[field] {
        Value::String(name) => req["document"]["parameters"][name].as_f64(),
        v => v.as_f64(),
    };
    let mut plain = Map::new();
    plain.insert("document".into(), req["document"].clone());
    if let Some(f) = plain["document"]["features"][feature].as_object_mut() {
        f.remove("min");
        f.remove("max");
    }
    let mut s = Search {
        req: plain,
        feature,
        id: id.to_owned(),
        field,
        watch,
        rest: Vec::new(),
        axis: (DVec3::ZERO, DVec3::ZERO),
        turns: field == "angle",
        driven: driven(step).filter(|d| !later.contains(&json!(d).to_string())).unwrap_or_default().to_owned(),
        beside: HashSet::new(),
        size: 0.0,
        movers: HashSet::new(),
        pressed: HashMap::new(),
        checks: 0,
    };
    let given = req.get("value").and_then(Value::as_f64);
    let r = s.build(given)?;
    if let Some(why) = s.refusal(&r) {
        return Err(error_result(&why));
    }
    let Some(mark) = r.datum_marks.get(id) else { return Err(error_result(&format!("{id} has nothing to drive"))) };
    let vec = |k: &str| DVec3::from_array(std::array::from_fn(|i| mark[k][i].as_f64().unwrap_or(0.0)));
    s.axis = (vec("origin"), vec("dir"));
    let all = r
        .bodies
        .iter()
        .map(|b| bbox(&b.shape))
        .reduce(|a, b| std::array::from_fn(|i| if i < 3 { a[i].min(b[i]) } else { a[i].max(b[i]) }));
    s.size = all.map_or(1.0, |b| large(&b)).max(1e-3);
    let value = given.or(held).or_else(|| mark["value"].as_f64()).unwrap_or(0.0);
    s.rest = r.bodies;
    if let Some(d) = s.rest.iter().find(|b| b.id == s.driven).map(|b| bbox(&b.shape)) {
        let past = s.rest.iter().filter(|b| b.id != s.driven && passes_by(s.axis, s.turns, &d, &bbox(&b.shape)));
        s.beside = past.map(|b| b.id.clone()).collect();
    }

    let before = &req.get("so_far").cloned().unwrap_or_default();
    s.movers =
        before["movers"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect();
    for p in before["pressed"].as_array().into_iter().flatten() {
        let id = |i: usize| p[i].as_str().unwrap_or_default().to_owned();
        s.pressed.insert((id(0), id(1)), p[2].as_f64().unwrap_or(0.0));
    }
    let (mut low, mut high) = (Side::read(&before["low"], value), Side::read(&before["high"], value));
    let budget = req.get("budget").and_then(Value::as_f64).map(|ms| Duration::from_secs_f64(ms.max(0.0) / 1000.0));
    let turns = s.turns;
    // At least one look a call, or a slow document would never get anywhere.
    let due = |part: u32| {
        let by = budget.map(|b| b * part / 2);
        move |looks: usize| looks > 0 && by.is_some_and(|by| start.elapsed() > by)
    };
    if s.movers.is_empty() {
        // Which parts move is only known from a look beside the start.
        let nudge = if turns { 0.01 } else { s.size * 1e-4 };
        for v in [value + nudge, value - nudge] {
            let r = s.build(Some(v))?;
            if s.refusal(&r).is_none() {
                s.note_movers(&r.bodies);
                break;
            }
        }
    }
    s.walk(&mut high, 1.0, value, &due(1))?;
    if turns && high.end == "free" && high.done {
        (low.end, low.done) = ("free", true);
        low.at = value - TURN;
    }
    let looked = std::mem::take(&mut s.checks);
    s.walk(&mut low, -1.0, value, &due(2))?;
    let mut out = Map::new();
    out.insert("done".into(), json!(low.done && high.done));
    out.insert("value".into(), json!(value));
    out.insert("low".into(), low.wire());
    out.insert("high".into(), high.wire());
    out.insert("movers".into(), json!(s.movers));
    out.insert("pressed".into(), s.pressed.iter().map(|((a, b), d)| json!([a, b, d])).collect());
    out.insert("checks".into(), json!(s.checks + looked));
    Ok(out)
}
