//! A material's node graph, the `surfaceGraph` key of its library entry: `{nodes: [{id, type, params, in, x, y,
//! muted, label}], output, frames}`. `in` maps an input to the node that feeds it, `id:output` past its first output
//! (shader_outputs.rs). The Material node holds no params, its unlinked inputs are the material's own fields. Without
//! a graph a material reads as that node wired to the Material Output, and a graph edited back to that shape leaves
//! the entry.

#[cfg(test)]
#[path = "shader_graph_tests.rs"]
mod tests;

use std::collections::{BTreeMap, HashSet};

use serde_json::{json, Map, Value};

use super::material::{Colour, Field, Finish, Flag};
use super::shader_frames::{Frame, FRAMES_KEY};
use super::shader_program::{coords, grain, patterns, script, weave};

pub const GRAPH_KEY: &str = "surfaceGraph";
pub const PRINCIPLED: &str = "principled";
pub const OUTPUT: &str = "output";
/// Two materials blended by an amount.
pub const MIX_MATERIALS: &str = "mixmaterials";
/// Another material of the library as a whole, `last` its look when it was deleted from there.
pub const LIBRARY: &str = "librarymaterial";
/// One material over another with a depth between them, and a material of the graph's own to use in one.
pub const LAYER: &str = "layer";
pub const SURFACE: &str = "surface";
/// Moves the drawn surface, the model stays as it is.
pub const DISPLACEMENT: &str = "displacement";
/// A point a wire passes through, see shader_reroute.rs.
pub const REROUTE: &str = "reroute";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Socket {
    Float,
    /// A number that counts, rounded where it is used.
    Whole,
    Color,
    /// Three numbers: a place in mm or a direction.
    Vector,
    /// How the surface is tilted, what a Bump gives and the Material node takes.
    Normal,
    /// How far the surface moves out, what a Displacement gives and the Material node takes.
    Height,
    Shader,
    /// On or off, which no output gives, so the row has no socket.
    Switch,
}

/// How a link turns its source's value into what the input takes, when the two sockets differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Convert {
    Same,
    /// A value read as a grey colour.
    Gray,
    /// A colour read as its luminance.
    Luminance,
    /// A value or a colour read as a height that bumps or moves the surface, as a Bump or a Displacement node at its
    /// defaults would.
    Height,
    /// A value read as a vector with that number along each axis.
    Fill,
    /// A vector read as its length.
    Length,
    /// The numbers kept, read as the other kind.
    AsIs,
    /// A value rounded to the nearest whole number.
    Round,
}

/// The conversion a `from` output into a `to` input goes through, None for a link that makes no sense.
pub fn conversion(from: Socket, to: Socket) -> Option<Convert> {
    use Socket::*;
    Some(match (from, to) {
        (a, b) if a == b => Convert::Same,
        (Float | Whole, Color) => Convert::Gray,
        (Color, Float | Whole) => Convert::Luminance,
        (Float | Whole | Color, Normal | Height) => Convert::Height,
        (Float | Whole, Vector) => Convert::Fill,
        (Vector, Float | Whole) => Convert::Length,
        (Color, Vector) | (Vector, Color | Normal) | (Whole, Float) => Convert::AsIs,
        (Float, Whole) => Convert::Round,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Param {
    Float {
        lo: f32,
        hi: f32,
        default: f32,
    },
    /// A number in steps of 1.
    Whole {
        lo: f32,
        hi: f32,
        default: f32,
    },
    Colour(u32),
    Choice(&'static [&'static str]),
    Stops,
    /// The Curve node's points, see shader_curve.rs.
    Curve,
    /// A file in the blob store by its hash, its name in the `name` param.
    Picture,
    /// Another material of the library, by its id.
    Material,
    /// The source of a Script node, see shader_script.rs.
    Code,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    pub key: &'static str,
    pub socket: Socket,
    /// Range and default of an unlinked float input, kept in the node's params under its key.
    pub lo: f32,
    pub hi: f32,
    pub default: f32,
}

const fn float(key: &'static str, lo: f32, hi: f32, default: f32) -> Input {
    Input { key, socket: Socket::Float, lo, hi, default }
}

const fn switch(key: &'static str, on: bool) -> Input {
    Input { key, socket: Socket::Switch, lo: 0.0, hi: 1.0, default: if on { 1.0 } else { 0.0 } }
}

/// Where a pattern is drawn, the surface point without a wire.
pub(super) const POSITION: Input = typed("position", Socket::Vector);

const fn typed(key: &'static str, socket: Socket) -> Input {
    Input { key, socket, lo: 0.0, hi: 1.0, default: 0.0 }
}

pub struct Spec {
    pub kind: &'static str,
    /// The part of the source picker it stands in, named by `shader.group.<key>`.
    pub group: &'static str,
    /// What the node gives, each output's key and socket. Links that name no output mean the first one.
    pub outputs: &'static [(&'static str, Socket)],
    pub inputs: &'static [Input],
    pub params: &'static [(&'static str, Param)],
}

impl Spec {
    pub fn output(&self) -> Option<Socket> {
        self.outputs.first().map(|o| o.1)
    }
}

