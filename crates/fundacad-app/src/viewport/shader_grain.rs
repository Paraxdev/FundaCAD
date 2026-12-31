//! Solid wood and wood strands: what their nodes hold and the steps they compile to, which grain.wgsl draws.

#[cfg(test)]
#[path = "shader_grain_tests.rs"]
mod tests;

use super::*;
use crate::viewport::shader_graph::{Socket::Color, Socket::Float, Spec, POSITION};

pub(super) const TIMBER: f32 = 80.0;
const WOOD_SHADE: f32 = 81.0;
pub(super) const STRANDS: f32 = 82.0;
/// How wide a piece of the surface one sample stands for, times k.x.
pub(super) const FOOT: f32 = 83.0;
#[cfg(test)]
pub const CODES: [f32; 4] = [TIMBER, WOOD_SHADE, STRANDS, FOOT];

/// Along the part's longest side, the next one, or an axis.
pub const GRAIN_AXES: [&str; 5] = ["longestSide", "alongZ", "alongX", "alongY", "nextSide"];
/// Through the part's thinnest side, or an axis.
pub const STACK_AXES: [&str; 4] = ["shortestSide", "alongZ", "alongX", "alongY"];
/// What a wood's fibers do: lean to and fro in bands along the grain, or wave as they run.
pub const FIGURES: [&str; 2] = ["ribbon", "curly"];

const fn mm(key: &'static str, lo: f32, hi: f32, default: f32) -> (&'static str, Param) {
    (key, Param::Float { lo, hi, default })
}
const fn color(key: &'static str, c: u32) -> (&'static str, Param) {
    (key, Param::Colour(c))
}

/// The nodes of this file.
pub const SPECS: [Spec; 2] = [
    Spec {
        kind: "solidwood",
        group: "patterns",
        outputs: &[
            ("color", Color),
            ("value", Float),
            ("pores", Float),
            ("rays", Float),
            ("fiber", Float),
            ("height", Float),
            ("turn", Float),
            ("along", Float),
            ("knot", Float),
        ],
        inputs: &[POSITION],
        params: &[
            ("grain", Param::Choice(&GRAIN_AXES)),
            mm("ring", 0.05, 50.0, 3.0),
            mm("late", 0.05, 0.9, 0.32),
            mm("wander", 0.0, 4.0, 1.0),
            mm("fiber", 0.0, 1.0, 0.5),
            mm("pores", 0.0, 1.0, 0.7),
            mm("poreSize", 0.01, 5.0, 0.28),
            mm("poreSpread", 0.0, 1.0, 0.1),
            mm("rays", 0.0, 1.0, 0.3),
            mm("raySize", 0.1, 50.0, 3.0),
            mm("knots", 0.0, 1.0, 0.0),
            mm("figure", 0.0, 1.0, 0.0),
            ("figureKind", Param::Choice(&FIGURES)),
            color("colorA", 0xcfa673),
            color("colorB", 0x9c6b3c),
            color("poreColor", 0x5c3c20),
            color("rayColor", 0xdcb98a),
        ],
    },
    Spec {
        kind: "strands",
        group: "patterns",
        outputs: &[("random", Float), ("height", Float), ("fiber", Float), ("joint", Float)],
        inputs: &[POSITION],
        params: &[
            ("stack", Param::Choice(&STACK_AXES)),
            mm("length", 0.1, 500.0, 90.0),
            mm("width", 0.1, 100.0, 18.0),
            mm("thickness", 0.02, 20.0, 0.6),
            mm("turn", -3.15, 3.15, 0.0),
            mm("scatter", 0.0, 3.15, 0.8),
            mm("uneven", 0.0, 1.0, 0.7),
            mm("fiber", 0.0, 1.0, 0.5),
        ],
    },
];

/// A color param as one number, eight bits a channel.
fn packed(n: &Node, key: &str) -> f32 {
    let [r, g, b, _] = colour(n, key);
    look::srgb([r, g, b]) as f32
}

/// The axis code grain.wgsl takes for a choice, from 3 for the sides the part gives.
fn axis(n: &Node, key: &str, all: &[&str]) -> f32 {
    [3.0, 2.0, 0.0, 1.0, 4.0][all.iter().position(|a| *a == n.choice(key)).unwrap_or(0)]
}

impl<'a> Compiler<'a> {
    fn timber(&mut self, n: &Node, what: f32) -> Option<V> {
        let at = self.place_of(n)?;
        let a = self.konst([param(n, "pores"), param(n, "poreSize"), param(n, "poreSpread"), param(n, "knots")])?;
        let figure = param(n, "figure") * if n.choice("figureKind") == "curly" { -1.0 } else { 1.0 };
        let b = self.konst([param(n, "rays"), param(n, "raySize"), param(n, "fiber"), figure])?;
        let way = axis(n, "grain", &GRAIN_AXES) + 8.0 * what;
        self.pattern(at, TIMBER, Some(a), Some(b), [param(n, "ring"), param(n, "late"), param(n, "wander"), way])
    }

    /// Output `key` of a node of this file.
    pub(super) fn grain(&mut self, n: &'a Node, key: &str) -> Option<V> {
        match n.kind.as_str() {
            "solidwood" => match key {
                "color" => {
                    let v = self.timber(n, 0.0)?;
                    let k = ["colorA", "colorB", "poreColor", "rayColor"].map(|c| packed(n, c));
                    self.out(WOOD_SHADE, Some(v), None, k)
                }
                "height" => {
                    let v = self.timber(n, 0.0)?;
                    self.out(WOOD_SHADE, Some(v), None, [-1.0, 0.0, 0.0, 0.0])
                }
                "turn" | "along" | "knot" => {
                    let v = self.timber(n, 1.0)?;
                    self.channel(v, ["turn", "along", "knot"].iter().position(|k| *k == key)?)
                }
                _ => {
                    let v = self.timber(n, 0.0)?;
                    self.channel(v, ["value", "pores", "rays", "fiber"].iter().position(|k| *k == key)?)
                }
            },
            "strands" => {
                let at = self.place_of(n)?;
                let a = self.konst([param(n, "scatter"), param(n, "fiber"), param(n, "uneven"), param(n, "turn")])?;
                let way = axis(n, "stack", &STACK_AXES);
                let k = [param(n, "length"), param(n, "width"), param(n, "thickness"), way];
                let v = self.pattern(at, STRANDS, Some(a), None, k)?;
                self.channel(v, ["random", "height", "fiber", "joint"].iter().position(|k| *k == key)?)
            }
            _ => self.coords(n, key),
        }
    }
}
