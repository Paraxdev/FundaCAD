//! Calculate's operations past the first six, Remap, Color blend, the color tools and Curve: the steps they compile
//! to and, for folding known values and for the tracer's light estimate, the CPU copy of tools.wgsl.

#[cfg(test)]
#[path = "shader_tools_tests.rs"]
pub(super) mod tests;

use super::*;
use crate::viewport::shader_curve;
use crate::viewport::shader_graph::{Input, BLEND_MODES, REMAP_KINDS};

/// Calculate's and Remap's further operations, the one in k.y.
pub(super) const SHADE: f32 = 50.0;
pub(super) const BLEND: f32 = 51.0;
/// The color tools, the one in k.y.
pub(super) const COLOR: f32 = 52.0;
/// A curve's segment from the x in the header's w, folded into its dst like SEGMENT.
pub(super) const CURVE: f32 = 53.0;
pub(super) const REMAP_T: f32 = 54.0;
/// Times k.x, plus the rest of k.
pub(super) const LINEAR: f32 = 55.0;
#[cfg(test)]
pub const CODES: [f32; 6] = [SHADE, BLEND, COLOR, CURVE, REMAP_T, LINEAR];

/// What MATH counts, in graph.wgsl's g_math order.
const PLAIN: [&str; 6] = ["add", "subtract", "multiply", "min", "max", "pow"];
/// What SHADE counts, in tools.wgsl's g_calc order; past the list come a blend of two values, a hold to 0 to 1 and what
/// only scripts take.
const FURTHER: [&str; 21] = [
    "divide",
    "log",
    "sqrt",
    "absolute",
    "sign",
    "smoothmin",
    "smoothmax",
    "greater",
    "less",
    "compare",
    "round",
    "floor",
    "ceil",
    "fraction",
    "modulo",
    "wrap",
    "pingpong",
    "snap",
    "sine",
    "cosine",
    "tangent",
];
pub(super) const LERP: f32 = 21.0;
pub(super) const CLAMP: f32 = 22.0;
pub(super) const ATAN2: f32 = 23.0;
pub(super) const TRUNC: f32 = 24.0;

const INVERT: f32 = 0.0;
const HUE: f32 = 1.0;
const CONTRAST: f32 = 2.0;
const GAMMA: f32 = 3.0;

const BIG: f32 = 1e9;

/// Calculate's inputs for `op`: one for some, a third for others, and wider ranges than the first six have.
pub fn fit_math(op: &str, inputs: &mut Vec<Input>) {
    let third = match op {
        "compare" => "tolerance",
        "smoothmin" | "smoothmax" => "soft",
        "wrap" => "low",
        _ => "",
    };
    let one = matches!(
        op,
        "sqrt" | "absolute" | "sign" | "round" | "floor" | "ceil" | "fraction" | "sine" | "cosine" | "tangent"
    );
    inputs.retain(|i| match i.key {
        "a" => true,
        "b" => !one,
        key => key == third,
    });
    if PLAIN.contains(&op) {
        return;
    }
    for i in inputs.iter_mut().filter(|i| i.key == "a" || i.key == "b") {
        (i.lo, i.hi) = match op {
            "sine" | "cosine" | "tangent" => (-6.284, 6.284),
            "log" => (0.0, 100.0),
            _ => (-100.0, 100.0),
        };
        if op == "log" && i.key == "b" {
            i.default = 10.0;
        }
    }
}

impl<'a> Compiler<'a> {
    /// A step of tools.wgsl, or its value when all it reads is known.
    pub(super) fn tool(&mut self, code: f32, a: V, b: Option<V>, t: Option<V>, k: [f32; 4]) -> Option<V> {
        let known = |v: Option<V>| v.map_or(Some([0.0; 4]), |v| self.value(v));
        if let (Some(x), Some(y), Some(z)) = (self.value(a), known(b), known(t)) {
            return self.konst(eval(code, x, y, z[0], k));
        }
        self.step(Op { code, dst: None, a: Some(a), b, t, at: None, w: 0.0, k })
    }

