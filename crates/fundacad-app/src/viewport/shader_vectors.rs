//! The nodes that make and change vectors, the Switch, and the place a pattern is drawn at when something is wired
//! into its Position.

#[cfg(test)]
#[path = "shader_vectors_tests.rs"]
mod tests;

use glam::{EulerRot, Quat};

use super::*;
use crate::viewport::shader_graph::{SWITCH_INPUTS, VECTOR_OPS};

/// Moves the place the patterns after it are drawn at, or back to the surface point.
pub(in crate::viewport) const AT: f32 = 30.0;
/// The surface point in mm, k.x 1 from the middle of the body's box.
pub(super) const PLACE: f32 = 31.0;
pub(super) const VIEW: f32 = 32.0;
pub(super) const VECTOR: f32 = 33.0;
const ROTATE: f32 = 34.0;
pub(super) const CHOOSE: f32 = 35.0;
const COMBINE: f32 = 36.0;
/// A vector as a normal, kept on the side the surface faces.
const NORMAL: f32 = 37.0;
/// Down to a layer under the surface, what is drawn at the surface point after it lies there.
pub(in crate::viewport) const SINK: f32 = 38.0;
#[cfg(test)]
pub const CODES: [f32; 9] = [AT, PLACE, VIEW, VECTOR, ROTATE, CHOOSE, COMBINE, NORMAL, SINK];

/// VECTOR's kinds, as graph.wgsl's g_vector counts them.
const DOT: f32 = 0.0;
pub(super) const CROSS: f32 = 1.0;
const LENGTH: f32 = 2.0;
pub(super) const NORMALIZE: f32 = 3.0;
const REFLECT: f32 = 4.0;
const TURN: f32 = 5.0;

const ADD: f32 = 0.0;
const SUBTRACT: f32 = 1.0;
const MULTIPLY: f32 = 2.0;

const ONES: [f32; 4] = [1.0; 4];

/// The ops that sample a pattern or a picture at the place AT sets.
fn placed(op: &Op) -> bool {
    let code = op.code;
    // A script's random numbers take their cell from a value instead.
    let cell_given = code == patterns::RANDOM && op.k[1] > 0.5;
    [NOISE, VORONOI, WAVE, SCRATCHES, BRUSHED, NOISE_KIND, CELLS, PICTURE].contains(&code)
        || !cell_given
            && [patterns::TILES, patterns::CELL_MORE, patterns::RANDOM, patterns::FLAKES, patterns::GROWN]
                .contains(&code)
        || [grain::TIMBER, grain::STRANDS].contains(&code)
        || [weave::WEAVE, weave::CHIPS].contains(&code)
}

/// Whether the step is drawn in the layer it is taken for. One at a place of its own has the depth in the place.
pub(super) fn sinks(op: &Op) -> bool {
    placed(op) && op.at.is_none() || [PLACE, coords::FROM, coords::PROJECT].contains(&op.code)
}

fn three(n: &Node, base: &str) -> [f32; 3] {
    ["X", "Y", "Z"].map(|axis| param(n, &format!("{base}{axis}")))
}

/// The inverse of a Mapping node's turn, what carries the surface to where the pattern lies unturned.
fn turned_back(n: &Node) -> Quat {
    let [x, y, z] = three(n, "turn");
    Quat::from_euler(EulerRot::ZYX, z, y, x).conjugate()
}

/// The steps with an AT before each one drawn at another place than the step before it, and a SINK before each one in
/// another layer, `lens` being the index of what lies over them.
pub(super) fn place_steps(steps: Vec<&Op>, laid: &HashMap<V, Laid>, sunk: &HashMap<V, V>, lens: f32) -> Vec<Op> {
    let (mut now, mut deep) = (None, None);
    let mut out = Vec::with_capacity(steps.len());
    for op in steps {
        let mut op = op.clone();
        let to = op.dst.and_then(|v| sunk.get(&v)).copied();
        if sinks(&op) && to != deep {
            deep = to;
            now = None;
            let k = [f32::from(u8::from(to.is_some())), lens, 0.0, 0.0];
            out.push(Op { code: SINK, dst: None, a: to, b: None, t: None, at: None, w: 0.0, k });
        }
        if placed(&op) && op.at != now {
            now = op.at;
            let Laid { turn: [x, y, z], face } = now.and_then(|v| laid.get(&v)).copied().unwrap_or_default();
            let k = [f32::from(u8::from(now.is_some()) + u8::from(face.is_some())), x, y, z];
            out.push(Op { code: AT, dst: None, a: now, b: face, t: None, at: None, w: 0.0, k });
        }
        op.at = None;
        out.push(op);
    }
    out
}

