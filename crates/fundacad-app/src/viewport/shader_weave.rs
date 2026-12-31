//! Woven cloth and pressed chips of thread: what their nodes hold and the steps they compile to, which weave.wgsl draws.

#[cfg(test)]
#[path = "shader_weave_tests.rs"]
mod tests;

use super::*;
use crate::viewport::shader_graph::{Socket::Color, Socket::Float, Socket::Vector, Spec, POSITION};

pub(super) const WEAVE: f32 = 70.0;
pub(super) const CHIPS: f32 = 71.0;
#[cfg(test)]
pub const CODES: [f32; 2] = [WEAVE, CHIPS];

/// As g_weave counts them.
pub const WEAVES: [&str; 4] = ["twill", "plain", "satin", "oneWay"];

const fn mm(key: &'static str, lo: f32, hi: f32, default: f32) -> (&'static str, Param) {
    (key, Param::Float { lo, hi, default })
}
const fn color(key: &'static str, c: u32) -> (&'static str, Param) {
    (key, Param::Colour(c))
}

/// The nodes of this file.
pub const SPECS: [Spec; 2] = [
    Spec {
        kind: "weave",
        group: "patterns",
        outputs: &[
            ("color", Color),
            ("value", Float),
            ("normal", Vector),
            ("turn", Float),
            ("random", Float),
            ("warp", Float),
            ("unseen", Float),
        ],
        inputs: &[POSITION],
        params: &[
            ("weave", Param::Choice(&WEAVES)),
            mm("width", 0.02, 100.0, 2.0),
            mm("strands", 0.0, 200.0, 40.0),
            mm("gap", 0.0, 0.9, 0.04),
            mm("bulge", 0.0, 1.0, 0.5),
            mm("turn", -3.15, 3.15, 0.0),
            color("colorA", 0x595a5f),
            color("colorB", 0x595a5f),
        ],
    },
    Spec {
        kind: "chips",
        group: "patterns",
        outputs: &[
            ("color", Color),
            ("value", Float),
            ("normal", Vector),
            ("turn", Float),
            ("random", Float),
            ("cover", Float),
            ("unseen", Float),
        ],
        inputs: &[POSITION],
        params: &[
            mm("length", 0.1, 500.0, 10.0),
            mm("width", 0.05, 200.0, 3.0),
            mm("strands", 0.0, 200.0, 60.0),
            mm("layers", 0.0, 10.0, 0.4),
            mm("tilt", 0.0, 1.0, 0.1),
            mm("uneven", 0.0, 1.0, 0.8),
            color("colorA", 0x0a0a0b),
            color("colorB", 0x595a5f),
        ],
    },
];

/// What each output reads: the kind of step and its channel. `color` is made of two channels.
fn from(key: &str) -> Option<(f32, usize)> {
    Some(match key {
        "value" => (0.0, 0),
        "random" => (0.0, 1),
        "warp" | "cover" => (0.0, 2),
        "turn" => (2.0, 0),
        "unseen" => (2.0, 1),
        _ => return None,
    })
}

impl<'a> Compiler<'a> {
    fn threads(&mut self, n: &Node, what: f32) -> Option<V> {
        let at = self.place_of(n)?;
        if n.kind == "chips" {
            let a = self.konst([param(n, "strands"), param(n, "tilt"), param(n, "uneven"), 0.0])?;
            let k = [param(n, "length"), param(n, "width"), param(n, "layers"), what];
            return self.pattern(at, CHIPS, Some(a), None, k);
        }
        let a = self.konst([param(n, "strands"), param(n, "bulge"), 0.0, 0.0])?;
        let weave = WEAVES.iter().position(|w| *w == n.choice("weave")).unwrap_or(0) as f32;
        self.pattern(
            at,
            WEAVE,
            Some(a),
            None,
            [param(n, "width"), param(n, "gap"), weave + 4.0 * what, param(n, "turn")],
        )
    }

    /// Output `key` of a node of this file.
    pub(super) fn weave(&mut self, n: &'a Node, key: &str) -> Option<V> {
        if !matches!(n.kind.as_str(), "weave" | "chips") {
            return self.coords(n, key);
        }
        if key == "normal" {
            return self.threads(n, 1.0);
        }
        if let Some((what, i)) = from(key) {
            let v = self.threads(n, what)?;
            return self.channel(v, i);
        }
        let v = self.threads(n, 0.0)?;
        let (kind, bright) = (self.channel(v, 2)?, self.channel(v, 3)?);
        let (a, b) = (self.konst(colour(n, "colorA"))?, self.konst(colour(n, "colorB"))?);
        if n.kind == "chips" {
            let lit = self.shaded(b, bright)?;
            return self.mix(kind, a, lit);
        }
        let own = self.mix(kind, b, a)?;
        self.shaded(own, bright)
    }

    fn shaded(&mut self, v: V, by: V) -> Option<V> {
        let black = self.konst([0.0, 0.0, 0.0, 1.0])?;
        self.mix(by, black, v)
    }
}