    pub(super) fn shade(&mut self, op: f32, a: V, b: Option<V>, t: Option<V>) -> Option<V> {
        self.tool(SHADE, a, b, t, [0.0, op, 0.0, 0.0])
    }

    fn color_tool(&mut self, mode: f32, a: V, b: Option<V>, t: Option<V>) -> Option<V> {
        self.tool(COLOR, a, b, t, [0.0, mode, 0.0, 0.0])
    }

    /// The nodes of this file, None for another kind or one that does not fit.
    pub(super) fn tool_node(&mut self, n: &'a Node) -> Option<V> {
        match n.kind.as_str() {
            "math" => self.calculate(n),
            "remap" => self.remap(n),
            "blend" => {
                let (a, b, t) = (self.input(n, "a")?, self.input(n, "b")?, self.input(n, "t")?);
                let mode = BLEND_MODES.iter().position(|m| *m == n.choice("mode")).unwrap_or(0) as f32;
                self.tool(BLEND, a, Some(b), Some(t), [0.0, mode, 0.0, 0.0])
            }
            "invert" => {
                let (color, t) = (self.input(n, "color")?, self.input(n, "t")?);
                self.color_tool(INVERT, color, None, Some(t))
            }
            "huesat" => {
                let color = self.input(n, "color")?;
                let (h, s, v) = (self.input(n, "hue")?, self.input(n, "saturation")?, self.input(n, "value")?);
                let by = self.combine(h, s, v)?;
                self.color_tool(HUE, color, Some(by), None)
            }
            "brightness" => {
                let color = self.input(n, "color")?;
                let (b, c) = (self.input(n, "brightness")?, self.input(n, "contrast")?);
                self.color_tool(CONTRAST, color, Some(b), Some(c))
            }
            "gamma" => {
                let (color, g) = (self.input(n, "color")?, self.input(n, "gamma")?);
                self.color_tool(GAMMA, color, Some(g), None)
            }
            "curve" => self.curve(n),
            _ => None,
        }
    }

    fn calculate(&mut self, n: &'a Node) -> Option<V> {
        let op = n.choice("op");
        let a = self.input(n, "a")?;
        let b = if n.input("b").is_some() { Some(self.input(n, "b")?) } else { None };
        let mut t = None;
        for key in ["tolerance", "soft", "low"] {
            if n.input(key).is_some() {
                t = Some(self.input(n, key)?);
            }
        }
        let r = match PLAIN.iter().position(|o| *o == op) {
            Some(plain) => self.out(MATH, Some(a), b, [plain as f32, 0.0, 0.0, 0.0])?,
            None => {
                let further = FURTHER.iter().position(|o| *o == op)? as f32;
                self.shade(further, a, b, t)?
            }
        };
        if n.choice("clamp") == "clamped" {
            self.shade(CLAMP, r, None, None)
        } else {
            Some(r)
        }
    }

    fn remap(&mut self, n: &'a Node) -> Option<V> {
        let value = self.input(n, "value")?;
        let (from, to) = (self.input(n, "fromMin")?, self.input(n, "fromMax")?);
        let (low, high) = (self.input(n, "toMin")?, self.input(n, "toMax")?);
        let kind = REMAP_KINDS.iter().position(|k| *k == n.choice("kind")).unwrap_or(0) as f32;
        let held = f32::from(u8::from(n.choice("clamp") == "clamped"));
        let steps = param(n, "steps").round().clamp(1.0, 32.0);
        let f = self.tool(REMAP_T, value, Some(from), Some(to), [0.0, kind, steps, held])?;
        self.shade(LERP, low, Some(high), Some(f))
    }