impl<'a> Compiler<'a> {
    /// What feeds the pattern's Position, None where it is drawn at the surface point as without a wire.
    /// A picture counts from the middle of the body, so every place behind its Position does too.
    pub(super) fn place_of(&mut self, n: &Node) -> Option<Option<V>> {
        if self.source(n, "position").is_none() {
            return Some(None);
        }
        let outer = std::mem::replace(&mut self.from_body, n.kind == "picture");
        let v = self.input(n, "position");
        let own = f32::from(u8::from(std::mem::replace(&mut self.from_body, outer)));
        let v = v?;
        let plain = self.ops.iter().any(|op| op.dst == Some(v) && op.code == PLACE && op.k[0] == own);
        if plain {
            return Some(None);
        }
        let turn = self.turn_behind(n, "position", 0);
        let turn = if turn.w < 0.0 { -turn } else { turn };
        let face = match self.projection_behind(n, "position", &mut HashSet::new()) {
            Some(p) => Some(self.projected(p, true)?),
            None => None,
        };
        self.laid.insert(v, Laid { turn: turn.xyz().to_array(), face });
        Some(Some(v))
    }

    /// The Projection node a pattern's place comes from, through the nodes that move it or take it apart on the way.
    fn projection_behind(&self, n: &Node, key: &str, seen: &mut HashSet<&'a str>) -> Option<&'a Node> {
        let src = self.source(n, key).filter(|s| seen.insert(&s.id))?;
        let through = matches!(src.kind.as_str(), "mapping" | "vectormath" | "split" | "combine" | "math" | "switch");
        if src.kind == "projection" {
            return Some(src);
        }
        let mut inputs = src.inputs().into_iter().filter(|_| through);
        inputs.find_map(|i| self.projection_behind(src, i.key, seen))
    }

    /// The turn the Mapping nodes behind `key` give a pattern's place, through what is added to it on the way.
    fn turn_behind(&self, n: &Node, key: &str, deep: usize) -> Quat {
        let Some(src) = self.source(n, key).filter(|_| deep < 32) else { return Quat::IDENTITY };
        match (src.kind.as_str(), src.choice("op")) {
            ("mapping", _) => turned_back(src) * self.turn_behind(src, "position", deep + 1),
            ("vectormath", "add" | "subtract") => {
                let a = self.turn_behind(src, "a", deep + 1);
                if a == Quat::IDENTITY {
                    self.turn_behind(src, "b", deep + 1)
                } else {
                    a
                }
            }
            _ => Quat::IDENTITY,
        }
    }

    /// A pattern's step, drawn at `at`.
    pub(super) fn pattern(&mut self, at: Option<V>, code: f32, a: Option<V>, b: Option<V>, k: [f32; 4]) -> Option<V> {
        self.step(Op { code, dst: None, a, b, t: None, at, w: 0.0, k })
    }

    fn math(&mut self, op: f32, a: V, b: V) -> Option<V> {
        self.out(MATH, Some(a), Some(b), [op, 0.0, 0.0, 0.0])
    }

    fn vector(&mut self, op: f32, a: V, b: Option<V>) -> Option<V> {
        self.out(VECTOR, Some(a), b, [0.0, op, 0.0, 0.0])
    }

    /// The normal wired into input `key` of the Material node `p`. A normal map is one already, and without a
    /// vector step it draws in the tracer's faster kernel.
    pub(super) fn normal(&mut self, p: &Node, key: &str) -> Option<V> {
        let v = self.input(p, key)?;
        if self.source(p, key).is_some_and(|s| s.kind == "picture") {
            return Some(v);
        }
        self.out(NORMAL, Some(v), None, [0.0; 4])
    }

    pub(super) fn length(&mut self, a: V) -> Option<V> {
        self.vector(LENGTH, a, None)
    }

    fn surface_point(&mut self, from_body: bool) -> Option<V> {
        self.out(PLACE, None, None, [f32::from(u8::from(from_body || self.from_body)), 0.0, 0.0, 0.0])
    }

    /// What input `key` of `n` holds without a wire.
    pub(super) fn unplugged(&mut self, n: &Node, key: &str) -> Option<V> {
        let Some(input) = n.input(key) else { return self.konst([0.0; 4]) };
        match (input.socket, n.kind.as_str()) {
            (Socket::Vector, "vectormath" | "switch") => {
                let [x, y, z] = three(n, key);
                self.konst([x, y, z, 1.0])
            }
            (Socket::Vector, "mapping" | "split") => self.surface_point(false),
            (Socket::Vector, "fade") => self.surface_point(true),
            (Socket::Color, _) => {
                let c = shader_graph::colour_param(n, &shader_graph::colour_key(key), shader_graph::UNPLUGGED);
                self.konst(look::linear(c, 1.0))
            }
            (Socket::Vector, _) => self.konst([0.0; 4]),
            _ => self.konst([n.number(key, input.default); 4]),
        }
    }

    /// Output `key` of a node of this file, None for another kind.
    pub(super) fn vector_output(&mut self, n: &'a Node, key: &str) -> Option<V> {
        match n.kind.as_str() {
            "position" if matches!(key, "world" | "body") => self.surface_point(key == "body"),
            "direction" if key == "view" => self.out(VIEW, None, None, [0.0; 4]),
            "direction" if key == "reflection" => {
                let (v, n) = (self.out(VIEW, None, None, [0.0; 4])?, self.out(FACING, None, None, [0.0; 4])?);
                let away = self.vector(REFLECT, v, Some(n))?;
                self.scaled(away, -1.0)
            }
            "direction" => self.out(FACING, None, None, [0.0; 4]),
            "split" => {
                let v = self.input(n, "vector")?;
                let one = |on: bool| f32::from(u8::from(on));
                self.out(CHANNEL, Some(v), None, [one(key == "x"), one(key == "y"), one(key == "z"), 0.0])
            }
            "combine" => {
                let [x, y, z] = [self.input(n, "x")?, self.input(n, "y")?, self.input(n, "z")?];
                self.combine(x, y, z)
            }
            "mapping" => self.mapping(n),
            "vectormath" => self.vector_math(n),
            "switch" => self.switch(n),
            script::SCRIPT => self.script(n, key),
            _ => self.built(n, key),
        }
    }

    pub(super) fn combine(&mut self, x: V, y: V, z: V) -> Option<V> {
        if let [Some(x), Some(y), Some(z)] = [x, y, z].map(|v| self.value(v)) {
            return self.konst([x[0], y[0], z[0], 1.0]);
        }
        self.three_way(COMBINE, x, y, z, 0.0)
    }

    pub(super) fn three_way(&mut self, code: f32, a: V, b: V, t: V, k: f32) -> Option<V> {
        let k = [0.0, k, 0.0, 0.0];
        self.step(Op { code, dst: None, a: Some(a), b: Some(b), t: Some(t), at: None, w: 0.0, k })
    }

    /// The place that shows a pattern moved, turned about X then Y then Z, and made larger, the place undone.
    fn mapping(&mut self, n: &'a Node) -> Option<V> {
        let mut v = self.input(n, "position")?;
        let [x, y, z] = three(n, "move");
        if [x, y, z] != [0.0; 3] {
            let by = self.konst([x, y, z, 0.0])?;
            v = self.math(SUBTRACT, v, by)?;
        }
        if three(n, "turn") != [0.0; 3] {
            v = self.out(ROTATE, Some(v), None, turned_back(n).to_array())?;
        }
        let [x, y, z] = three(n, "scale").map(|s| 1.0 / if s.abs() < 0.001 { 0.001 } else { s });
        if [x, y, z] != [1.0; 3] {
            let by = self.konst([x, y, z, 1.0])?;
            v = self.math(MULTIPLY, v, by)?;
        }
        Some(v)
    }

    fn vector_math(&mut self, n: &'a Node) -> Option<V> {
        let a = self.input(n, "a")?;
        let op = n.choice("op");
        debug_assert!(VECTOR_OPS.contains(&op));
        match op {
            "scale" => {
                let t = self.input(n, "t")?;
                return self.math(MULTIPLY, a, t);
            }
            "length" => return self.length(a),
            "normalize" => return self.vector(NORMALIZE, a, None),
            _ => {}
        }
        let b = self.input(n, "b")?;
        match op {
            "subtract" => self.math(SUBTRACT, a, b),
            "multiply" => self.math(MULTIPLY, a, b),
            "dot" => self.vector(DOT, a, Some(b)),
            "cross" => self.vector(CROSS, a, Some(b)),
            "distance" => {
                let d = self.math(SUBTRACT, a, b)?;
                self.length(d)
            }
            "reflect" => self.vector(REFLECT, a, Some(b)),
            "turnabout" => {
                let t = self.input(n, "angle")?;
                self.three_way(VECTOR, a, b, t, TURN)
            }
            _ => self.math(ADD, a, b),
        }
    }

    /// The input a whole number names, the nearest one when it is past either end.
    fn switch(&mut self, n: &'a Node) -> Option<V> {
        let count = n.switch_count();
        let pick = self.input(n, "pick")?;
        if let Some([p, ..]) = self.value(pick) {
            let i = ((p + 0.5).floor().max(1.0) as usize).min(count);
            return self.input(n, SWITCH_INPUTS[i - 1]);
        }
        let mut v = self.input(n, SWITCH_INPUTS[0])?;
        for (i, key) in SWITCH_INPUTS.iter().enumerate().take(count).skip(1) {
            let next = self.input(n, key)?;
            if next != v {
                v = self.three_way(CHOOSE, v, next, pick, (i + 1) as f32)?;
            }
        }
        Some(v)
    }

    /// A vector as colors to look at: a direction from -1 to 1, a place over the 20 mm the preview shows.
    pub(super) fn seen(&mut self, n: &Node, v: V) -> Option<V> {
        let half = match n.kind.as_str() {
            "combine" => return Some(v),
            "direction" | "flakes" | "weave" | "chips" => 0.5,
            "vectormath" if n.choice("op") == "normalize" => 0.5,
            script::SCRIPT if !script::gives_place(n) => 0.5,
            _ => 0.05,
        };
        let (half, middle) = (self.konst([half; 4])?, self.konst([0.5; 4])?);
        let v = self.math(MULTIPLY, v, half)?;
        self.math(ADD, v, middle)
    }

    pub(super) fn scaled(&mut self, v: V, by: f32) -> Option<V> {
        let by = self.konst([by; 4])?;
        self.math(MULTIPLY, v, by)
    }
}

/// VECTOR of known values, None for the turn, which reads a third.
pub fn fold_vector(op: f32, a: [f32; 4], b: [f32; 4]) -> Option<[f32; 4]> {
    let (a, b) = (glam::Vec3::from_slice(&a), glam::Vec3::from_slice(&b));
    let v = if op == DOT {
        return Some([a.dot(b); 4]);
    } else if op == LENGTH {
        return Some([a.length(); 4]);
    } else if op == CROSS {
        a.cross(b)
    } else if op == NORMALIZE {
        a / a.length().max(1e-9)
    } else if op == REFLECT {
        a - 2.0 * a.dot(axis(b)) * axis(b)
    } else {
        return None;
    };
    Some(v.extend(ONES[3]).to_array())
}

fn axis(b: glam::Vec3) -> glam::Vec3 {
    if b.length() < 1e-6 {
        glam::Vec3::Z
    } else {
        b.normalize()
    }
}