/// Calculate's operations in the order its list shows them, under the names of [`MATH_GROUPS`].
pub const MATH_OPS: [&str; 27] = [
    "add",
    "subtract",
    "multiply",
    "divide",
    "pow",
    "log",
    "sqrt",
    "absolute",
    "sign",
    "min",
    "max",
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
/// Each group's name and how many of [`MATH_OPS`] it holds.
pub const MATH_GROUPS: [(&str, usize); 4] = [("arithmetic", 9), ("compare", 7), ("rounding", 8), ("angle", 3)];
/// Whether a result is held to 0 to 1.
pub const CLAMPS: [&str; 2] = ["unclamped", "clamped"];
pub const REMAP_KINDS: [&str; 3] = ["linear", "smooth", "stepped"];
/// Color blend's modes, in tools.wgsl's g_blend order.
pub const BLEND_MODES: [&str; 14] = [
    "mix",
    "multiply",
    "screen",
    "overlay",
    "add",
    "subtract",
    "darken",
    "lighten",
    "difference",
    "softlight",
    "hue",
    "saturation",
    "color",
    "value",
];
const COLOR_IN: Input = typed("color", Socket::Color);
const COLOR_OUT: &[(&str, Socket)] = &[("color", Socket::Color)];
/// The Noise pattern's choices, the first of each what a node stored without it draws.
pub const NOISE_DIMS: [&str; 3] = ["3d", "2d", "4d"];
pub const NOISE_KINDS: [&str; 5] = ["fractal", "multifractal", "ridged", "hybrid", "hetero"];
pub const CELL_METRICS: [&str; 3] = ["straight", "block", "axis"];
pub const CELL_FEATURES: [&str; 5] = ["nearest", "second", "edge", "smooth", "rounded"];
pub const TILE_SHAPES: [&str; 3] = ["square", "hexagon", "herringbone"];
/// Along the axis, out from the middle, and out from the line the axis is.
pub const FADE_WAYS: [&str; 3] = ["linear", "ball", "tube"];
/// The wave's shapes: straight bands, or rings around the grain axis that show on its end faces too.
pub const WAVE_PROFILES: [&str; 2] = ["bands", "rings"];
/// The edges an Edge node measures to: sharp or slightly rounded ones, or the corners two faces meet in.
pub const EDGE_SIDES: [&str; 2] = ["outer", "inner"];
const PATTERN: &[(&str, Param)] = &[
    ("scale", Param::Float { lo: 0.1, hi: 50.0, default: 2.0 }),
    ("angle", Param::Float { lo: 0.0, hi: 3.15, default: 0.0 }),
];
/// The wave's rows, its warp bending the bands as wood grain meanders.
const WAVE: &[(&str, Param)] = &[
    ("profile", Param::Choice(&WAVE_PROFILES)),
    ("scale", Param::Float { lo: 0.1, hi: 50.0, default: 2.0 }),
    ("angle", Param::Float { lo: 0.0, hi: 3.15, default: 0.0 }),
    ("distortion", Param::Float { lo: 0.0, hi: 10.0, default: 0.0 }),
];
pub const PICTURE_USES: [&str; 3] = ["asColor", "asData", "asNormal"];
/// "own" goes by the texture coordinates of an imported mesh and falls back to the box where a body has none.
pub const PROJECTIONS: [&str; 7] = ["box", "flat", "cylinder", "sphere", "decalPlus", "decalMinus", "own"];
/// The Projection node's, "fromView" laid on as a projector at the camera would.
pub const PLACE_PROJECTIONS: [&str; 5] = ["box", "flat", "cylinder", "sphere", "fromView"];
/// The way a flat picture is thrown, or the line a cylinder and a sphere turn around.
pub const AXES: [&str; 3] = ["alongZ", "alongX", "alongY"];
pub const REPEATS: [&str; 3] = ["tile", "mirror", "once"];
pub const PIXELS: [&str; 2] = ["smooth", "sharp"];
const PICTURE: &[(&str, Param)] = &[
    ("image", Param::Picture),
    ("use", Param::Choice(&PICTURE_USES)),
    ("projection", Param::Choice(&PROJECTIONS)),
    ("axis", Param::Choice(&AXES)),
    ("width", Param::Float { lo: 0.1, hi: 500.0, default: 50.0 }),
    ("turn", Param::Float { lo: -3.15, hi: 3.15, default: 0.0 }),
    ("offsetX", Param::Float { lo: -250.0, hi: 250.0, default: 0.0 }),
    ("offsetY", Param::Float { lo: -250.0, hi: 250.0, default: 0.0 }),
    ("tilesX", Param::Float { lo: -1000.0, hi: 1000.0, default: 1.0 }),
    ("tilesY", Param::Float { lo: -1000.0, hi: 1000.0, default: 1.0 }),
    ("shiftX", Param::Float { lo: -1.0, hi: 1.0, default: 0.0 }),
    ("shiftY", Param::Float { lo: -1.0, hi: 1.0, default: 0.0 }),
    ("repeat", Param::Choice(&REPEATS)),
    ("pixels", Param::Choice(&PIXELS)),
    ("blend", Param::Float { lo: 0.0, hi: 1.0, default: 0.2 }),
    ("strength", Param::Float { lo: 0.0, hi: 2.0, default: 1.0 }),
];
pub const VECTOR_OPS: [&str; 11] =
    ["add", "subtract", "multiply", "scale", "dot", "cross", "length", "distance", "normalize", "reflect", "turnabout"];
/// What a Switch passes on.
pub const SWITCH_KINDS: [&str; 3] = ["asValue", "asColor", "asVector"];
pub const SWITCH_INPUTS: [&str; 6] = ["i1", "i2", "i3", "i4", "i5", "i6"];
/// The color of a color input of any node but the Material before one is set.
pub const UNPLUGGED: u32 = 0x808080;
pub(super) const fn along(key: &'static str) -> (&'static str, Param) {
    (key, Param::Float { lo: -250.0, hi: 250.0, default: 0.0 })
}
/// The three numbers of each vector input of the Switch.
const SWITCH_VECTORS: [[&str; 3]; 6] = [
    ["i1X", "i1Y", "i1Z"],
    ["i2X", "i2Y", "i2Z"],
    ["i3X", "i3Y", "i3Z"],
    ["i4X", "i4Y", "i4Z"],
    ["i5X", "i5Y", "i5Z"],
    ["i6X", "i6Y", "i6Z"],
];
const SWITCH: [(&str, Param); 20] = {
    let mut out = [("kind", Param::Choice(&SWITCH_KINDS)); 20];
    out[1] = ("count", Param::Whole { lo: 2.0, hi: 6.0, default: 2.0 });
    let mut i = 2;
    while i < out.len() {
        out[i] = along(SWITCH_VECTORS[(i - 2) / 3][(i - 2) % 3]);
        i += 1;
    }
    out
};
const fn turn(key: &'static str) -> (&'static str, Param) {
    (key, Param::Float { lo: -3.15, hi: 3.15, default: 0.0 })
}
const fn larger(key: &'static str) -> (&'static str, Param) {
    (key, Param::Float { lo: 0.01, hi: 50.0, default: 1.0 })
}
const MAPPING: &[(&str, Param)] = &[
    along("moveX"),
    along("moveY"),
    along("moveZ"),
    turn("turnX"),
    turn("turnY"),
    turn("turnZ"),
    larger("scaleX"),
    larger("scaleY"),
    larger("scaleZ"),
];
const STOPS: &str = "0:#000000;1:#ffffff";

const SPECS: [Spec; 38] = [
    Spec {
        kind: PRINCIPLED,
        group: "surface",
        outputs: &[("surface", Socket::Shader)],
        inputs: &PRINCIPLED_INPUTS,
        params: &[],
    },
    Spec { kind: OUTPUT, group: "surface", outputs: &[], inputs: &[typed("surface", Socket::Shader)], params: &[] },
    Spec {
        kind: "noise",
        group: "patterns",
        outputs: &[("value", Socket::Float)],
        inputs: &[float("w", -10.0, 10.0, 0.0), POSITION],
        params: &[
            ("dims", Param::Choice(&NOISE_DIMS)),
            ("kind", Param::Choice(&NOISE_KINDS)),
            ("scale", Param::Float { lo: 0.1, hi: 50.0, default: 2.0 }),
            ("detail", Param::Float { lo: 0.0, hi: 15.0, default: 2.0 }),
            ("roughness", Param::Float { lo: 0.0, hi: 1.0, default: 0.5 }),
            ("lacunarity", Param::Float { lo: 1.0, hi: 6.0, default: 2.0 }),
            ("offset", Param::Float { lo: 0.0, hi: 2.0, default: 1.0 }),
            ("gain", Param::Float { lo: 0.0, hi: 4.0, default: 2.0 }),
            ("distortion", Param::Float { lo: 0.0, hi: 10.0, default: 0.0 }),
        ],
    },
    Spec {
        kind: "voronoi",
        group: "patterns",
        outputs: &[("value", Socket::Float), ("random", Socket::Float)],
        inputs: &[POSITION],
        params: &[
            ("metric", Param::Choice(&CELL_METRICS)),
            ("feature", Param::Choice(&CELL_FEATURES)),
            ("scale", Param::Float { lo: 0.1, hi: 50.0, default: 2.0 }),
        ],
    },
    Spec { kind: "wave", group: "patterns", outputs: &[("value", Socket::Float)], inputs: &[POSITION], params: WAVE },
    Spec {
        kind: "scratches",
        group: "patterns",
        outputs: &[("value", Socket::Float)],
        inputs: &[POSITION],
        params: PATTERN,
    },
    Spec {
        kind: "brushed",
        group: "patterns",
        outputs: &[("value", Socket::Float)],
        inputs: &[POSITION],
        params: PATTERN,
    },
    Spec {
        kind: "picture",
        group: "patterns",
        outputs: &[
            ("color", Socket::Color),
            ("value", Socket::Float),
            ("alpha", Socket::Float),
            ("normal", Socket::Vector),
        ],
        inputs: &[POSITION],
        params: PICTURE,
    },
    Spec {
        kind: "fresnel",
        group: "edges",
        outputs: &[("value", Socket::Float)],
        inputs: &[],
        params: &[("power", Param::Float { lo: 0.1, hi: 10.0, default: 5.0 })],
    },
    Spec {
        kind: "edge",
        group: "edges",
        outputs: &[("value", Socket::Float)],
        inputs: &[float("breakup", 0.0, 1.0, 1.0)],
        params: &[
            ("side", Param::Choice(&EDGE_SIDES)),
            ("width", Param::Float { lo: 0.1, hi: 20.0, default: 1.0 }),
            ("softness", Param::Float { lo: 0.0, hi: 1.0, default: 0.5 }),
        ],
    },
    Spec {
        kind: "occlusion",
        group: "edges",
        outputs: &[("value", Socket::Float)],
        inputs: &[],
        params: &[("reach", Param::Float { lo: 0.1, hi: 50.0, default: 5.0 })],
    },
    Spec {
        kind: "colorramp",
        group: "colour",
        outputs: &[("color", Socket::Color)],
        inputs: &[float("t", 0.0, 1.0, 0.5)],
        params: &[("stops", Param::Stops)],
    },
    Spec {
        kind: "ramp",
        group: "colour",
        outputs: &[("color", Socket::Color)],
        inputs: &[float("t", 0.0, 1.0, 0.5)],
        params: &[("colorA", Param::Colour(0x000000)), ("colorB", Param::Colour(0xffffff))],
    },
    Spec {
        kind: "mix",
        group: "colour",
        outputs: &[("value", Socket::Float)],
        inputs: &[float("t", 0.0, 1.0, 0.5), float("a", 0.0, 1.0, 0.0), float("b", 0.0, 1.0, 1.0)],
        params: &[],
    },
    Spec {
        kind: "math",
        group: "maths",
        outputs: &[("value", Socket::Float)],
        inputs: &[
            float("a", 0.0, 1.0, 0.5),
            float("b", 0.0, 1.0, 0.5),
            float("tolerance", 0.0, 1.0, 0.01),
            float("soft", 0.0, 1.0, 0.1),
            float("low", -100.0, 100.0, 0.0),
        ],
        params: &[("op", Param::Choice(&MATH_OPS)), ("clamp", Param::Choice(&CLAMPS))],
    },
    Spec {
        kind: "remap",
        group: "maths",
        outputs: &[("value", Socket::Float)],
        inputs: &[
            float("value", -100.0, 100.0, 0.5),
            float("fromMin", -100.0, 100.0, 0.0),
            float("fromMax", -100.0, 100.0, 1.0),
            float("toMin", -100.0, 100.0, 0.0),
            float("toMax", -100.0, 100.0, 1.0),
        ],
        params: &[
            ("kind", Param::Choice(&REMAP_KINDS)),
            ("steps", Param::Whole { lo: 1.0, hi: 32.0, default: 4.0 }),
            ("clamp", Param::Choice(&CLAMPS)),
        ],
    },
    Spec {
        kind: "blend",
        group: "colour",
        outputs: COLOR_OUT,
        inputs: &[float("t", 0.0, 1.0, 0.5), typed("a", Socket::Color), typed("b", Socket::Color)],
        params: &[("mode", Param::Choice(&BLEND_MODES))],
    },
    Spec {
        kind: "invert",
        group: "colour",
        outputs: COLOR_OUT,
        inputs: &[float("t", 0.0, 1.0, 1.0), COLOR_IN],
        params: &[],
    },
    Spec {
        kind: "huesat",
        group: "colour",
        outputs: COLOR_OUT,
        inputs: &[
            float("hue", -0.5, 0.5, 0.0),
            float("saturation", 0.0, 2.0, 1.0),
            float("value", 0.0, 2.0, 1.0),
            COLOR_IN,
        ],
        params: &[],
    },
    Spec {
        kind: "brightness",
        group: "colour",
        outputs: COLOR_OUT,
        inputs: &[float("brightness", -1.0, 1.0, 0.0), float("contrast", -1.0, 2.0, 0.0), COLOR_IN],
        params: &[],
    },
    Spec {
        kind: "gamma",
        group: "colour",
        outputs: COLOR_OUT,
        inputs: &[float("gamma", 0.1, 5.0, 1.0), COLOR_IN],
        params: &[],
    },
    Spec {
        kind: "curve",
        group: "colour",
        outputs: COLOR_OUT,
        inputs: &[COLOR_IN],
        params: &[("points", Param::Curve)],
    },
    Spec {
        kind: "rgb",
        group: "colour",
        outputs: &[("color", Socket::Color)],
        inputs: &[],
        params: &[("color", Param::Colour(0x808080))],
    },
    Spec {
        kind: "value",
        group: "maths",
        outputs: &[("value", Socket::Float)],
        inputs: &[],
        params: &[("value", Param::Float { lo: 0.0, hi: 1.0, default: 0.5 })],
    },
    Spec {
        kind: "position",
        group: "vectors",
        outputs: &[
            ("world", Socket::Vector),
            ("body", Socket::Vector),
            ("box", Socket::Vector),
            ("camera", Socket::Vector),
            ("window", Socket::Vector),
        ],
        inputs: &[],
        params: &[],
    },
    Spec {
        kind: "direction",
        group: "vectors",
        outputs: &[("facing", Socket::Vector), ("view", Socket::Vector), ("reflection", Socket::Vector)],
        inputs: &[],
        params: &[],
    },
    Spec {
        kind: "mapping",
        group: "vectors",
        outputs: &[("vector", Socket::Vector)],
        inputs: &[POSITION],
        params: MAPPING,
    },
    Spec {
        kind: "split",
        group: "vectors",
        outputs: &[("x", Socket::Float), ("y", Socket::Float), ("z", Socket::Float)],
        inputs: &[typed("vector", Socket::Vector)],
        params: &[],
    },
    Spec {
        kind: "combine",
        group: "vectors",
        outputs: &[("vector", Socket::Vector), ("color", Socket::Color)],
        inputs: &[float("x", -250.0, 250.0, 0.0), float("y", -250.0, 250.0, 0.0), float("z", -250.0, 250.0, 0.0)],
        params: &[],
    },
    Spec {
        kind: "vectormath",
        group: "vectors",
        outputs: &[("vector", Socket::Vector), ("value", Socket::Float)],
        inputs: &[
            typed("a", Socket::Vector),
            typed("b", Socket::Vector),
            float("t", -100.0, 100.0, 1.0),
            float("angle", -3.15, 3.15, 0.0),
        ],
        params: &[
            ("op", Param::Choice(&VECTOR_OPS)),
            along("aX"),
            along("aY"),
            along("aZ"),
            along("bX"),
            along("bY"),
            along("bZ"),
        ],
    },
    Spec {
        kind: "switch",
        group: "maths",
        outputs: &[("value", Socket::Float), ("color", Socket::Color), ("vector", Socket::Vector)],
        inputs: &[
            Input { key: "pick", socket: Socket::Whole, lo: 1.0, hi: 6.0, default: 1.0 },
            float("i1", 0.0, 1.0, 0.0),
            float("i2", 0.0, 1.0, 0.0),
            float("i3", 0.0, 1.0, 0.0),
            float("i4", 0.0, 1.0, 0.0),
            float("i5", 0.0, 1.0, 0.0),
            float("i6", 0.0, 1.0, 0.0),
        ],
        params: &SWITCH,
    },
    Spec {
        kind: REROUTE,
        group: "maths",
        outputs: &[
            ("value", Socket::Float),
            ("color", Socket::Color),
            ("vector", Socket::Vector),
            ("normal", Socket::Normal),
            ("height", Socket::Height),
            ("shader", Socket::Shader),
        ],
        inputs: &[float("in", 0.0, 1.0, 0.0)],
        params: &[
            ("carries", Param::Choice(&super::shader_reroute::CARRIES)),
            ("wires", Param::Choice(&["asWire", "asName"])),
        ],
    },
    Spec {
        kind: "bump",
        group: "surface",
        outputs: &[("normal", Socket::Normal)],
        inputs: &[float("height", 0.0, 1.0, 0.5)],
        params: &[
            ("strength", Param::Float { lo: 0.0, hi: 1.0, default: 1.0 }),
            ("distance", Param::Float { lo: 0.0, hi: 10.0, default: 1.0 }),
        ],
    },
    Spec {
        kind: DISPLACEMENT,
        group: "surface",
        outputs: &[("displacement", Socket::Height)],
        inputs: &[float("height", 0.0, 1.0, 0.5), float("strength", -20.0, 20.0, 1.0), float("middle", 0.0, 1.0, 0.5)],
        params: &[],
    },
    Spec {
        kind: MIX_MATERIALS,
        group: "surface",
        outputs: &[("surface", Socket::Shader)],
        inputs: &[typed("a", Socket::Shader), typed("b", Socket::Shader), float("t", 0.0, 1.0, 0.5)],
        params: &[],
    },
    Spec {
        kind: LAYER,
        group: "surface",
        outputs: &[("surface", Socket::Shader)],
        inputs: &[
            typed("top", Socket::Shader),
            typed("base", Socket::Shader),
            float("cover", 0.0, 1.0, 1.0),
            float("depth", 0.0, 10.0, 0.3),
        ],
        params: &[],
    },
    Spec {
        kind: SURFACE,
        group: "surface",
        outputs: &[("surface", Socket::Shader)],
        inputs: &[
            typed("baseColor", Socket::Color),
            float("metallic", 0.0, 1.0, 0.0),
            float("roughness", 0.0, 1.0, 0.3),
            typed("normal", Socket::Normal),
            float("anisotropy", 0.0, 1.0, 0.0),
            float("anisotropyRotation", 0.0, 180.0, 0.0),
            float("transmission", 0.0, 1.0, 0.0),
            float("ior", 1.0, 2.5, super::material::IOR),
            float("emission", 0.0, 1.0, 0.0),
        ],
        params: &[],
    },
    Spec {
        kind: LIBRARY,
        group: "surface",
        outputs: &[("surface", Socket::Shader)],
        inputs: &[],
        params: &[("material", Param::Material)],
    },
];

/// A named part of the material's inputs. The Material tab folds it, the node folds what stands under its amount.
pub struct Section {
    pub key: &'static str,
    /// Whether the first input is the amount of the effect, so at 0 the rest does nothing.
    pub amount: bool,
    pub inputs: &'static [Input],
}

impl Section {
    pub fn lead(&self) -> Option<&'static str> {
        self.amount.then(|| self.inputs[0].key)
    }

    /// The input the node folds the rest under, None for the surface, which stays open.
    pub fn head(&self) -> Option<&'static str> {
        (self.key != "surface").then(|| self.inputs[0].key)
    }
}

