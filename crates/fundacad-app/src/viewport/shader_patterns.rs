//! The built patterns: what their nodes hold and the steps they compile to, which patterns.wgsl draws.

#[cfg(test)]
#[path = "shader_patterns_tests.rs"]
pub(in crate::viewport) mod tests;

use super::*;
use crate::viewport::shader_graph::{Socket::Color, Socket::Float, Spec, FADE_WAYS, POSITION, TILE_SHAPES};

pub(super) const TILES: f32 = 60.0;
pub(super) const CELL_MORE: f32 = 61.0;
pub(super) const RANDOM: f32 = 62.0;
pub(super) const FLAKES: f32 = 63.0;
const BODY: f32 = 64.0;
pub(super) const GROWN: f32 = 65.0;
const FADE: f32 = 66.0;
#[cfg(test)]
pub const CODES: [f32; 7] = [TILES, CELL_MORE, RANDOM, FLAKES, BODY, GROWN, FADE];

/// TILES' shapes past the three of the Tiles node, as g_tile counts them.
const CHECKER: f32 = 3.0;
const DOTS: f32 = 4.0;

const fn mm(key: &'static str, lo: f32, hi: f32, default: f32) -> (&'static str, Param) {
    (key, Param::Float { lo, hi, default })
}
const TURN: (&str, Param) = mm("turn", -3.15, 3.15, 0.0);
const BLEND: (&str, Param) = mm("blend", 0.0, 1.0, 0.0);
const fn color(key: &'static str, c: u32) -> (&'static str, Param) {
    (key, Param::Colour(c))
}

/// The nodes of this file.
pub const SPECS: [Spec; 10] = [
    Spec {
        kind: "brick",
        group: "patterns",
        outputs: &[("color", Color), ("value", Float), ("random", Float), ("joint", Float)],
        inputs: &[POSITION],
        params: &[
            mm("width", 0.1, 500.0, 20.0),
            mm("height", 0.1, 500.0, 6.0),
            mm("joint", 0.0, 50.0, 1.0),
            mm("shift", 0.0, 1.0, 0.5),
            mm("rounded", 0.0, 20.0, 0.4),
            TURN,
            BLEND,
            color("colorA", 0x8f4030),
            color("colorB", 0xb5654a),
            color("jointColor", 0xb9b2a6),
        ],
    },
    Spec {
        kind: "tiles",
        group: "patterns",
        outputs: &[("color", Color), ("value", Float), ("random", Float), ("joint", Float)],
        inputs: &[POSITION],
        params: &[
            ("shape", Param::Choice(&TILE_SHAPES)),
            mm("width", 0.1, 500.0, 15.0),
            mm("height", 0.1, 500.0, 5.0),
            mm("joint", 0.0, 50.0, 0.6),
            mm("rounded", 0.0, 20.0, 0.3),
            TURN,
            BLEND,
            color("colorA", 0xd9d4ca),
            color("colorB", 0xc4bdb0),
            color("jointColor", 0x77736b),
        ],
    },
    Spec {
        kind: "checker",
        group: "patterns",
        outputs: &[("color", Color), ("value", Float)],
        inputs: &[POSITION],
        params: &[mm("width", 0.1, 500.0, 10.0), TURN, BLEND, color("colorA", 0x26282b), color("colorB", 0xe6e4df)],
    },
    Spec {
        kind: "dots",
        group: "patterns",
        outputs: &[("value", Float), ("random", Float)],
        inputs: &[POSITION],
        params: &[
            mm("spacing", 0.1, 500.0, 5.0),
            mm("diameter", 0.1, 500.0, 2.5),
            mm("shift", 0.0, 1.0, 0.0),
            mm("rounded", 0.0, 20.0, 0.0),
            TURN,
            BLEND,
        ],
    },
    Spec {
        kind: "fade",
        group: "patterns",
        outputs: &[("value", Float)],
        inputs: &[POSITION],
        params: &[
            ("way", Param::Choice(&FADE_WAYS)),
            ("axis", Param::Choice(&AXES)),
            mm("start", -250.0, 250.0, -10.0),
            mm("length", 0.1, 500.0, 20.0),
        ],
    },
    Spec {
        kind: "wood",
        group: "patterns",
        outputs: &[("color", Color), ("value", Float)],
        inputs: &[POSITION],
        params: &[
            ("axis", Param::Choice(&AXES)),
            mm("ring", 0.1, 50.0, 3.0),
            mm("wander", 0.0, 4.0, 0.8),
            mm("fiber", 0.0, 1.0, 0.5),
            color("colorA", 0xc99a62),
            color("colorB", 0x7c4c26),
        ],
    },
    Spec {
        kind: "marble",
        group: "patterns",
        outputs: &[("color", Color), ("value", Float)],
        inputs: &[POSITION],
        params: &[
            mm("scale", 0.1, 200.0, 20.0),
            mm("wander", 0.0, 4.0, 1.5),
            mm("vein", 0.02, 1.0, 0.15),
            color("colorA", 0xe9e7e2),
            color("colorB", 0x5d6066),
        ],
    },
    Spec {
        kind: "whitenoise",
        group: "patterns",
        outputs: &[("value", Float), ("color", Color)],
        inputs: &[POSITION],
        params: &[mm("scale", 0.01, 50.0, 0.5)],
    },
    Spec {
        kind: "flakes",
        group: "patterns",
        outputs: &[("value", Float), ("normal", Socket::Vector), ("unseen", Float)],
        inputs: &[POSITION],
        params: &[
            mm("scale", 0.01, 10.0, 0.3),
            mm("cover", 0.0, 1.0, 0.6),
            mm("tilt", 0.0, 1.0, 0.25),
            mm("uneven", 0.0, 1.0, 0.6),
        ],
    },
    Spec {
        kind: "bodyrandom",
        group: "vectors",
        outputs: &[("random", Float), ("center", Socket::Vector), ("size", Socket::Vector)],
        inputs: &[],
        params: &[],
    },
];