    fn curve(&mut self, n: &'a Node) -> Option<V> {
        let x = self.input(n, "color")?;
        let points = shader_curve::points(n.text("points"));
        if let Some(v) = self.value(x) {
            let [r, g, b] = [v[0], v[1], v[2]].map(|c| shader_curve::at(&points, c));
            return self.konst([r, g, b, 1.0]);
        }
        // Its own CONST, not a shared one, since the segments fold into it.
        let r = self.fresh();
        let y = points[0].1;
        let k = [y, y, y, 1.0];
        self.emit(Op { code: CONST, dst: Some(r), a: None, b: None, t: None, at: None, w: 0.0, k })?;
        for (x0, x1, c) in shader_curve::segments(&points) {
            let k = [x1, c[1], c[2], c[3]];
            self.emit(Op { code: CURVE, dst: Some(r), a: Some(x), b: None, t: None, at: None, w: x0, k })?;
        }
        Some(r)
    }
}

type V4 = [f32; 4];

fn held(v: V4) -> V4 {
    v.map(|x| x.clamp(-BIG, BIG))
}

fn each(a: V4, b: V4, f: impl Fn(f32, f32) -> f32) -> V4 {
    std::array::from_fn(|i| f(a[i], b[i]))
}

/// g_calc of one channel.
fn calc(op: u32, a: f32, b: f32, t: f32) -> f32 {
    let none = b.abs() < 1e-9;
    let d = if none { 1.0 } else { b };
    let smooth = |x: f32, y: f32| {
        if t <= 1e-6 {
            return x.min(y);
        }
        let h = (0.5 + 0.5 * (y - x) / t).clamp(0.0, 1.0);
        y + (x - y) * h - t * h * (1.0 - h)
    };
    let angle = a.clamp(-1e5, 1e5);
    let truth = |v: bool| f32::from(u8::from(v));
    match op {
        0 if none => 0.0,
        0 => a / d,
        1 if a <= 0.0 || b <= 0.0 || (b - 1.0).abs() < 1e-6 => 0.0,
        1 => a.ln() / b.ln(),
        2 => a.max(0.0).sqrt(),
        3 => a.abs(),
        4 if a == 0.0 => 0.0,
        4 => a.signum(),
        5 => smooth(a, b),
        6 => -smooth(-a, -b),
        7 => truth(a > b),
        8 => truth(a < b),
        9 => truth((a - b).abs() <= t.max(1e-5)),
        10 => (a + 0.5).floor(),
        11 => a.floor(),
        12 => a.ceil(),
        13 => a - a.floor(),
        14 if none => 0.0,
        14 => a - d * (a / d).floor(),
        15 if (b - t).abs() < 1e-9 => t,
        15 => a - (b - t) * ((a - t) / (b - t)).floor(),
        16 if none => 0.0,
        16 => {
            let l = d.abs();
            let m = a - 2.0 * l * (a / (2.0 * l)).floor();
            l - (m - l).abs()
        }
        17 if none => a,
        17 => (a / d + 0.5).floor() * d,
        18 => angle.sin(),
        19 => angle.cos(),
        20 => {
            let c = angle.cos();
            let c = if c.abs() < 1e-4 { 1e-4 } else { c };
            (angle.sin() / c).clamp(-1e4, 1e4)
        }
        21 => a + (b - a) * t,
        22 => a.clamp(0.0, 1.0),
        23 if a == 0.0 && b == 0.0 => 0.0,
        23 => a.atan2(b),
        24 => a.trunc(),
        _ => a,
    }
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

fn hsv(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(|v| v.max(0.0));
    let hi = r.max(g.max(b));
    let d = hi - r.min(g.min(b));
    if d <= 1e-9 {
        return [0.0, 0.0, hi];
    }
    let h = if hi == r {
        (g - b) / d
    } else if hi == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [fract(h / 6.0), d / hi, hi]
}

fn rgb([h, s, v]: [f32; 3]) -> [f32; 3] {
    [1.0, 2.0 / 3.0, 1.0 / 3.0].map(|off| {
        let ramp = ((fract(h + off) * 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
        v * (1.0 + (ramp - 1.0) * s)
    })
}

fn blend(mode: u32, a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let each = |f: fn(f32, f32) -> f32| std::array::from_fn(|i| f(a[i], b[i]));
    match mode {
        1 => each(|a, b| a * b),
        2 => each(|a, b| 1.0 - (1.0 - a) * (1.0 - b)),
        3 => each(|a, b| if a > 0.5 { 1.0 - 2.0 * (1.0 - a) * (1.0 - b) } else { 2.0 * a * b }),
        4 => each(|a, b| a + b),
        5 => each(|a, b| a - b),
        6 => each(f32::min),
        7 => each(f32::max),
        8 => each(|a, b| (a - b).abs()),
        9 => each(|a, b| (1.0 - 2.0 * b) * a * a + 2.0 * b * a),
        10..=13 => {
            let (x, y) = (hsv(a), hsv(b));
            if (mode == 10 && y[1] <= 0.0) || (mode == 11 && x[1] <= 0.0) {
                return a;
            }
            rgb(match mode {
                10 => [y[0], x[1], x[2]],
                11 => [x[0], y[1], x[2]],
                12 => [y[0], y[1], x[2]],
                _ => [x[0], x[1], y[2]],
            })
        }
        _ => b,
    }
}

fn color(mode: u32, a: [f32; 3], b: V4, t: f32) -> [f32; 3] {
    match mode {
        0 => a.map(|c| c + (1.0 - c - c) * t.clamp(0.0, 1.0)),
        1 => {
            let x = hsv(a);
            rgb([x[0] + b[0], (x[1] * b[1]).clamp(0.0, 1.0), x[2] * b[2].max(0.0)])
        }
        2 => a.map(|c| (c - 0.5) * (1.0 + t).max(0.0) + 0.5 + b[0]),
        3 => a.map(|c| if c <= 0.0 { 0.0 } else { c.min(1e4).powf(b[0].clamp(0.1, 5.0)) }),
        _ => a,
    }
}

fn remap(a: f32, from: f32, to: f32, k: V4) -> f32 {
    let range = to - from;
    let u = if range.abs() < 1e-9 { 0.0 } else { (a - from) / range };
    let c = u.clamp(0.0, 1.0);
    match k[1] as u32 {
        1 => c * c * (3.0 - 2.0 * c),
        2 => {
            let n = k[2].floor().max(1.0);
            (c * (n + 1.0)).floor().min(n) / n
        }
        _ if k[3] > 0.5 => c,
        _ => u,
    }
}

/// What a step of tools.wgsl but the curve's gives, `t` the third value it reads.
pub fn eval(code: f32, a: V4, b: V4, t: f32, k: V4) -> V4 {
    let (a, b, t) = (held(a), held(b), t.clamp(-BIG, BIG));
    let three = |v: V4| [v[0], v[1], v[2]];
    let colored = |c: [f32; 3]| [c[0].max(0.0), c[1].max(0.0), c[2].max(0.0), a[3]];
    held(match code {
        SHADE => each(a, b, |a, b| calc(k[1] as u32, a, b, t)),
        BLEND => {
            let (x, f) = (three(a), blend(k[1] as u32, three(a), three(b)));
            colored(std::array::from_fn(|i| x[i] + (f[i] - x[i]) * t.clamp(0.0, 1.0)))
        }
        COLOR => colored(color(k[1] as u32, three(a), b, t)),
        REMAP_T => each(a, b, |a, b| remap(a, b, t, k)),
        LINEAR => [a[0] * k[0] + k[1], a[1] * k[0] + k[2], a[2] * k[0] + k[3], a[3]],
        _ => a,
    })
}

/// A CURVE step: the value so far and the input, from `x0` to the segment in `k`.
pub fn curve_step(so_far: V4, a: V4, x0: f32, k: V4) -> V4 {
    std::array::from_fn(|i| match i {
        3 => so_far[3],
        _ => shader_curve::step(so_far[i], a[i], x0, k[0], k[1], k[2], k[3]),
    })
}