/// The material's public inputs in the order the node and the Material tab both show them, a new part of the
/// material is one entry here. Each unlinked input is a field of the material, see [`principled_store`], and its
/// range is the field's.
pub const SECTIONS: &[Section] = {
    use super::material::{
        COAT_IOR, FILM_IOR, IOR, METALNESS, ROUGHNESS, SHEEN_ROUGHNESS, SUBSURFACE_SCALE, TINT_DEPTH, TINT_DEPTH_RANGE,
    };
    &[
        Section {
            key: "surface",
            amount: false,
            inputs: &[
                typed("baseColor", Socket::Color),
                float("metallic", 0.0, 1.0, METALNESS),
                float("roughness", 0.0, 1.0, ROUGHNESS),
                float("diffuseRoughness", 0.0, 1.0, 0.0),
                typed("normal", Socket::Normal),
                typed("displacement", Socket::Height),
            ],
        },
        Section {
            key: "glass",
            amount: true,
            inputs: &[
                float("transmission", 0.0, 1.0, 0.0),
                float("ior", 1.0, 2.5, IOR),
                float("dispersion", 0.0, 10.0, 0.0),
                typed("tint", Socket::Color),
                float("tintDepth", TINT_DEPTH_RANGE.0, TINT_DEPTH_RANGE.1, TINT_DEPTH as f32),
                switch("thinWall", false),
            ],
        },
        Section {
            key: "subsurface",
            amount: true,
            inputs: &[
                float("subsurface", 0.0, 1.0, 0.0),
                typed("subsurfaceRadius", Socket::Color),
                float("subsurfaceScale", 0.01, 20.0, SUBSURFACE_SCALE),
                float("subsurfaceDirection", -1.0, 1.0, 0.0),
            ],
        },
        Section {
            key: "highlight",
            amount: false,
            inputs: &[
                float("specular", 0.0, 1.0, 1.0),
                typed("specularColor", Socket::Color),
                float("anisotropy", 0.0, 1.0, 0.0),
                float("anisotropyRotation", 0.0, 180.0, 0.0),
            ],
        },
        Section {
            key: "sheen",
            amount: true,
            inputs: &[
                float("sheen", 0.0, 1.0, 0.0),
                float("sheenRoughness", 0.0, 1.0, SHEEN_ROUGHNESS),
                typed("sheenColor", Socket::Color),
            ],
        },
        Section {
            key: "coat",
            amount: true,
            inputs: &[
                float("coat", 0.0, 1.0, 0.0),
                float("coatRoughness", 0.0, 1.0, 0.0),
                float("coatIor", 1.0, 2.5, COAT_IOR),
                typed("coatColor", Socket::Color),
                float("coatThickness", 0.0, 10.0, 0.0),
                typed("coatNormal", Socket::Normal),
            ],
        },
        Section {
            key: "film",
            amount: true,
            inputs: &[float("film", 0.0, 1000.0, 0.0), float("filmIor", 1.0, 2.5, FILM_IOR)],
        },
        Section { key: "glow", amount: true, inputs: &[float("emission", 0.0, 1.0, 0.0), switch("castsLight", true)] },
    ]
};

const fn input_count() -> usize {
    let (mut n, mut s) = (0, 0);
    while s < SECTIONS.len() {
        n += SECTIONS[s].inputs.len();
        s += 1;
    }
    n
}

const PRINCIPLED_INPUTS: [Input; input_count()] = {
    let mut out = [typed("", Socket::Float); input_count()];
    let (mut n, mut s) = (0, 0);
    while s < SECTIONS.len() {
        let mut k = 0;
        while k < SECTIONS[s].inputs.len() {
            out[n] = SECTIONS[s].inputs[k];
            n += 1;
            k += 1;
        }
        s += 1;
    }
    out
};

/// Where an unlinked Material node input keeps its value in the material entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Store {
    Field(Field),
    Colour(Colour),
    TintDepth,
    Flag(Flag),
    /// How far one of red, green and blue goes under the surface, rows the panel folds out of the scatter color.
    Reach(usize),
}

/// The panel's rows for [`Store::Reach`].
pub const REACH_KEYS: [&str; 3] = ["subsurfaceRadiusR", "subsurfaceRadiusG", "subsurfaceRadiusB"];

/// The rows themselves, [`REACH_KEYS`] by their range and default.
pub const REACH_INPUTS: [Input; 3] = {
    use super::material::{REACH_RANGE, SUBSURFACE_RADIUS};
    const fn row(i: usize) -> Input {
        float(REACH_KEYS[i], REACH_RANGE.0, REACH_RANGE.1, SUBSURFACE_RADIUS[i])
    }
    [row(0), row(1), row(2)]
};

pub fn principled_store(key: &str) -> Option<Store> {
    Some(match key {
        "baseColor" => Store::Colour(Colour::Base),
        "tint" => Store::Colour(Colour::Tint),
        "tintDepth" => Store::TintDepth,
        "subsurfaceRadius" => Store::Colour(Colour::Scatter),
        "sheenColor" => Store::Colour(Colour::Sheen),
        "specularColor" => Store::Colour(Colour::Highlight),
        "coatColor" => Store::Colour(Colour::Coat),
        "thinWall" => Store::Flag(Flag::ThinWall),
        "castsLight" => Store::Flag(Flag::CastsLight),
        _ if REACH_KEYS.contains(&key) => Store::Reach(REACH_KEYS.iter().position(|k| *k == key)?),
        _ => Store::Field(principled_field(key)?),
    })
}

/// A float input's value as the material holds it.
pub fn principled_value(key: &str, f: &Finish) -> f32 {
    match principled_store(key) {
        Some(Store::Field(field)) => field.of(f),
        Some(Store::Flag(flag)) => f32::from(u8::from(flag.of(f))),
        Some(Store::Reach(i)) => f.subsurface_radius[i],
        Some(Store::TintDepth) => {
            let (lo, hi) = super::material::TINT_DEPTH_RANGE;
            if f.absorption_distance > 0.0 {
                f.absorption_distance.clamp(lo, hi)
            } else {
                super::material::TINT_DEPTH as f32
            }
        }
        _ => 0.0,
    }
}