impl<'a> Compiler<'a> {
    fn tile_step(&mut self, n: &Node, shape: f32) -> Option<V> {
        let (width, height) = if shape == DOTS { ("spacing", "diameter") } else { ("width", "height") };
        let at = self.place_of(n)?;
        let s = self.konst([shape, param(n, "rounded"), param(n, "blend"), param(n, "shift")])?;
        // The node shows no height for square tiles.
        let height = if n.kind == "tiles" && shape == 0.0 { width } else { height };
        let k = [param(n, width), param(n, height), param(n, "joint"), param(n, "turn")];
        self.pattern(at, TILES, Some(s), None, k)
    }

    pub(super) fn channel(&mut self, v: V, i: usize) -> Option<V> {
        self.out(CHANNEL, Some(v), None, std::array::from_fn(|c| f32::from(u8::from(c == i))))
    }

    /// `colorB` over `colorA` by `t`.
    fn toned(&mut self, n: &Node, t: V) -> Option<V> {
        let (a, b) = (self.konst(colour(n, "colorA"))?, self.konst(colour(n, "colorB"))?);
        self.mix(t, a, b)
    }

    /// Output `key` of a node of this file.
    pub(super) fn built(&mut self, n: &'a Node, key: &str) -> Option<V> {
        let axis = [2.0, 0.0, 1.0][AXES.iter().position(|a| *a == n.choice("axis")).unwrap_or(0)];
        match n.kind.as_str() {
            "brick" | "tiles" | "checker" | "dots" => {
                let shape = match n.kind.as_str() {
                    "checker" => CHECKER,
                    "dots" => DOTS,
                    "tiles" => TILE_SHAPES.iter().position(|s| *s == n.choice("shape")).unwrap_or(0) as f32,
                    _ => 0.0,
                };
                let tile = self.tile_step(n, shape)?;
                match key {
                    "random" => self.channel(tile, 1),
                    "joint" => self.channel(tile, 2),
                    "color" if shape == CHECKER => {
                        let v = self.channel(tile, 0)?;
                        self.toned(n, v)
                    }
                    "color" => {
                        let (own, joint) = (self.channel(tile, 1)?, self.channel(tile, 2)?);
                        let own = self.toned(n, own)?;
                        let between = self.konst(colour(n, "jointColor"))?;
                        self.mix(joint, own, between)
                    }
                    _ => self.channel(tile, 0),
                }
            }
            "wood" | "marble" => {
                let at = self.place_of(n)?;
                let k = if n.kind == "wood" {
                    [param(n, "ring"), param(n, "wander"), param(n, "fiber"), axis]
                } else {
                    [param(n, "scale"), param(n, "wander"), param(n, "vein"), 4.0]
                };
                let v = self.pattern(at, GROWN, None, None, k)?;
                if key == "color" {
                    self.toned(n, v)
                } else {
                    Some(v)
                }
            }
            "whitenoise" => {
                let at = self.place_of(n)?;
                let v = self.pattern(at, RANDOM, None, None, [param(n, "scale"), 0.0, 0.0, 0.0])?;
                if key == "color" {
                    Some(v)
                } else {
                    self.channel(v, 0)
                }
            }
            "flakes" => {
                let at = self.place_of(n)?;
                let what = ["value", "normal", "unseen"].iter().position(|k| *k == key).unwrap_or(0) as f32;
                let k = [param(n, "scale"), param(n, "cover"), param(n, "tilt"), 2.0 * what + param(n, "uneven")];
                self.pattern(at, FLAKES, None, None, k)
            }
            "fade" => {
                let p = self.input(n, "position")?;
                let way = FADE_WAYS.iter().position(|w| *w == n.choice("way")).unwrap_or(0) as f32;
                self.out(FADE, Some(p), None, [axis + 4.0 * way, param(n, "length"), param(n, "start"), 0.0])
            }
            "bodyrandom" => {
                let what = ["random", "center", "size"].iter().position(|k| *k == key).unwrap_or(0) as f32;
                self.out(BODY, None, None, [what, 0.0, 0.0, 0.0])
            }
            _ => self.grain(n, key),
        }
    }

    /// The Cell pattern's random number per cell, or the rounded distance to its edge.
    pub(super) fn cell_more(&mut self, n: &Node, metric: f32, rounded: bool) -> Option<V> {
        let at = self.place_of(n)?;
        let k = [param(n, "scale"), metric, f32::from(u8::from(rounded)), 0.0];
        self.pattern(at, CELL_MORE, None, None, k)
    }
}