/// The document key an input's writes fold their undo step under.
pub fn principled_doc_key(key: &str) -> Option<&'static str> {
    Some(match principled_store(key)? {
        Store::Field(field) => field.key(),
        Store::Colour(c) => c.key(),
        Store::TintDepth => "attenuationDistance",
        Store::Flag(flag) => flag.key(),
        Store::Reach(_) => Colour::Scatter.key(),
    })
}

/// Writes a float input of the Material node to the material field it stands for.
pub fn set_principled(doc: &mut super::material::Doc, material: &str, key: &str, v: f32) -> Result<(), String> {
    use super::material as m;
    match principled_store(key).ok_or_else(|| format!("no material field behind {key}"))? {
        Store::Field(field) => m::set_field(doc, material, field, v),
        Store::TintDepth => m::set_tint_depth(doc, material, v),
        Store::Flag(flag) => m::set_flag(doc, material, flag, v > 0.5),
        Store::Reach(i) => m::set_reach(doc, material, i, v),
        Store::Colour(_) => Err(format!("{key} is a color")),
    }
}

/// Where a node other than the Material keeps the color of its input `key` while nothing feeds it.
pub fn colour_key(key: &str) -> String {
    format!("{key}Color")
}

/// Whether the `output` of `n` is a place, which no surface can face along, so the normal takes none.
pub fn gives_place(n: &Node, output: &str) -> bool {
    match n.kind.as_str() {
        "position" | "projection" | "bodyrandom" => true,
        "mapping" => n.links.is_empty(),
        script::SCRIPT => script::gives_place(n) && n.outputs().first().is_some_and(|o| o.0 == output),
        _ => false,
    }
}

/// The kinds the panel offers to plug into an input of `socket`, sources whose output converts into it. A vector's
/// length is left to the editor, where the wire shows it, and a reroute gives nothing of its own.
pub fn pluggable(socket: Socket) -> Vec<&'static str> {
    let fits = |k: &&str| {
        spec(k).and_then(Spec::output).is_some_and(|o| conversion(o, socket).is_some_and(|c| c != Convert::Length))
    };
    let place = |k: &&str| socket == Socket::Normal && ["position", "projection", "mapping"].contains(k);
    addable().filter(|k| *k != REROUTE && !place(k)).filter(fits).collect()
}

/// The output node's inputs from before the Material node, shown only while something feeds them.
const LEGACY_OUTPUT: [Input; 3] =
    [typed("roughness", Socket::Float), typed("bump", Socket::Float), typed("color", Socket::Color)];

/// Every node, those of the built patterns after the others.
pub fn specs() -> impl Iterator<Item = &'static Spec> {
    SPECS
        .iter()
        .chain(&coords::SPECS)
        .chain(&patterns::SPECS)
        .chain(&grain::SPECS)
        .chain(&weave::SPECS)
        .chain(&script::SPECS)
}

pub fn spec(kind: &str) -> Option<&'static Spec> {
    specs().find(|s| s.kind == kind)
}

/// The kinds the add menu offers, in its order.
pub fn addable() -> impl Iterator<Item = &'static str> {
    specs().map(|s| s.kind).filter(|k| *k != PRINCIPLED && *k != OUTPUT)
}

/// The material field behind a Material node input, `baseColor` being the material's `color`.
pub fn principled_field(key: &str) -> Option<Field> {
    Some(match key {
        "metallic" => Field::Metallic,
        "roughness" => Field::Roughness,
        "ior" => Field::Ior,
        "transmission" => Field::Transmission,
        "subsurface" => Field::Subsurface,
        "emission" => Field::Emission,
        "coat" => Field::Coat,
        "coatRoughness" => Field::CoatRoughness,
        "film" => Field::Film,
        "filmIor" => Field::FilmIor,
        "dispersion" => Field::Dispersion,
        "diffuseRoughness" => Field::DiffuseRoughness,
        "subsurfaceScale" => Field::SubsurfaceScale,
        "subsurfaceDirection" => Field::SubsurfaceDirection,
        "specular" => Field::Specular,
        "anisotropy" => Field::Anisotropy,
        "anisotropyRotation" => Field::AnisotropyRotation,
        "sheen" => Field::Sheen,
        "sheenRoughness" => Field::SheenRoughness,
        "coatIor" => Field::CoatIor,
        "coatThickness" => Field::CoatThickness,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub kind: String,
    pub params: Map<String, Value>,
    pub links: BTreeMap<String, String>,
    pub pos: (f32, f32),
    pub muted: bool,
    /// Keys this version does not know, written back as they came.
    pub extra: Map<String, Value>,
    /// The row groups the editor shows open, see [`layout::groups`]. View state, never saved.
    pub open: Vec<String>,
    /// The editor hides this node's preview, view state, never saved.
    pub no_preview: bool,
}

/// The key of the name a node was given.
pub const LABEL_KEY: &str = "label";

impl Node {
    fn new(id: &str, kind: &str, pos: (f32, f32)) -> Self {
        Node {
            id: id.into(),
            kind: kind.into(),
            params: Map::new(),
            links: BTreeMap::new(),
            pos,
            muted: false,
            extra: Map::new(),
            open: vec![],
            no_preview: false,
        }
    }

    pub fn spec(&self) -> Option<&'static Spec> {
        spec(&self.kind)
    }

    /// The name the node was given, None while it goes by its type's.
    pub fn label(&self) -> Option<String> {
        let name = super::shader_frames::clean(self.extra.get(LABEL_KEY)?.as_str()?);
        (!name.is_empty()).then_some(name)
    }

    pub fn set_label(&mut self, name: &str) {
        match super::shader_frames::clean(name) {
            name if name.is_empty() => self.extra.remove(LABEL_KEY),
            name => self.extra.insert(LABEL_KEY.into(), json!(name)),
        };
    }

    pub fn output(&self) -> Option<Socket> {
        self.outputs().first().map(|o| o.1)
    }

    /// The inputs drawn, the output node's older ones only while linked.
    pub fn inputs(&self) -> Vec<Input> {
        if let Some(r) = script::of(self) {
            return r.inputs.clone();
        }
        let mut out: Vec<Input> = self.spec().map(|s| s.inputs.to_vec()).unwrap_or_default();
        if self.kind == "noise" && self.choice("dims") != "4d" {
            out.retain(|i| i.key != "w");
        }
        if self.kind == "picture" && self.choice("projection") == "own" {
            out.clear();
        }
        self.fit_vector_inputs(&mut out);
        if self.kind == OUTPUT {
            out.extend(LEGACY_OUTPUT.iter().filter(|i| self.links.contains_key(i.key)).copied());
        }
        out
    }

    /// Whether `key` is one of the output node's older inputs, which a drag rewires rather than empties.
    pub fn legacy(&self, key: &str) -> bool {
        self.kind == OUTPUT && LEGACY_OUTPUT.iter().any(|i| i.key == key)
    }

    pub fn input(&self, key: &str) -> Option<Input> {
        self.inputs().into_iter().find(|i| i.key == key)
    }

    /// The wires that are drawn, by input.
    pub fn shown_links(&self) -> impl Iterator<Item = (&String, &String)> {
        self.links.iter().filter(|(k, _)| self.input(k).is_some())
    }

    /// Whether a wire into `key` is kept but not drawn, as into a Switch input past its count.
    fn hides(&self, key: &str) -> bool {
        self.spec().is_some() && self.input(key).is_none()
    }

    pub fn number(&self, key: &str, default: f32) -> f32 {
        // Held, since a file may hold a number too large for an f32.
        self.params.get(key).and_then(Value::as_f64).map_or(default, |v| (v as f32).clamp(-1e9, 1e9))
    }

    /// A choice param's option, the first one when unset or unknown.
    pub fn choice(&self, key: &str) -> &'static str {
        let options = match self.spec().and_then(|s| s.params.iter().find(|p| p.0 == key)).map(|p| p.1) {
            Some(Param::Choice(o)) => o,
            _ => return "",
        };
        self.text(key).and_then(|v| options.iter().find(|o| **o == v)).copied().unwrap_or(options[0])
    }

    /// Whether the card shows param `key`, a noise's offset and gain only for the kinds that use them.
    pub fn shows(&self, key: &str) -> bool {
        match (self.kind.as_str(), key) {
            (REROUTE, _) => false,
            ("remap", "steps") => self.choice("kind") == "stepped",
            ("remap", "clamp") => self.choice("kind") == "linear",
            ("noise", "gain") => matches!(self.choice("kind"), "ridged" | "hybrid"),
            ("vectormath", k) if k.starts_with(['a', 'b']) => {
                self.input(&k[..1]).is_some() && !self.links.contains_key(&k[..1])
            }
            ("switch", k) if k.starts_with('i') => {
                self.input(&k[..2]).is_some_and(|i| i.socket == Socket::Vector) && !self.links.contains_key(&k[..2])
            }
            ("tiles", "height") => self.choice("shape") == "herringbone",
            ("fade", "axis") => self.choice("way") != "ball",
            ("picture", "repeat") => !matches!(self.choice("projection"), "decalPlus" | "decalMinus"),
            ("projection", "axis") => !matches!(self.choice("projection"), "box" | "fromView"),
            ("picture", "axis") => !matches!(self.choice("projection"), "box" | "own"),
            ("picture", "tilesX" | "tilesY" | "shiftX" | "shiftY") => self.choice("projection") == "own",
            ("picture", "width" | "offsetX" | "offsetY") => self.choice("projection") != "own",
            ("picture", "blend") => matches!(self.choice("projection"), "box" | "cylinder"),
            ("picture", "strength") => self.choice("use") == "asNormal",
            ("noise", "offset") => matches!(self.choice("kind"), "ridged" | "hybrid" | "hetero"),
            _ => true,
        }
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.params.get(key).and_then(Value::as_str)
    }

    /// A param or float input's value as drawn, `finish` standing in for the Material node's fields.
    pub fn value(&self, key: &str, finish: &Finish) -> f32 {
        if self.kind == PRINCIPLED {
            return principled_value(key, finish);
        }
        let default = self
            .spec()
            .and_then(|s| {
                s.params.iter().find(|p| p.0 == key).and_then(|p| match p.1 {
                    Param::Float { default, .. } | Param::Whole { default, .. } => Some(default),
                    _ => None,
                })
            })
            .or_else(|| self.input(key).map(|i| i.default))
            .unwrap_or(0.0);
        self.number(key, default)
    }

    pub fn protected(&self) -> bool {
        self.kind == PRINCIPLED || self.kind == OUTPUT
    }

    pub(super) fn to_json(&self) -> Value {
        let mut m = self.extra.clone();
        m.insert("id".into(), json!(self.id));
        m.insert("type".into(), json!(self.kind));
        if !self.params.is_empty() {
            m.insert("params".into(), Value::Object(self.params.clone()));
        }
        if !self.links.is_empty() {
            m.insert("in".into(), json!(self.links));
        }
        m.insert("x".into(), position(self.pos.0));
        m.insert("y".into(), position(self.pos.1));
        if self.muted {
            m.insert("muted".into(), json!(true));
        }
        Value::Object(m)
    }

    pub(super) fn of_json(v: &Value) -> Option<Node> {
        let o = v.as_object()?;
        let id = o.get("id")?.as_str()?;
        let kind = o.get("type")?.as_str()?;
        let mut node = Node::new(id, kind, (0.0, 0.0));
        node.params = o.get("params").and_then(Value::as_object).cloned().unwrap_or_default();
        node.links = o
            .get("in")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
            .collect();
        // Note: the scatter radius was three number inputs before it became one colour, an old link moves over.
        if kind == PRINCIPLED {
            for old in ["subsurfaceRadiusR", "subsurfaceRadiusG", "subsurfaceRadiusB"] {
                if let Some(src) = node.links.remove(old) {
                    node.links.entry("subsurfaceRadius".into()).or_insert(src);
                }
            }
        }
        let at = |k: &str| o.get(k).and_then(Value::as_f64).map(|v| v as f32);
        node.pos = (at("x").unwrap_or(f32::NAN), at("y").unwrap_or(f32::NAN));
        node.muted = o.get("muted").and_then(Value::as_bool).unwrap_or(false);
        for (k, v) in o {
            if !["id", "type", "params", "in", "x", "y", "muted"].contains(&k.as_str()) {
                node.extra.insert(k.clone(), v.clone());
            }
        }
        Some(node)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub output: String,
    pub frames: Vec<Frame>,
    /// Top level keys this app does not read, written back as they came.
    pub extra: Map<String, Value>,
}

pub const BSDF_AT: (f32, f32) = (0.0, 0.0);
pub const OUTPUT_AT: (f32, f32) = (layout::MATERIAL_W + layout::COL_GAP, 0.0);
/// Where the output stood while the Material node was narrower, right against its edge now.
const OUTPUT_WAS: (f32, f32) = (268.0, 0.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkError {
    Missing,
    SameNode,
    NoInput,
    Mismatch,
    Loop,
}

pub(super) fn legacy_flakes(v: Option<&Value>) -> Option<f64> {
    v?.as_f64().filter(|v| *v > 0.0).map(|v| v.min(1.0))
}

impl Graph {
    /// The Material node wired to the Material Output, what a material without a graph shows.
    pub fn implicit() -> Graph {
        let mut out = Node::new("out", OUTPUT, OUTPUT_AT);
        out.links.insert("surface".into(), "bsdf".into());
        let nodes = vec![Node::new("bsdf", PRINCIPLED, BSDF_AT), out];
        Graph { nodes, output: "out".into(), frames: vec![], extra: Map::new() }
    }

    pub fn of_material(m: &Value) -> Graph {
        let mut g = m.get(GRAPH_KEY).and_then(Graph::of_json).unwrap_or_else(Graph::implicit);
        if let Some(cover) = legacy_flakes(m.get("flakes")) {
            let size = m.get("flakeSize").and_then(Value::as_f64).unwrap_or(0.1);
            g.add_glitter(cover, size.clamp(0.01, 5.0));
        }
        g
    }

    /// Take just the gold and its mask from the preset. The old finish, including any graph, stays underneath.
    fn add_glitter(&mut self, cover: f64, size: f64) {
        use super::shader_clip::Clip;
        let preset = super::material_library::built_in("pla-glitter-gold").expect("shipped glitter");
        let mut gold = Graph::of_json(&preset[GRAPH_KEY]).expect("glitter graph");
        gold.set_param("flakes", "scale", json!(size));
        gold.set_param("flakes", "cover", json!(cover));
        gold.set_param("flakes-there", "b", json!(cover));
        let ids =
            gold.nodes.iter().filter(|n| !gold.upstream("bsdf", &n.id, true)).map(|n| n.id.clone()).collect::<Vec<_>>();
        let clip = Clip::of(&gold, &ids).expect("glitter nodes");
        let added = self.paste(&clip, (f32::NAN, f32::NAN));
        let mix = added.iter().find(|id| self.node(id).is_some_and(|n| n.kind == MIX_MATERIALS)).expect("glitter mix");
        let out = self.output.clone();
        let base = self.node_mut(&out).unwrap().links.insert("surface".into(), mix.clone());
        let base = base.unwrap_or_else(|| self.principled().unwrap().id.clone());
        self.node_mut(mix).unwrap().links.insert("a".into(), base);
        self.place_unplaced();
    }

    /// Reads a stored graph, adding the Material node and the output when it lacks them, and placing nodes that
    /// have no position left of what they feed.
    pub fn of_json(v: &Value) -> Option<Graph> {
        let mut nodes: Vec<Node> = v.get("nodes")?.as_array()?.iter().filter_map(Node::of_json).collect();
        let mut output = v.get("output").and_then(Value::as_str).unwrap_or_default().to_string();
        if !nodes.iter().any(|n| n.id == output && n.kind == OUTPUT) {
            output = nodes.iter().find(|n| n.kind == OUTPUT).map(|n| n.id.clone()).unwrap_or_default();
        }
        if output.is_empty() {
            output = fresh_id(&nodes, "out");
            nodes.push(Node::new(&output, OUTPUT, (f32::NAN, f32::NAN)));
        }
        if !nodes.iter().any(|n| n.kind == PRINCIPLED) {
            let id = fresh_id(&nodes, "bsdf");
            nodes.push(Node::new(&id, PRINCIPLED, (f32::NAN, f32::NAN)));
            let out = nodes.iter_mut().find(|n| n.id == output).expect("just ensured");
            out.links.entry("surface".into()).or_insert(id);
        }
        let frames = v.get(FRAMES_KEY).and_then(Value::as_array).into_iter().flatten();
        let frames = frames.filter_map(Frame::of_json).collect();
        let extra = v.as_object()?.iter().filter(|(k, _)| !["nodes", "output", FRAMES_KEY].contains(&k.as_str()));
        let extra = extra.map(|(k, v)| (k.clone(), v.clone())).collect();
        let mut g = Graph { nodes, output, frames, extra };
        g.tidy_frames();
        g.carry();
        g.place_unplaced();
        if g.principled().is_some_and(|p| p.pos == BSDF_AT) {
            g.nodes.iter_mut().filter(|n| n.kind == OUTPUT && n.pos == OUTPUT_WAS).for_each(|n| n.pos = OUTPUT_AT);
        }
        Some(g)
    }

    /// Nodes stored without a position take their column in [`Graph::arranged`], and its place there unless a placed
    /// card is in the way, then the first free place below it.
    fn place_unplaced(&mut self) {
        let unplaced = |n: &Node| n.pos.0.is_nan() || n.pos.1.is_nan();
        if !self.nodes.iter().any(unplaced) {
            return;
        }
        let mut cards: Vec<_> = self.nodes.iter().filter(|n| !unplaced(n)).map(layout::full_rect).collect();
        let mut todo: Vec<(String, (f32, f32))> =
            self.arranged().into_iter().filter(|(id, _)| self.node(id).is_some_and(unplaced)).collect();
        todo.sort_by(|a, b| (a.1 .0, a.1 .1).partial_cmp(&(b.1 .0, b.1 .1)).unwrap_or(std::cmp::Ordering::Equal));
        for (id, (x, want)) in todo {
            let Some(n) = self.node_mut(&id) else { continue };
            let (w, h) = (layout::width(n), layout::full_height(n));
            n.pos = (x, layout::free_y(&cards, (x, w, h), want));
            cards.push(layout::full_rect(n));
        }
    }

    /// Columns by link depth, the output rightmost at [`OUTPUT_AT`], each node level with the first input it feeds
    /// as drawn now and pushed down past the node above it. The room each card takes counts every row group open,
    /// so opening one never overlaps.
    pub fn arranged(&self) -> Vec<(String, (f32, f32))> {
        use layout::{COL_GAP, HEADER, ROW, ROW_GAP};
        let count = self.nodes.len();
        let index = |from: &str| self.source_node(from).and_then(|s| self.nodes.iter().position(|n| n.id == s.id));
        let links: Vec<(usize, usize, String)> = self
            .links()
            .into_iter()
            .filter_map(|(from, to, input)| Some((index(&from)?, index(&to)?, input)))
            .collect();
        let mut depth = vec![0usize; count];
        for _ in 0..count {
            let mut moved = false;
            for (from, to, _) in &links {
                if depth[*from] < depth[*to] + 1 && depth[*to] < count {
                    depth[*from] = depth[*to] + 1;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        let full = layout::full_height;
        let mut pos = vec![(0.0f32, 0.0f32); count];
        let mut x = OUTPUT_AT.0;
        for d in 0..=depth.iter().copied().max().unwrap_or(0) {
            let col: Vec<usize> = (0..count).filter(|k| depth[*k] == d).collect();
            if col.is_empty() {
                continue;
            }
            let w = col.iter().map(|k| layout::width(&self.nodes[*k])).fold(0.0, f32::max);
            if d > 0 {
                x -= w + COL_GAP;
            }
            let want = |k: usize| {
                links
                    .iter()
                    .filter(|(from, to, _)| *from == k && depth[*to] < d)
                    .filter_map(|(_, to, input)| {
                        let (to, at) = (&self.nodes[*to], pos[*to]);
                        let mut moved = to.clone();
                        moved.pos = at;
                        layout::input_socket(&moved, input)
                            .map(|s| s.1 - HEADER - ROW / 2.0 - layout::top(&self.nodes[k]))
                    })
                    .fold(None, |a: Option<f32>, y| Some(a.map_or(y, |a| a.min(y))))
                    .unwrap_or(OUTPUT_AT.1)
            };
            let mut col: Vec<(bool, f32, usize)> =
                col.into_iter().map(|k| (self.nodes[k].id != self.output, want(k), k)).collect();
            col.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal));
            let mut floor = f32::NEG_INFINITY;
            for (_, want, k) in col {
                let y = want.max(floor);
                pos[k] = (x, y);
                floor = y + full(&self.nodes[k]) + ROW_GAP;
            }
        }
        self.nodes.iter().zip(pos).map(|(n, at)| (n.id.clone(), at)).collect()
    }

    /// Whether any two cards cover each other, at the sizes they are drawn.
    pub fn overlapping(&self) -> bool {
        let folded = self.frames.iter().filter(|f| f.folded).map(|f| self.frame_rect(f));
        let r: Vec<_> = self.shown().map(layout::rect).chain(folded).collect();
        (0..r.len()).any(|i| {
            (i + 1..r.len()).any(|j| {
                let (a, b) = (r[i], r[j]);
                a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
            })
        })
    }

    pub fn to_json(&self) -> Value {
        let mut m = self.extra.clone();
        m.insert("nodes".into(), self.nodes.iter().map(Node::to_json).collect());
        m.insert("output".into(), json!(self.output));
        if !self.frames.is_empty() {
            m.insert(FRAMES_KEY.into(), self.frames.iter().map(Frame::to_json).collect());
        }
        Value::Object(m)
    }

    /// What the material stores: None for the implicit graph.
    pub fn stored(&self) -> Option<Value> {
        (*self != Graph::implicit()).then(|| self.to_json())
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn principled(&self) -> Option<&Node> {
        self.nodes.iter().find(|n| n.kind == PRINCIPLED)
    }

    /// Every link as (from, to, input), `from` naming the output as the input stores it.
    pub fn links(&self) -> Vec<(String, String, String)> {
        let mut out = vec![];
        for n in &self.nodes {
            for (input, from) in &n.links {
                if self.source_node(from).is_some() {
                    out.push((from.clone(), n.id.clone(), input.clone()));
                }
            }
        }
        out
    }

    /// The node feeding a Material node input, for the panel's sub panels.
    pub fn source_of(&self, principled_input: &str) -> Option<&Node> {
        let from = self.through(self.principled()?.links.get(principled_input)?)?;
        self.source_node(from).filter(|n| !n.muted)
    }

    /// Whether `target` is `from` or feeds it, so a link from `from` into `target` would close a loop. Wires into
    /// inputs a node does not show count only with `hidden`.
    pub(super) fn upstream(&self, from: &str, target: &str, hidden: bool) -> bool {
        let mut seen = HashSet::new();
        let mut stack = vec![from.to_string()];
        while let Some(from) = stack.pop() {
            let id = self.source_node(&from).map_or(from, |n| n.id.clone());
            if id == target {
                return true;
            }
            if !seen.insert(id.clone()) {
                continue;
            }
            if let Some(n) = self.node(&id) {
                stack.extend(n.links.iter().filter(|(k, _)| hidden || !n.hides(k)).map(|(_, f)| f.clone()));
            }
        }
        false
    }

    /// Whether what `from` gives now goes into an input of `to` that takes `want`.
    fn takes(&self, from: &str, to: &Node, want: Socket) -> bool {
        let gives = self.gives(from);
        if to.is_reroute() {
            return gives.is_some_and(|o| self.carries_well(&to.id, o));
        }
        gives.and_then(|o| conversion(o, want)).is_some()
    }

    /// Whether `from`'s output may feed `to`'s `input`, the reason when not.
    pub fn can_link(&self, from: &str, to: &str, input: &str) -> Result<(), LinkError> {
        let (Some(a), Some(b)) = (self.source_node(from), self.node(to)) else { return Err(LinkError::Missing) };
        if a.id == to {
            return Err(LinkError::SameNode);
        }
        let Some(want) = b.input(input).map(|i| i.socket) else { return Err(LinkError::NoInput) };
        if !self.takes(from, b, want) && !self.adopts(from, want) {
            return Err(LinkError::Mismatch);
        }
        if self.upstream(from, to, false) {
            return Err(LinkError::Loop);
        }
        Ok(())
    }

    /// The conversion the link feeding `to`'s `input` goes through, None when nothing valid feeds it.
    pub fn link_conversion(&self, to: &str, input: &str) -> Option<Convert> {
        let n = self.node(to)?;
        let from = self.gives(n.links.get(input)?)?;
        // The emission takes a color as it is, for the light's own color.
        if n.kind == PRINCIPLED && input == "emission" && from == Socket::Color {
            return Some(Convert::Same);
        }
        conversion(from, n.input(input)?.socket)
    }

    /// Links `from` into `to`'s `input`, replacing what fed it. A wire not shown that would now close a loop goes.
    pub fn link(&mut self, from: &str, to: &str, input: &str) -> Result<(), LinkError> {
        self.can_link(from, to, input)?;
        let b = self.node(to).expect("checked");
        let want = b.input(input).expect("checked").socket;
        if !self.takes(from, b, want) {
            self.adopt(from, want);
        }
        self.node_mut(to).expect("checked").links.insert(input.into(), from.into());
        self.carry();
        while let Some((to, input)) = self.hidden_loop() {
            self.unlink(&to, &input);
        }
        Ok(())
    }

    fn hidden_loop(&self) -> Option<(String, String)> {
        self.nodes.iter().find_map(|n| {
            let (key, _) = n.links.iter().find(|(k, from)| n.hides(k) && self.upstream(from, &n.id, true))?;
            Some((n.id.clone(), key.clone()))
        })
    }

    pub fn unlink(&mut self, to: &str, input: &str) -> bool {
        self.node_mut(to).is_some_and(|n| n.links.remove(input).is_some())
    }

    /// Removes each (to, input) link, how many there were.
    pub fn cut(&mut self, links: &[(String, String)]) -> usize {
        links.iter().filter(|(to, input)| self.unlink(to, input)).count()
    }

    /// Adds a `kind` node at `pos`, its id.
    pub fn add(&mut self, kind: &str, pos: (f32, f32)) -> Option<String> {
        if spec(kind).is_none() || kind == PRINCIPLED || kind == OUTPUT {
            return None;
        }
        let id = fresh_id(&self.nodes, kind);
        self.nodes.push(Node::new(&id, kind, pos));
        Some(id)
    }

    /// Deletes the nodes and their links, the Material node and the output stay. How many went.
    pub fn delete(&mut self, ids: &[String]) -> usize {
        let gone: HashSet<String> =
            self.nodes.iter().filter(|n| ids.contains(&n.id) && !n.protected()).map(|n| n.id.clone()).collect();
        let cut: HashSet<String> = self
            .links()
            .into_iter()
            .map(|(from, ..)| from)
            .filter(|from| self.source_node(from).is_some_and(|n| gone.contains(&n.id)))
            .collect();
        self.nodes.retain(|n| !gone.contains(&n.id));
        for n in &mut self.nodes {
            n.links.retain(|_, from| !cut.contains(from));
        }
        self.tidy_frames();
        gone.len()
    }

    /// Mutes the nodes, or unmutes them all when every one was muted. The Material node and the output never mute.
    pub fn toggle_mute(&mut self, ids: &[String]) {
        let picked = |n: &Node| ids.contains(&n.id) && !n.protected();
        let all = self.nodes.iter().filter(|n| picked(n)).all(|n| n.muted);
        for n in self.nodes.iter_mut().filter(|n| picked(n)) {
            n.muted = !all;
        }
    }

    pub fn place(&mut self, at: &[(String, (f32, f32))]) {
        for (id, pos) in at {
            if let Some(n) = self.node_mut(id) {
                n.pos = *pos;
            }
        }
    }

    pub fn set_param(&mut self, id: &str, key: &str, value: Value) -> bool {
        let Some(n) = self.node_mut(id) else { return false };
        if n.kind == PRINCIPLED {
            return false;
        }
        n.params.insert(key.into(), value);
        true
    }
}

fn fresh_id(nodes: &[Node], base: &str) -> String {
    let taken = |id: &str| nodes.iter().any(|n| n.id == id);
    if !taken(base) {
        return base.into();
    }
    (2..).map(|k| format!("{base}{k}")).find(|id| !taken(id)).expect("unbounded")
}

/// A stored node position, kept to hundredths so drags at any zoom or display scale land where they were let go.
fn position(v: f32) -> Value {
    let v = (f64::from(v) * 100.0).round() / 100.0;
    if v.fract() == 0.0 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

/// A float param's value rounded as the document keeps it.
pub fn rounded(v: f32) -> Value {
    let v = (f64::from(v) * 1000.0).round() / 1000.0;
    if v.fract() == 0.0 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

/// The colours of a colour ramp's stops, sorted, as (position, sRGB).
pub fn stops(raw: Option<&str>) -> Vec<(f32, u32)> {
    let mut out: Vec<(f32, u32)> = raw
        .unwrap_or(STOPS)
        .split(';')
        .filter_map(|part| {
            let (pos, hex) = part.split_once(':')?;
            let hex = hex.trim().strip_prefix('#')?;
            let pos: f32 = pos.trim().parse().ok().filter(|p: &f32| p.is_finite())?;
            Some((pos, u32::from_str_radix(hex, 16).ok()?))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    if out.len() < 2 {
        return vec![(0.0, 0), (1.0, 0xffffff)];
    }
    out
}

pub fn colour_param(n: &Node, key: &str, default: u32) -> u32 {
    n.params.get(key).and_then(super::material::as_hex).unwrap_or(default)
}

pub fn hex(rgb: u32) -> Value {
    json!(format!("#{rgb:06x}"))
}

/// Node box geometry in graph units, shared by the editor's drawing and its hit tests.
pub mod layout {
    use super::*;

    pub const HEADER: f32 = 24.0;
    pub const ROW: f32 = 22.0;
    pub const PAD: f32 = 10.0;
    /// Room for the longest label of any language beside a slider and its value, or beside a list of choices.
    pub const MATERIAL_W: f32 = 304.0;
    pub const NODE_W: f32 = 224.0;
    /// A reroute is its header alone, the sockets at its ends.
    pub const REROUTE_W: f32 = 132.0;
    pub const SOCKET_R: f32 = 5.0;
    /// How far a press beside a socket still takes it, into the card and out of it.
    const GRAB_IN: f32 = 8.0;
    const GRAB_OUT: f32 = 16.0;
    /// The output picture's side and the band above the header it sits in.
    pub const PICTURE: f32 = 96.0;
    pub const PREVIEW: f32 = PICTURE + 16.0;
    /// The width of the header's preview toggle at its right end.
    pub const EYE: f32 = 20.0;
    /// The least space between laid out columns, and between cards stacked in one.
    pub const COL_GAP: f32 = 48.0;
    pub const ROW_GAP: f32 = 24.0;

    #[derive(Clone, Debug, PartialEq)]
    pub enum Row {
        /// An output by its key.
        Output(&'static str),
        Param(&'static str),
        /// The picked stop of a gradient, under its bar.
        Stop,
        /// One of the [`PLOT_ROWS`] rows a curve's plot stands on, the first of them drawing all of it.
        Plot(u8),
        /// The picked point of a curve, under its plot.
        Point,
        Input(&'static str),
    }

    pub const PLOT_ROWS: u8 = 6;

    pub fn width(n: &Node) -> f32 {
        match n.kind.as_str() {
            PRINCIPLED => MATERIAL_W,
            REROUTE => REROUTE_W,
            _ => NODE_W,
        }
    }

    /// The input groups that fold under their lead row: the lead stays, the rest show only when open.
    pub fn groups() -> impl Iterator<Item = (&'static str, &'static [Input])> {
        SECTIONS.iter().filter(|s| s.inputs.len() > 1).filter_map(|s| Some((s.head()?, &s.inputs[1..])))
    }

    /// The group `key` leads, if it leads one this node has.
    pub fn group(n: &Node, key: &str) -> Option<&'static [Input]> {
        let (_, rest) = groups().find(|(lead, _)| *lead == key)?;
        n.inputs().iter().any(|i| rest.iter().any(|r| r.key == i.key)).then_some(rest)
    }

    pub fn is_open(n: &Node, lead: &str) -> bool {
        n.open.iter().any(|o| o == lead)
    }

    /// Whether the fold hides `key`. A linked input stays, its wire needs a socket.
    fn folded(n: &Node, key: &str) -> bool {
        if n.links.contains_key(key) {
            return false;
        }
        groups().any(|(lead, rest)| rest.iter().any(|i| i.key == key) && n.input(lead).is_some() && !is_open(n, lead))
    }

    pub fn rows(n: &Node) -> Vec<Row> {
        let mut out = vec![];
        if n.is_reroute() {
            return out;
        }
        out.extend(n.outputs().into_iter().map(|o| Row::Output(o.0)));
        if let Some(s) = n.spec() {
            for p in s.params.iter().filter(|p| n.shows(p.0)) {
                if p.1 == super::Param::Curve {
                    out.extend((0..PLOT_ROWS).map(Row::Plot));
                    out.push(Row::Point);
                    continue;
                }
                out.push(Row::Param(p.0));
                if p.1 == super::Param::Stops {
                    out.push(Row::Stop);
                }
            }
        }
        out.extend(n.inputs().into_iter().filter(|i| !folded(n, i.key)).map(|i| Row::Input(i.key)));
        out
    }

    /// Whether `n` is a surface other than the Material node, whose look the Material tab shows.
    pub fn gives_surface(n: &Node) -> bool {
        matches!(n.kind.as_str(), MIX_MATERIALS | super::LAYER | super::SURFACE | LIBRARY)
    }

    /// Whether `n` outputs a value, color or vector, the nodes a preview can show. A plain colour's swatch already shows it.
    pub fn previewable(n: &Node) -> bool {
        let plain = n.kind == "rgb" || n.is_reroute();
        gives_surface(n) || matches!(n.output(), Some(Socket::Float | Socket::Color | Socket::Vector)) && !plain
    }

    /// Whether the preview of `n` is shown, the editor's view state turning it off.
    pub fn preview_shown(n: &Node) -> bool {
        previewable(n) && !n.no_preview
    }

    /// The height of the preview band over the header, 0 without one.
    pub fn top(n: &Node) -> f32 {
        if preview_shown(n) {
            PREVIEW
        } else {
            0.0
        }
    }

    pub fn height(n: &Node) -> f32 {
        if n.is_reroute() {
            return HEADER;
        }
        top(n) + HEADER + rows(n).len() as f32 * ROW + PAD
    }

    /// The height with every row group open, the room a card is given so opening one never overlaps.
    pub fn full_height(n: &Node) -> f32 {
        let mut n = n.clone();
        n.open = groups().map(|(lead, _)| lead.to_string()).collect();
        height(&n)
    }

    pub fn full_rect(n: &Node) -> (f32, f32, f32, f32) {
        (n.pos.0, n.pos.1, width(n), full_height(n))
    }

    /// The first y at or below `want` where a card of `(x, w, h)` clears every one of `cards` by [`ROW_GAP`].
    pub fn free_y(cards: &[(f32, f32, f32, f32)], (x, w, h): (f32, f32, f32), want: f32) -> f32 {
        let mut y = want;
        loop {
            let past = cards
                .iter()
                .filter(|r| x < r.0 + r.2 && r.0 < x + w && y < r.1 + r.3 + ROW_GAP && r.1 < y + h + ROW_GAP)
                .map(|r| r.1 + r.3 + ROW_GAP)
                .fold(None, |a: Option<f32>, b| Some(a.map_or(b, |a| a.max(b))));
            match past {
                Some(below) => y = below,
                None => return y,
            }
        }
    }

    /// (x, y, w, h)
    pub fn rect(n: &Node) -> (f32, f32, f32, f32) {
        (n.pos.0, n.pos.1, width(n), height(n))
    }

    pub fn row_y(n: &Node, k: usize) -> f32 {
        n.pos.1 + top(n) + HEADER + k as f32 * ROW
    }

    #[cfg(test)]
    pub fn output_socket(n: &Node) -> Option<(f32, f32)> {
        let (key, _) = *n.outputs().first()?;
        output_at(n, key)
    }

    /// Where the wire of output `key` leaves the card.
    pub fn output_at(n: &Node, key: &str) -> Option<(f32, f32)> {
        if n.is_reroute() {
            return Some((n.pos.0 + REROUTE_W, n.pos.1 + HEADER / 2.0));
        }
        let k = rows(n).iter().position(|r| matches!(r, Row::Output(k) if *k == key))?;
        Some((n.pos.0 + width(n), row_y(n, k) + ROW / 2.0))
    }

    /// Where the wire from `from`, a link's source as an input stores it, starts.
    pub fn wire_start(g: &Graph, from: &str) -> Option<(f32, f32)> {
        let (n, key, _) = g.feed(from)?;
        match g.folded_in(&n.id) {
            Some(f) => g.card(f).out_at(&n.reference(key)),
            None => output_at(n, key),
        }
    }

    /// Where the wire into `to`'s `input` ends, on the card of the folded frame around it too. None for one that
    /// runs within such a frame.
    pub fn wire_end(g: &Graph, to: &str, input: &str) -> Option<(f32, f32)> {
        match g.folded_in(to) {
            Some(f) => g.card(f).in_at(to, input),
            None => input_socket(g.node(to)?, input),
        }
    }

    /// Both ends of a drawn wire, None for one that is not drawn.
    pub fn wire(g: &Graph, from: &str, to: &str, input: &str) -> Option<((f32, f32), (f32, f32))> {
        if g.source_node(from).is_some_and(Node::by_name) {
            return None;
        }
        let end = wire_end(g, to, input)?;
        Some((wire_start(g, from)?, end))
    }

    pub fn input_socket(n: &Node, key: &str) -> Option<(f32, f32)> {
        if n.is_reroute() {
            return Some((n.pos.0, n.pos.1 + HEADER / 2.0));
        }
        let k = rows(n).iter().position(|r| matches!(r, Row::Input(k) if *k == key))?;
        Some((n.pos.0, row_y(n, k) + ROW / 2.0))
    }

    #[derive(Clone, Debug, PartialEq)]
    pub enum Hit {
        /// The output as a link names it.
        Output(String),
        Input(String, String),
        Row(String, Row),
        Header(String),
        /// The header's preview toggle, on a reroute the one between a wire and a name.
        Eye(String),
        /// The header of a frame, or anywhere on the card of a folded one.
        Frame(String),
        /// The button that folds a frame.
        Fold(String),
        None,
    }

    /// How far the header's toggle reaches in, a reroute's standing clear of its socket.
    pub fn eye_room(n: &Node) -> f32 {
        if n.is_reroute() {
            EYE + GRAB_IN
        } else {
            EYE
        }
    }

    pub fn within((x, y, w, h): (f32, f32, f32, f32), p: (f32, f32)) -> bool {
        (x..=x + w).contains(&p.0) && (y..=y + h).contains(&p.1)
    }

    /// The box around `rects`, all of them (x, y, w, h).
    pub fn around(mut rects: impl Iterator<Item = (f32, f32, f32, f32)>) -> Option<(f32, f32, f32, f32)> {
        let first = rects.next()?;
        let (mut x0, mut y0, mut x1, mut y1) = (first.0, first.1, first.0 + first.2, first.1 + first.3);
        for (x, y, w, h) in rects {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + w), y1.max(y + h));
        }
        Some((x0, y0, x1 - x0, y1 - y0))
    }

    /// What lies under `p`, the topmost node (the last drawn) first. Sockets reach a little past the box edge.
    pub fn hit(g: &Graph, p: (f32, f32)) -> Hit {
        // Its whole row and further out than in, so it is easy to take and the row keeps its caret and its field.
        let near = |s: (f32, f32), out: f32| {
            let dx = (p.0 - s.0) * out;
            (p.1 - s.1).abs() <= ROW / 2.0 && (-GRAB_IN..=GRAB_OUT).contains(&dx)
        };
        let frame = |f: &Frame, (x, y, ..): (f32, f32, f32, f32)| {
            if p.0 <= x + super::super::shader_frames::FOLD && p.1 <= y + HEADER {
                Hit::Fold(f.id.clone())
            } else {
                Hit::Frame(f.id.clone())
            }
        };
        for f in g.frames.iter().rev().filter(|f| f.folded) {
            let card = g.card(f);
            if let Some(o) = card.outs.iter().find(|o| card.out_at(o).is_some_and(|s| near(s, 1.0))) {
                return Hit::Output(o.clone());
            }
            if let Some(i) = card.ins.iter().find(|i| card.in_at(&i.0, &i.1).is_some_and(|s| near(s, -1.0))) {
                return Hit::Input(i.0.clone(), i.1.clone());
            }
            if within(card.rect(), p) {
                return frame(f, card.rect());
            }
        }
        for n in g.shown().rev() {
            if let Some(o) = n.outputs().into_iter().find(|o| output_at(n, o.0).is_some_and(|s| near(s, 1.0))) {
                return Hit::Output(n.reference(o.0));
            }
            let wired = n.inputs().into_iter().filter(|i| i.socket != Socket::Switch);
            if let Some(i) = wired.into_iter().find(|i| input_socket(n, i.key).is_some_and(|s| near(s, -1.0))) {
                return Hit::Input(n.id.clone(), i.key.into());
            }
            let (x, y, w, _) = rect(n);
            if !within(rect(n), p) {
                continue;
            }
            let head = y + top(n);
            if p.1 < head {
                return Hit::Header(n.id.clone());
            }
            if p.1 < head + HEADER {
                if (previewable(n) || n.is_reroute()) && p.0 > x + w - eye_room(n) {
                    return Hit::Eye(n.id.clone());
                }
                return Hit::Header(n.id.clone());
            }
            let k = ((p.1 - head - HEADER) / ROW).floor() as usize;
            return match rows(n).into_iter().nth(k) {
                Some(r) => Hit::Row(n.id.clone(), r),
                None => Hit::Header(n.id.clone()),
            };
        }
        for f in g.frames.iter().rev().filter(|f| !f.folded) {
            let (x, y, w, h) = g.frame_rect(f);
            if within((x, y, w, h.min(HEADER)), p) {
                return frame(f, (x, y, w, h));
            }
        }
        Hit::None
    }

    /// The link's curve as a polyline, horizontal at both ends as noodles are.
    pub fn curve(a: (f32, f32), b: (f32, f32), steps: usize) -> Vec<(f32, f32)> {
        let d = ((b.0 - a.0).abs() * 0.5).max(40.0);
        let (c1, c2) = ((a.0 + d, a.1), (b.0 - d, b.1));
        (0..=steps)
            .map(|k| {
                let t = k as f32 / steps as f32;
                let u = 1.0 - t;
                let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                (
                    w[0] * a.0 + w[1] * c1.0 + w[2] * c2.0 + w[3] * b.0,
                    w[0] * a.1 + w[1] * c1.1 + w[2] * c2.1 + w[3] * b.1,
                )
            })
            .collect()
    }

    pub fn controls(a: (f32, f32), b: (f32, f32)) -> ((f32, f32), (f32, f32)) {
        let d = ((b.0 - a.0).abs() * 0.5).max(40.0);
        ((a.0 + d, a.1), (b.0 - d, b.1))
    }

    fn crosses(p1: (f32, f32), p2: (f32, f32), q1: (f32, f32), q2: (f32, f32)) -> bool {
        let side = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        let (d1, d2) = (side(q1, q2, p1), side(q1, q2, p2));
        let (d3, d4) = (side(p1, p2, q1), side(p1, p2, q2));
        d1 * d2 <= 0.0 && d3 * d4 <= 0.0 && (d1 != d2 || d1 != 0.0)
    }

    /// The (to, input) links a cut stroke crosses.
    pub fn crossing(g: &Graph, stroke: &[(f32, f32)]) -> Vec<(String, String)> {
        let mut out = vec![];
        for (from, to, input) in g.links() {
            let Some((a, b)) = wire(g, &from, &to, &input) else { continue };
            let line = curve(a, b, 24);
            let hit = stroke.windows(2).any(|s| line.windows(2).any(|l| crosses(s[0], s[1], l[0], l[1])));
            if hit {
                out.push((to, input));
            }
        }
        out
    }

    /// The box around every node and frame, (x, y, w, h).
    pub fn bounds(g: &Graph) -> Option<(f32, f32, f32, f32)> {
        around(g.shown().map(rect).chain(g.frames.iter().map(|f| g.frame_rect(f))))
    }
}

/// The groups the picker lists, in the order of their first kind in [`specs`].
pub fn groups() -> Vec<&'static str> {
    let mut out = vec![];
    for g in addable().filter_map(spec).map(|s| s.group) {
        if !out.contains(&g) {
            out.push(g);
        }
    }
    out
}

/// Those of `kinds` whose name, in the language shown, holds the query, by group. A group with none is left out.
pub fn search_groups(
    query: &str,
    kinds: &[&'static str],
    name: impl Fn(&str) -> String,
) -> Vec<(&'static str, Vec<&'static str>)> {
    let q = query.trim().to_lowercase();
    let hit = |k: &&str| q.is_empty() || name(k).to_lowercase().contains(&q) || k.contains(&q);
    let of = |g: &str| kinds.iter().copied().filter(|k| spec(k).is_some_and(|s| s.group == g) && hit(k)).collect();
    groups().into_iter().map(|g| (g, of(g))).filter(|(_, k): &(_, Vec<_>)| !k.is_empty()).collect()
}

/// One graph edit, applied to the document inside an undo step.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Link {
        from: String,
        to: String,
        input: String,
    },
    Unlink {
        to: String,
        input: String,
    },
    Cut(Vec<(String, String)>),
    Add {
        kind: String,
        pos: (f32, f32),
    },
    Delete(Vec<String>),
    Mute(Vec<String>),
    /// Absolute positions, so a drag writes where it started plus the whole way moved and nothing rounds away.
    Place(Vec<(String, (f32, f32))>),
    Param {
        id: String,
        key: String,
        value: Value,
    },
    /// Several params of one node at once.
    Params {
        id: String,
        values: Vec<(String, Value)>,
    },
    /// A dragged node let go over a wire: the nodes placed as [`Edit::Place`] does and `node` put into the wire.
    Splice {
        at: Vec<(String, (f32, f32))>,
        node: String,
        to: String,
        input: String,
    },
    /// A new `kind` node linked into `to`'s `input`, in the place of what fed only that or in the column left of
    /// `to`, see [`super::shader_source::plug`].
    Plug {
        kind: String,
        to: String,
        input: String,
    },
    /// Feeds what the output `of` fed from `from`, see [`super::shader_source::take_over`].
    TakeOver {
        from: String,
        of: String,
    },
    /// Deletes the source of `to`'s `input` with all that fed only it.
    RemoveSource {
        to: String,
        input: String,
    },
    /// A new `kind` node on a wire let go over nothing, its socket at `at`.
    AddOn {
        kind: String,
        end: super::shader_source::End,
        at: (f32, f32),
    },
    /// Nodes put in with their middle at `at`.
    Paste {
        clip: super::shader_clip::Clip,
        at: (f32, f32),
    },
    Group(Vec<String>),
    Ungroup(Vec<String>),
    Fold {
        frame: String,
        folded: bool,
    },
    /// Names a node, or gives it its type's name back.
    Rename {
        id: String,
        name: String,
    },
    RenameFrame {
        frame: String,
        name: String,
    },
    /// `edit`, then `nodes` and those it added moved into the frame.
    Framed {
        frame: String,
        nodes: Vec<String>,
        edit: Box<Edit>,
    },
    /// `edit` on the graph with its nodes placed as [`Edit::Place`] does.
    Placed {
        at: Vec<(String, (f32, f32))>,
        edit: Box<Edit>,
    },
}

impl Graph {
    /// The id [`Graph::add`] would give a `kind` node.
    pub fn next_id(&self, kind: &str) -> String {
        fresh_id(&self.nodes, kind)
    }

    pub fn apply(&mut self, edit: &Edit) -> Result<(), String> {
        match edit {
            Edit::Link { from, to, input } => self.link(from, to, input).map_err(|e| format!("{e:?}"))?,
            Edit::Unlink { to, input } => {
                self.unlink(to, input);
            }
            Edit::Cut(links) => {
                self.cut(links);
            }
            Edit::Add { kind, pos } => {
                self.add(kind, *pos).ok_or("no such node")?;
            }
            Edit::Delete(ids) => {
                self.delete(ids);
            }
            Edit::Mute(ids) => self.toggle_mute(ids),
            Edit::Place(at) => self.place(at),
            Edit::Splice { at, node, to, input } => {
                self.place(at);
                super::shader_guide::splice(self, node, to, input)?;
            }
            Edit::Param { id, key, value } => {
                self.set_and_unplug(id, key, value.clone());
            }
            Edit::Params { id, values } => {
                for (key, value) in values {
                    self.set_and_unplug(id, key, value.clone());
                }
            }
            Edit::Plug { kind, to, input } => super::shader_source::plug(self, kind, to, input)?,
            Edit::TakeOver { from, of } => super::shader_source::take_over(self, from, of)?,
            Edit::RemoveSource { to, input } => super::shader_source::remove(self, to, input)?,
            Edit::AddOn { kind, end, at } => super::shader_source::add_on(self, kind, end, *at)?,
            Edit::Paste { clip, at } => {
                self.paste(clip, *at);
            }
            Edit::Group(ids) => {
                self.group(ids).ok_or("nothing to group")?;
            }
            Edit::Ungroup(ids) => self.ungroup(ids),
            Edit::Fold { frame, folded } => self.frame_mut(frame).ok_or("no such group")?.folded = *folded,
            Edit::Rename { id, name } => self.node_mut(id).ok_or("no such node")?.set_label(name),
            Edit::RenameFrame { frame, name } => {
                self.frame_mut(frame).ok_or("no such group")?.name = super::shader_frames::clean(name);
            }
            Edit::Framed { frame, nodes, edit } => {
                let had: Vec<String> = self.nodes.iter().map(|n| n.id.clone()).collect();
                self.apply(edit)?;
                let new = self.nodes.iter().map(|n| &n.id).filter(|id| nodes.contains(id) || !had.contains(id));
                let join: Vec<String> = new.cloned().collect();
                self.join(&join, frame);
            }
            Edit::Placed { at, edit } => {
                self.place(at);
                self.apply(edit)?;
            }
        }
        self.carry();
        Ok(())
    }
}

/// The graph of the library's `material`.
pub fn of_doc(doc: Option<&super::material::Doc>, material: &str) -> Option<Graph> {
    super::material::entry(doc, material).map(|m| Graph::of_material(&m))
}

/// Whether bringing `other` into `material` would make it a part of itself.
pub fn loops(doc: &super::material::Doc, material: &str, other: &str) -> bool {
    super::shader_program::blend::reaches(&super::material::library(Some(doc)), other, material)
}

pub fn apply(doc: &mut super::material::Doc, material: &str, edit: &Edit) -> Result<(), String> {
    let mut g = of_doc(Some(doc), material).ok_or("the material is gone")?;
    g.apply(edit)?;
    if let Edit::Param { key, value: Value::String(other), .. } = edit {
        if key == "material" && loops(doc, material, other) {
            return Err(format!("{other} brings in {material}"));
        }
    }
    let pasted = match edit {
        Edit::Placed { edit, .. } => edit,
        _ => edit,
    };
    if let Edit::Paste { .. } = pasted {
        for n in g.nodes.iter_mut().filter(|n| n.kind == LIBRARY) {
            if n.text("material").is_some_and(|other| loops(doc, material, other)) {
                n.params.remove("material");
            }
        }
    }
    super::material::set_graph(doc, material, g.stored())
}
