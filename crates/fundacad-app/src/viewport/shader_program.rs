//! A material's node graph compiled to the op list `fundacad_tracer::GRAPH_WGSL` interprets, so the studio view and
//! the tracer draw the same patterns from one storage of the program, with no shader built per material.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[cfg(test)]
#[path = "shader_program_tests.rs"]
mod tests;

#[path = "shader_blend.rs"]
pub mod blend;
#[path = "shader_coords.rs"]
pub mod coords;
#[path = "shader_grain.rs"]
pub mod grain;
#[path = "shader_patterns.rs"]
pub mod patterns;
#[path = "shader_script.rs"]
pub mod script;
#[path = "shader_tools.rs"]
pub mod tools;
#[path = "shader_vectors.rs"]
pub mod vectors;
#[path = "shader_weave.rs"]
pub mod weave;

use fundacad_tracer::near;
use glam::Vec3;

use super::look;
use super::near::Grid;
use super::pictures::{self, Use};
use super::shader_graph::{
    self, Convert, Graph, Node, Param, Socket, AXES, CELL_FEATURES, CELL_METRICS, EDGE_SIDES, NOISE_DIMS, NOISE_KINDS,
    OUTPUT, PRINCIPLED, PROJECTIONS, REPEATS, WAVE_PROFILES,
};
use super::shader_mean::{self, Driven};

/// The steps a graph may have and the values it may hold at once, as graph.wgsl's G_REGS.
pub const MAX_OPS: usize = 256;
pub const REGS: usize = 24;
/// The steps [`super::wear`] takes past those, G_MAX being both.
pub const WEAR_OPS: usize = 10;
/// Where the compiler gives up on a graph before it looks at which steps anything reads.
const MAX_EMITTED: usize = 4096;
/// Where sinks write the value nothing reads.
const SCRATCH: usize = REGS - 1;

pub const CONST: f32 = 1.0;
pub const NOISE: f32 = 2.0;
const VORONOI: f32 = 3.0;
const WAVE: f32 = 4.0;
const SCRATCHES: f32 = 5.0;
const BRUSHED: f32 = 6.0;
const FRESNEL: f32 = 7.0;
const MIX: f32 = 8.0;
pub const SEGMENT: f32 = 9.0;
const MATH: f32 = 10.0;
const LUMINANCE: f32 = 11.0;
const NOISE_KIND: f32 = 12.0;
const CELLS: f32 = 13.0;
const PICTURE: f32 = 14.0;
const CHANNEL: f32 = 15.0;
/// The surface's own direction, what a normal map is blended against.
const FACING: f32 = 16.0;
/// Every op code the compiler emits, each one graph.wgsl must interpret.
#[cfg(test)]
pub const CODES: [f32; 27] = [
    CONST,
    NOISE,
    VORONOI,
    WAVE,
    SCRATCHES,
    BRUSHED,
    FRESNEL,
    MIX,
    SEGMENT,
    MATH,
    LUMINANCE,
    NOISE_KIND,
    CELLS,
    PICTURE,
    CHANNEL,
    FACING,
    OUT_BASE,
    OUT_ROUGH,
    OUT_METAL,
    OUT_HEIGHT,
    OUT_NORMAL,
    OUT_PARAM,
    EDGE,
    OCCLUSION,
    OVER,
    OVER_FINISH,
    NEAR,
];
const OUT_BASE: f32 = 20.0;
const OUT_ROUGH: f32 = 21.0;
const OUT_METAL: f32 = 22.0;
const OUT_HEIGHT: f32 = 23.0;
pub const EDGE: f32 = fundacad_tracer::wear::OP_EDGE;
pub const OCCLUSION: f32 = fundacad_tracer::wear::OP_OCCLUSION;
/// A layer over the color, and over the roughness and metal, the sinks have set so far.
pub const OVER: f32 = 42.0;
pub const OVER_FINISH: f32 = 43.0;
/// Ends the program where no edge is in reach.
pub const NEAR: f32 = 44.0;
const OUT_NORMAL: f32 = 24.0;
/// Another input of the material: its slot, the range it holds to and what it is multiplied by.
const OUT_PARAM: f32 = 25.0;
/// A picture into the base color: its transparent parts keep the material's own.
const SEE_THROUGH: f32 = 2.0;

/// The header, then two rows per instruction, what the program drives beyond the picture's color, and the program
/// that gives how many mm the drawn surface moves out at a point, None where it stays.
#[derive(Clone, Debug, PartialEq)]
pub struct Program(pub Arc<[[f32; 4]]>, pub Driven, pub Option<Arc<Program>>);

impl Default for Program {
    fn default() -> Self {
        static EMPTY: std::sync::OnceLock<Arc<[[f32; 4]]>> = std::sync::OnceLock::new();
        Program(EMPTY.get_or_init(|| Arc::new([[0.0; 4]])).clone(), Driven::default(), None)
    }
}

impl Program {
    pub fn ops(&self) -> usize {
        self.0[0][0] as usize
    }

    pub fn is_empty(&self) -> bool {
        self.ops() == 0
    }

    /// Whether it sets an input besides the color, the roughness, the metalness and the normal.
    pub fn drives(&self) -> bool {
        !self.1.is_empty()
    }

    /// Whether it shows a picture by the texture coordinates a body carries.
    pub fn carried(&self) -> bool {
        self.used()
            .iter()
            .skip(1)
            .step_by(2)
            .zip(self.used().iter().skip(2).step_by(2))
            .any(|(h, k)| h[0] == PICTURE && k[0] < 0.0)
    }

    /// Puts the program after `rows` for a body whose box is `lo` to `hi`, which its pictures are projected from, and
    /// whose own number is `number`, with what is `near` it and how far the body has been moved since. The body's own
    /// row: its steps, 0 for none, its first row, then what it draws as numbers to compare.
    pub fn place(
        &self,
        (lo, hi): (Vec3, Vec3),
        number: f32,
        near: Option<(&Grid, Vec3)>,
        rows: &mut Vec<[f32; 4]>,
    ) -> [f32; 4] {
        use std::hash::{Hash, Hasher};
        if self.is_empty() {
            return [0.0; 4];
        }
        let first = rows.len();
        let (center, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        rows.push([self.0[0][0], center.x, center.y, center.z]);
        rows.extend_from_slice(&self.used()[1..]);
        rows.push(half.extend(number).to_array());
        let mut h = std::hash::DefaultHasher::new();
        rows[first..].as_flattened().iter().for_each(|v| v.to_bits().hash(&mut h));
        if near::reach(self.used()) > 0.0 {
            let start = rows.len();
            rows.extend_from_slice(near.map_or(&near::NONE, |(g, _)| &g.rows));
            let by = near.map_or(Vec3::ZERO, |n| n.1).to_array();
            rows[start].iter_mut().zip(by).for_each(|(v, by)| *v += by);
            (near.map(|(g, _)| g.number), by.map(f32::to_bits)).hash(&mut h);
        }
        let h = h.finish();
        // Below 2^24, so an f32 holds them whole.
        [self.0[0][0], first as f32, (h & 0xff_ffff) as f32, (h >> 40) as f32]
    }

    /// The header and the instructions, what the tracer uploads; empty for no program.
    pub fn used(&self) -> &[[f32; 4]] {
        if self.is_empty() {
            &[]
        } else {
            &self.0[..1 + 2 * self.ops()]
        }
    }
}

/// The numbers of the pictures a program samples.
pub fn pictures_in(program: &[[f32; 4]]) -> impl Iterator<Item = u32> + '_ {
    program.iter().skip(1).step_by(2).filter(|h| h[0] == PICTURE && h[3] > 0.0).map(|h| h[3] as u32)
}

/// Takes the pictures' numbers out of a program, which hold for this session only, in the order they are sampled.
pub fn take_pictures(program: &mut [[f32; 4]]) -> Vec<u32> {
    let numbers = pictures_in(program).collect();
    program.iter_mut().skip(1).step_by(2).filter(|h| h[0] == PICTURE).for_each(|h| h[3] = 0.0);
    numbers
}

/// The settings of a Picture node as picture.wgsl unpacks them, `bends` for its normal map output. On a projection's
/// face it is flat, whatever its own projection.
fn picture_settings(n: &Node, bends: bool, on_face: bool) -> f32 {
    let at = |key: &str, options: &[&str]| options.iter().position(|o| *o == n.choice(key)).unwrap_or(0);
    let axis = [2, 0, 1][at("axis", &AXES)];
    // A decal uses the flat projection and a single copy. Bits 9 and 10 pick its facing side.
    let side = match n.choice("projection") {
        "decalPlus" => 1,
        "decalMinus" => 2,
        _ => 0,
    };
    let (projection, repeat) =
        if side == 0 { (at("projection", &PROJECTIONS), at("repeat", &REPEATS)) } else { (1, 2) };
    let projection = if n.choice("projection") == "own" { 0 } else { projection };
    let (projection, axis, side) = if on_face { (1, 2, 0) } else { (projection, axis, side) };
    let bits = projection
        | axis << 2
        | repeat << 4
        | side << 9
        | usize::from(n.choice("pixels") == "sharp") << 6
        | usize::from(n.choice("use") != "asColor") << 7
        | usize::from(bends) << 8;
    bits as f32
}

/// The program for `g`, empty when it changes nothing the renderers draw.
pub fn compile(g: &Graph) -> Program {
    compile_report(g).0
}

/// The program for `g` and the inputs it leaves undrawn, one whose nodes do not fit the program or are not drawn,
/// each dropped alone.
pub fn compile_report(g: &Graph) -> (Program, Vec<&'static str>) {
    let r = report(g);
    let skipped = r.undrawn.into_iter().chain(r.too_big).collect();
    (r.program, skipped)
}

/// What a graph compiles to: the inputs left out because a node behind them is not drawn, and because the nodes
/// behind them take more steps, or hold more values at once, than a program has.
pub struct Report {
    pub program: Program,
    pub undrawn: Vec<&'static str>,
    pub too_big: Vec<&'static str>,
}

pub fn report(g: &Graph) -> Report {
    let g = &*g.straight();
    let c = Compiler::new(g);
    let mut skipped = vec![];
    let sinks = c.sinks(&mut skipped);
    let mut r = c.report(sinks, skipped);
    r.program.2 = Compiler::new(g).surface().and_then(|p| Compiler::new(g).relief(|c| c.moved(p)));
    r
}

/// The program that ends at `node`'s output, written to the base colour sink, what its preview shows. None for a
/// node with no value, color or vector output, or one whose chain does not fit the program.
pub fn preview(g: &Graph, node: &str) -> Option<Program> {
    let g = &*g.straight();
    let n = g.node(node)?;
    let gives = n.output().filter(|s| matches!(s, Socket::Float | Socket::Color | Socket::Vector))?;
    let mut c = Compiler::new(g);
    let mut r = c.node(n)?;
    if gives == Socket::Vector {
        r = c.seen(n, r)?;
    } else if n.kind == "camera" {
        r = c.scaled(r, 0.05)?;
    }
    let k = [1.0, if n.kind == "picture" { SEE_THROUGH } else { 0.0 }, 0.0, 0.0];
    c.emit(Op { code: OUT_BASE, dst: None, a: Some(r), b: None, t: None, at: None, w: 0.0, k })?;
    c.allocate()
}

/// A value the program computes, before it is given one of the registers.
type V = usize;

#[derive(Clone)]
struct Op {
    code: f32,
    dst: Option<V>,
    a: Option<V>,
    b: Option<V>,
    /// A third register to read, in k.x: MIX's factor, the Switch's number, a turn's angle.
    t: Option<V>,
    /// The place a pattern is drawn at, None for the surface point.
    at: Option<V>,
    /// SEGMENT's start position or PICTURE's number, in the header's w.
    w: f32,
    k: [f32; 4],
}

impl Op {
    fn reads(&self) -> impl Iterator<Item = V> + '_ {
        // SEGMENT and CURVE fold into the register they write, so they read it too.
        let own = (self.code == SEGMENT || self.code == tools::CURVE).then_some(self.dst).flatten();
        [self.a, self.b, self.t, self.at, own].into_iter().flatten()
    }
}

/// How the patterns drawn at a place lie on the surface.
#[derive(Clone, Copy, Default)]
struct Laid {
    /// A mapping's turn, the imaginary parts of a quaternion whose real one is not negative.
    turn: [f32; 3],
    /// How a projection's face lies there.
    face: Option<V>,
}

struct Compiler<'a> {
    g: &'a Graph,
    ops: Vec<Op>,
    vregs: usize,
    done: HashMap<String, V>,
    /// The value each step gives, so an equal step is taken once however many nodes ask for it.
    shared: HashMap<Step, V>,
    ramps: HashMap<(V, String), V>,
    blends: blend::Blends,
    /// The values known already, which later steps fold into.
    known: HashMap<V, [f32; 4]>,
    visiting: HashSet<String>,
    laid: HashMap<V, Laid>,
    /// How far under the top of the layers the steps taken now lie, in mm, and the steps that lie under one.
    deep: Option<V>,
    sunk: HashMap<V, V>,
    /// The index of what the buried layers are seen through.
    lens: f32,
    /// Places count from the middle of the body, as behind a picture's Position.
    from_body: bool,
    /// Gives a height the surface itself moves by, which stays put while the eye moves: the eye sits on every point.
    moves: bool,
    /// The last sink failed for want of room.
    full: bool,
}

/// A step's op, what it reads with how deep it lies, and its constants, as bits.
type Step = (u32, [Option<V>; 5], [u32; 5]);

struct Mark {
    ops: usize,
    done: HashMap<String, V>,
    shared: HashMap<Step, V>,
    ramps: HashMap<(V, String), V>,
    blends: blend::Blends,
}

fn param(n: &Node, key: &str) -> f32 {
    let spec = n.spec().and_then(|s| s.params.iter().find(|p| p.0 == key));
    let default = match spec.map(|p| p.1) {
        Some(Param::Float { default, .. }) => default,
        _ => 0.0,
    };
    n.number(key, default)
}

/// A float param's default in the `kind` node's spec.
fn param_default(kind: &str, key: &str) -> f32 {
    let spec = shader_graph::spec(kind).and_then(|s| s.params.iter().find(|p| p.0 == key));
    match spec.map(|p| p.1) {
        Some(Param::Float { default, .. }) => default,
        _ => 0.0,
    }
}

/// A float input's default in the `kind` node's spec.
fn input_default(kind: &str, key: &str) -> f32 {
    let spec = shader_graph::spec(kind).and_then(|s| s.inputs.iter().find(|i| i.key == key));
    spec.map_or(0.0, |i| i.default)
}

fn colour(n: &Node, key: &str) -> [f32; 4] {
    let default = match n.spec().and_then(|s| s.params.iter().find(|p| p.0 == key)).map(|p| p.1) {
        Some(Param::Colour(c)) => c,
        _ => 0x808080,
    };
    look::linear(shader_graph::colour_param(n, key, default), 1.0)
}

/// The Material node inputs the renderers take from the graph on their own steps.
const DRAWN: [(&str, f32); 3] = [("baseColor", OUT_BASE), ("roughness", OUT_ROUGH), ("metallic", OUT_METAL)];

/// An input of the Material node that goes through OUT_PARAM: its slot in graph.wgsl's g_drive, the range it holds to
/// and what it is multiplied by. A new input of the material is a row here and its read in picture_foot.wgsl's
/// graph_mat and studio.wgsl's studio_light.
struct Slot {
    key: &'static str,
    slot: u32,
    range: (f32, f32),
    times: f32,
}

const fn slot(key: &'static str, slot: u32, range: (f32, f32), times: f32) -> Slot {
    Slot { key, slot, range, times }
}

const PARAMS: [Slot; 16] = [
    slot("transmission", shader_mean::TRANSMISSION, (0.0, 1.0), 1.0),
    slot("ior", 1, (1.0, 2.5), 1.0),
    slot("dispersion", 2, (0.0, 10.0), 1.0),
    slot("tint", shader_mean::TINT, (0.0, 1.0), 1.0),
    slot("tintDepth", shader_mean::TINT_DEPTH, super::material::TINT_DEPTH_RANGE, 1.0),
    slot("subsurface", shader_mean::SUBSURFACE, (0.0, 1.0), 1.0),
    slot("subsurfaceRadius", 6, (0.0, 1.0), 1.0),
    slot("emission", shader_mean::EMISSION, (0.0, 1.0), super::material::MAX_EMISSIVE_INTENSITY),
    slot("coat", 8, (0.0, 1.0), 1.0),
    slot("sheen", shader_mean::SHEEN, (0.0, 1.0), 1.0),
    slot("anisotropy", shader_mean::ANISOTROPY, (0.0, 1.0), 1.0),
    slot("anisotropyRotation", shader_mean::ANISOTROPY + 1, (0.0, 180.0), std::f32::consts::PI / 180.0),
    slot("diffuseRoughness", shader_mean::CHALK, (0.0, 1.0), 1.0),
    slot("coatRoughness", shader_mean::COAT_ROUGH, (0.0, 1.0), 1.0),
    slot("coatColor", shader_mean::COAT_ROUGH + 1, (0.0, 1.0), 1.0),
    slot("coatHeight", shader_mean::COAT_ROUGH + 3, (-1e3, 1e3), 1.0),
];

/// The coat's normal has no range to hold to.
const COAT_NORMAL: [f32; 4] = [shader_mean::COAT_ROUGH as f32 + 2.0, -1.0, 1.0, 1.0];

fn older_amount(o: &Node, key: &str) -> f32 {
    o.number(key, 0.5).clamp(0.0, 1.0)
}

/// Whether the renderers draw what a link into the Material node's `key` input, or a mix's amount, carries.
pub fn drawn(key: &str) -> bool {
    matches!(key, "normal" | "displacement" | "t" | "cover" | "depth" | "coatNormal" | "coatThickness")
        || DRAWN.iter().any(|d| d.0 == key)
        || PARAMS.iter().any(|p| p.key == key)
}

/// The Material Output's older inputs: each with its amount, its op and the input of the material it goes over.
const OLDER: [(&str, &str, f32, &str); 3] = [
    ("color", "colorAmount", OUT_BASE, "baseColor"),
    ("roughness", "roughAmount", OUT_ROUGH, "roughness"),
    ("bump", "bumpAmount", OUT_HEIGHT, "height"),
];

/// The output node that feeds each of [`OLDER`].
type Older<'a> = [Option<&'a Node>; 3];

type Wanted<'a> = (&'static str, f32, Sink<'a>, [f32; 4]);

impl<'a> Compiler<'a> {
    fn report(mut self, wanted: Vec<Wanted<'a>>, mut skipped: Vec<&'static str>) -> Report {
        let mut too_big = vec![];
        let mut sinks = vec![];
        for (key, op, from, k) in wanted {
            let mark = self.mark();
            self.full = false;
            if self.sink(op, from, k).is_some() {
                sinks.push((key, mark));
            } else {
                self.back_to(mark);
                let to = if self.full { &mut too_big } else { &mut skipped };
                to.push(key);
            }
        }
        self.settle(sinks, skipped, too_big)
    }

    fn settle(
        mut self,
        mut sinks: Vec<(&'static str, Mark)>,
        undrawn: Vec<&'static str>,
        mut too_big: Vec<&'static str>,
    ) -> Report {
        let program = loop {
            if let Some(p) = self.allocate() {
                break p;
            }
            // More values live at once than there are registers: the last sink goes, and the ones before it stay.
            let Some((key, mark)) = sinks.pop() else { break Program::default() };
            self.back_to(mark);
            too_big.push(key);
        };
        Report { program, undrawn, too_big }
    }

    fn new(g: &'a Graph) -> Self {
        Compiler {
            g,
            ops: vec![],
            vregs: 0,
            done: HashMap::new(),
            shared: HashMap::new(),
            ramps: HashMap::new(),
            blends: Default::default(),
            known: HashMap::new(),
            visiting: HashSet::new(),
            laid: HashMap::new(),
            deep: None,
            sunk: HashMap::new(),
            lens: super::material::COAT_IOR,
            from_body: false,
            moves: false,
            full: false,
        }
    }

    fn mark(&self) -> Mark {
        Mark {
            ops: self.ops.len(),
            done: self.done.clone(),
            shared: self.shared.clone(),
            ramps: self.ramps.clone(),
            blends: self.blends.clone(),
        }
    }

    fn back_to(&mut self, m: Mark) {
        self.ops.truncate(m.ops);
        self.done = m.done;
        self.shared = m.shared;
        self.ramps = m.ramps;
        self.blends = m.blends;
    }

    fn emit(&mut self, op: Op) -> Option<()> {
        self.full |= self.ops.len() >= MAX_EMITTED;
        (!self.full).then(|| self.ops.push(op))
    }

    /// The value `op` gives, from an equal step taken before when there is one.
    fn step(&mut self, mut op: Op) -> Option<V> {
        let [x, y, z, w] = op.k.map(f32::to_bits);
        let deep = self.deep.filter(|_| vectors::sinks(&op) && !self.moves);
        let step = (op.code.to_bits(), [op.a, op.b, op.t, op.at, deep], [x, y, z, w, op.w.to_bits()]);
        if let Some(v) = self.shared.get(&step) {
            return Some(*v);
        }
        let dst = self.fresh();
        op.dst = Some(dst);
        self.emit(op)?;
        self.sunk.extend(deep.map(|d| (dst, d)));
        self.shared.insert(step, dst);
        Some(dst)
    }

    fn value(&self, v: V) -> Option<[f32; 4]> {
        self.known.get(&v).copied()
    }

    fn fresh(&mut self) -> V {
        self.vregs += 1;
        self.vregs - 1
    }

    fn out(&mut self, code: f32, a: Option<V>, b: Option<V>, k: [f32; 4]) -> Option<V> {
        let known = |v: Option<V>| v.map_or(Some([0.0; 4]), |v| self.value(v));
        if let Some(v) = known(a).zip(known(b)).and_then(|(a, b)| shader_mean::fold(code, a, b, k)) {
            return self.konst(v);
        }
        self.step(Op { code, dst: None, a, b, t: None, at: None, w: 0.0, k })
    }

    fn konst(&mut self, v: [f32; 4]) -> Option<V> {
        let r = self.step(Op { code: CONST, dst: None, a: None, b: None, t: None, at: None, w: 0.0, k: v })?;
        self.known.insert(r, v);
        Some(r)
    }

    /// The node feeding `key` of `n`, a muted one counting as none.
    fn source(&self, n: &Node, key: &str) -> Option<&'a Node> {
        let src = self.g.source_node(n.links.get(key)?).filter(|s| !s.muted)?;
        (src.spec().is_none() || self.fed(n, key).is_some()).then_some(src)
    }

    /// The output of [`Compiler::source`] that feeds `key`, None when the node does not give it as it is set now.
    fn fed(&self, n: &Node, key: &str) -> Option<(&'static str, Socket)> {
        self.g.feed(n.links.get(key)?).map(|(_, key, socket)| (key, socket))
    }

    /// The value of `key` of `n`: what feeds it, converted to the input's socket, else the input's own value.
    fn input(&mut self, n: &Node, key: &str) -> Option<V> {
        match self.source(n, key) {
            Some(src) => {
                let (output, gives) = self.fed(n, key)?;
                let r = self.given(src, output)?;
                let want = n.input(key).map(|i| i.socket);
                // A value is held in every channel, so it already reads as grey and as a height.
                let turned = want.and_then(|want| shader_graph::conversion(gives, want));
                if turned == Some(Convert::Length) {
                    return self.length(r);
                }
                let luminance = match turned {
                    Some(Convert::Luminance) => true,
                    Some(Convert::Height) => gives == Socket::Color,
                    _ => false,
                };
                if luminance {
                    self.out(LUMINANCE, Some(r), None, [0.0; 4])
                } else {
                    Some(r)
                }
            }
            None => self.unplugged(n, key),
        }
    }

    /// What a value is kept under, one node's place being another behind a picture and in each layer.
    fn name(&self, reference: &str) -> String {
        let deep = self.deep.map_or(String::new(), |d| format!("{d} deep "));
        if self.from_body {
            format!("{deep}body {reference}")
        } else {
            deep + reference
        }
    }

    /// The value of output `key` of `n`.
    fn given(&mut self, n: &'a Node, key: &'static str) -> Option<V> {
        let name = n.reference(key);
        let single = matches!(n.kind.as_str(), "vectormath" | "switch" | "mapping" | "combine");
        if name == n.id || single {
            return self.node(n);
        }
        let name = self.name(&name);
        if let Some(r) = self.done.get(&name) {
            return Some(*r);
        }
        if !self.visiting.insert(name.clone()) {
            return None;
        }
        let r = self.further(n, key);
        self.visiting.remove(&name);
        let r = r?;
        self.done.insert(name, r);
        Some(r)
    }

    /// An output of `n` past its first.
    fn further(&mut self, n: &'a Node, key: &'static str) -> Option<V> {
        Some(match key {
            "random" if n.kind == "voronoi" => {
                let metric = CELL_METRICS.iter().position(|o| *o == n.choice("metric")).unwrap_or(0) as f32;
                self.cell_more(n, metric, false)?
            }
            _ if n.kind != "picture" => self.vector_output(n, key)?,
            "normal" => self.picture(n, true)?,
            "alpha" => {
                let p = self.node(n)?;
                self.out(CHANNEL, Some(p), None, [0.0, 0.0, 0.0, 1.0])?
            }
            _ => {
                let p = self.node(n)?;
                self.out(LUMINANCE, Some(p), None, [0.0; 4])?
            }
        })
    }

    fn picture(&mut self, n: &Node, bends: bool) -> Option<V> {
        let own = n.choice("projection") == "own";
        let at = if own { None } else { self.place_of(n)? };
        let how = if n.choice("use") == "asColor" { Use::Color } else { Use::Data };
        let id = n.text("image").map_or(0, |hash| pictures::number(hash, how));
        let on_face = at.is_some_and(|v| self.laid.get(&v).is_some_and(|l| l.face.is_some()));
        let settings = picture_settings(n, bends, on_face);
        let (a, k) = if own {
            let a = [settings, param(n, "tilesY"), param(n, "strength"), param(n, "tilesX")];
            (a, [-param_default("picture", "width"), param(n, "turn"), param(n, "shiftX"), param(n, "shiftY")])
        } else {
            let k = [param(n, "width").max(0.01), param(n, "turn"), param(n, "offsetX"), param(n, "offsetY")];
            ([settings, param(n, "blend"), param(n, "strength"), 0.0], k)
        };
        let a = self.konst(a)?;
        self.step(Op { code: PICTURE, dst: None, a: Some(a), b: None, t: None, at, w: id as f32, k })
    }

    fn node(&mut self, n: &'a Node) -> Option<V> {
        let name = self.name(&n.id);
        if let Some(r) = self.done.get(&name) {
            return Some(*r);
        }
        // A stored graph may loop even though the editor refuses to link one.
        if !self.visiting.insert(n.id.clone()) {
            return None;
        }
        let r = self.node_ops(n);
        self.visiting.remove(&n.id);
        let r = r?;
        self.done.insert(name, r);
        Some(r)
    }

    fn node_ops(&mut self, n: &'a Node) -> Option<V> {
        let pat = [param(n, "scale"), param(n, "angle"), 0.0, 0.0];
        Some(match n.kind.as_str() {
            "noise" => {
                let k = [param(n, "scale"), param(n, "detail"), param(n, "roughness"), param(n, "distortion")];
                let lacunarity = param(n, "lacunarity");
                let at = self.place_of(n)?;
                let (dims, kind) = (n.choice("dims"), n.choice("kind"));
                if dims == "3d" && kind == "fractal" && lacunarity == 2.0 {
                    self.pattern(at, NOISE, None, None, k)?
                } else {
                    let kind = NOISE_KINDS.iter().position(|o| *o == kind).unwrap_or(0) as f32;
                    let dims = NOISE_DIMS.iter().position(|o| *o == dims).unwrap_or(0) as f32;
                    let x = self.konst([lacunarity, param(n, "offset"), param(n, "gain"), kind + 8.0 * dims])?;
                    let w = if n.input("w").is_some() { Some(self.input(n, "w")?) } else { None };
                    self.pattern(at, NOISE_KIND, Some(x), w, k)?
                }
            }
            "voronoi" => {
                let at = self.place_of(n)?;
                let metric = CELL_METRICS.iter().position(|o| *o == n.choice("metric")).unwrap_or(0) as f32;
                let feature = CELL_FEATURES.iter().position(|o| *o == n.choice("feature")).unwrap_or(0) as f32;
                if n.choice("feature") == "rounded" {
                    self.cell_more(n, metric, true)?
                } else if metric == 0.0 && feature == 0.0 {
                    self.pattern(at, VORONOI, None, None, pat)?
                } else {
                    self.pattern(at, CELLS, None, None, [param(n, "scale"), metric, feature, 0.0])?
                }
            }
            "wave" => {
                let at = self.place_of(n)?;
                let profile = WAVE_PROFILES.iter().position(|o| *o == n.choice("profile")).unwrap_or(0) as f32;
                self.pattern(at, WAVE, None, None, [pat[0], pat[1], param(n, "distortion"), profile])?
            }
            "picture" => self.picture(n, false)?,
            "scratches" | "brushed" => {
                let at = self.place_of(n)?;
                let code = if n.kind == "brushed" { BRUSHED } else { SCRATCHES };
                self.pattern(at, code, None, None, pat)?
            }
            "fresnel" => self.out(FRESNEL, None, None, [param(n, "power").max(0.01), 0.0, 0.0, 0.0])?,
            "edge" => {
                let side = EDGE_SIDES.iter().position(|o| *o == n.choice("side")).unwrap_or(0) as f32;
                let a = self.input(n, "breakup")?;
                self.out(EDGE, Some(a), None, [param(n, "width"), param(n, "softness"), side, 1.0])?
            }
            "occlusion" => self.out(OCCLUSION, None, None, [param(n, "reach"), 0.0, 0.0, 0.0])?,
            "rgb" => self.konst(colour(n, "color"))?,
            "value" => self.konst([param(n, "value"); 4])?,
            "ramp" => {
                let t = self.input(n, "t")?;
                let (a, b) = (self.konst(colour(n, "colorA"))?, self.konst(colour(n, "colorB"))?);
                self.mix(t, a, b)?
            }
            "mix" => {
                let (t, a, b) = (self.input(n, "t")?, self.input(n, "a")?, self.input(n, "b")?);
                self.mix(t, a, b)?
            }
            "colorramp" => {
                let t = self.input(n, "t")?;
                let text = n.text("stops");
                let same = (t, text.unwrap_or_default().to_string());
                if let Some(r) = self.ramps.get(&same) {
                    return Some(*r);
                }
                let stops = shader_graph::stops(text);
                let first = stops.first().map_or(0, |s| s.1);
                if let Some([t, ..]) = self.value(t) {
                    let colors: Vec<_> = stops.iter().map(|s| (s.0, look::linear(s.1, 1.0))).collect();
                    return self.konst(shader_mean::ramp_at(&colors, t));
                }
                // Its own CONST, not a shared one, since the segments fold into it.
                let r = self.fresh();
                let k = look::linear(first, 1.0);
                self.emit(Op { code: CONST, dst: Some(r), a: None, b: None, t: None, at: None, w: 0.0, k })?;
                for w in stops.windows(2) {
                    let [cr, cg, cb, _] = look::linear(w[1].1, 1.0);
                    let op = Op {
                        code: SEGMENT,
                        dst: Some(r),
                        a: Some(t),
                        b: None,
                        t: None,
                        at: None,
                        w: w[0].0,
                        k: [cr, cg, cb, w[1].0],
                    };
                    self.emit(op)?;
                }
                self.ramps.insert(same, r);
                r
            }
            "math" | "remap" | "blend" | "invert" | "huesat" | "brightness" | "gamma" | "curve" => self.tool_node(n)?,
            _ => self.vector_output(n, n.outputs().first()?.0)?,
        })
    }

    fn mix(&mut self, t: V, a: V, b: V) -> Option<V> {
        if a == b {
            return Some(a);
        }
        if let Some([t, ..]) = self.value(t) {
            let t = t.clamp(0.0, 1.0);
            if t <= 0.0 || t >= 1.0 {
                return Some(if t <= 0.0 { a } else { b });
            }
            if let Some((a, b)) = self.value(a).zip(self.value(b)) {
                return self.konst(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t));
            }
        }
        self.step(Op { code: MIX, dst: None, a: Some(a), b: Some(b), t: Some(t), at: None, w: 0.0, k: [0.0; 4] })
    }

    fn sink(&mut self, op: f32, from: Sink<'a>, k: [f32; 4]) -> Option<()> {
        let r = match from {
            Sink::Input(n, key) => self.input(n, key)?,
            Sink::Normal(p) => self.normal(p, "normal")?,
            Sink::Moved(p) => {
                let moved = self.moved(p)?;
                match self.source(p, "normal").filter(|_| !self.bends(p)) {
                    Some(src) => {
                        let bump = self.height(p, "normal", src)?;
                        self.plus(moved, bump)?
                    }
                    None => moved,
                }
            }
            Sink::Color(n, key) => {
                let (output, _) = self.fed(n, key)?;
                self.given(self.source(n, key)?, output)?
            }
        };
        self.sink_value(op, r, k)
    }

    fn sink_value(&mut self, op: f32, r: V, k: [f32; 4]) -> Option<()> {
        self.emit(Op { code: op, dst: None, a: Some(r), b: None, t: None, at: None, w: 0.0, k })?;
        self.full |= self.placed().len() > MAX_OPS;
        (!self.full).then_some(())
    }

    /// The program of a height in mm alone, None when it is 0 everywhere or does not fit.
    fn relief(mut self, height: impl FnOnce(&mut Self) -> Option<V>) -> Option<Arc<Program>> {
        self.moves = true;
        let v = height(&mut self)?;
        if self.value(v).is_some_and(|v| v[0] == 0.0) {
            return None;
        }
        self.sink_value(OUT_HEIGHT, v, [1.0, 1.0, 0.0, 0.0])?;
        self.allocate().map(Arc::new)
    }

    /// The steps something reads, in order: folded values leave their parts behind.
    fn live(&self) -> Vec<&Op> {
        let mut read = HashSet::new();
        let mut out: Vec<&Op> = vec![];
        for op in self.ops.iter().rev() {
            if op.dst.is_none_or(|v| read.contains(&v)) {
                read.extend(op.reads());
                read.extend(op.at.and_then(|v| self.laid.get(&v)?.face));
                read.extend(op.dst.and_then(|v| self.sunk.get(&v)));
                out.push(op);
            }
        }
        out.reverse();
        out
    }

    fn placed(&self) -> Vec<Op> {
        vectors::place_steps(self.live(), &self.laid, &self.sunk, self.lens)
    }

    /// What the Material node's linked inputs and the output's older inputs take from the graph, each with the
    /// input it stands for; the linked inputs no sink takes go to `skipped`.
    fn sinks(&self, skipped: &mut Vec<&'static str>) -> Vec<Wanted<'a>> {
        let mut out = vec![];
        let Some(o) = self.output() else { return out };
        if let Some(p) = self.surface() {
            out = self.material_sinks(p, skipped);
        }
        out.extend(self.older_sinks([Some(o); 3]));
        out
    }

    fn output(&self) -> Option<&'a Node> {
        self.g.node(&self.g.output).filter(|n| n.kind == OUTPUT)
    }

    /// The Material node on the output.
    fn surface(&self) -> Option<&'a Node> {
        self.source(self.output()?, "surface").filter(|p| p.kind == PRINCIPLED)
    }

    fn older_sinks(&self, older: Older<'a>) -> Vec<Wanted<'a>> {
        let fed = OLDER.iter().zip(older).filter_map(|((key, amount, op, _), o)| {
            let o = o.filter(|o| self.source(o, key).is_some())?;
            Some((*key, *op, Sink::Input(o, key), [older_amount(o, amount), 1.0, 0.0, 0.0]))
        });
        fed.collect()
    }

    /// What the Material node `p` takes from the graph.
    fn material_sinks(&self, p: &'a Node, skipped: &mut Vec<&'static str>) -> Vec<Wanted<'a>> {
        let mut out = vec![];
        for (key, op) in DRAWN {
            if let Some(src) = self.source(p, key) {
                let clear = op == OUT_BASE && src.kind == "picture" && self.fed(p, key).is_some_and(|f| f.0 == "color");
                let k = [1.0, if clear { SEE_THROUGH } else { 0.0 }, 0.0, 0.0];
                out.push((key, op, Sink::Input(p, key), k));
            }
        }
        match self.source(p, "normal") {
            Some(b) if b.kind == "bump" => {
                let k = [param(b, "strength"), param(b, "distance"), 0.0, 0.0];
                out.push(("normal", OUT_HEIGHT, Sink::Input(b, "height"), k));
            }
            Some(b) if self.fed(p, "normal").is_some_and(|f| shader_graph::gives_place(b, f.0)) => {}
            Some(_) if self.fed(p, "normal").is_some_and(|f| f.1 == Socket::Vector) => {
                out.push(("normal", OUT_NORMAL, Sink::Normal(p), [1.0, 0.0, 0.0, 0.0]));
            }
            Some(_) if self.fed(p, "normal").is_some_and(|f| matches!(f.1, Socket::Float | Socket::Color)) => {
                let k = [param_default("bump", "strength"), param_default("bump", "distance"), 0.0, 0.0];
                out.push(("normal", OUT_HEIGHT, Sink::Input(p, "normal"), k));
            }
            Some(_) => skipped.push("normal"),
            None => {}
        }
        if self.source(p, "displacement").is_some() {
            out.push(("displacement", OUT_HEIGHT, Sink::Moved(p), [1.0, 1.0, 0.0, 0.0]));
        }
        let inputs = p.spec().map(|s| s.inputs).unwrap_or_default();
        skipped.extend(inputs.iter().map(|i| i.key).filter(|k| !drawn(k) && self.source(p, k).is_some()));
        for s in PARAMS {
            let Some(src) = self.source(p, s.key) else { continue };
            let k = [s.slot as f32, s.range.0, s.range.1, s.times];
            // A color drives the light itself, its hue and its strength, a value the strength of the base color.
            let glows = s.key == "emission" && self.fed(p, s.key).is_some_and(|f| f.1 == Socket::Color);
            if glows && src.spec().is_some() {
                let k = [shader_mean::GLOW as f32, k[1], k[2], k[3]];
                out.push((s.key, OUT_PARAM, Sink::Color(p, s.key), k));
            } else {
                out.push((s.key, OUT_PARAM, Sink::Input(p, s.key), k));
            }
        }
        out
    }

    /// The ops with registers given out, each freed after its last read; None when more are live at once than fit.
    fn allocate(&self) -> Option<Program> {
        let ops = self.placed();
        if ops.len() > MAX_OPS {
            return None;
        }
        given_registers(&ops).or_else(|| {
            let ops = constants_apart(ops, self.vregs);
            (ops.len() <= MAX_OPS).then(|| given_registers(&ops)).flatten()
        })
    }
}

/// The steps with a constant of its own right before each one that reads any, so none is held in between.
fn constants_apart(ops: Vec<Op>, mut next: V) -> Vec<Op> {
    let mut writes: HashMap<V, usize> = HashMap::new();
    ops.iter().filter_map(|op| op.dst).for_each(|v| *writes.entry(v).or_default() += 1);
    // One a ramp's segments fold into is no constant.
    let known: HashMap<V, [f32; 4]> = ops
        .iter()
        .filter(|op| op.code == CONST)
        .filter_map(|op| Some((op.dst?, op.k)))
        .filter(|c| writes[&c.0] == 1)
        .collect();
    let mut out = Vec::with_capacity(ops.len());
    for mut op in ops {
        if op.dst.is_some_and(|v| known.contains_key(&v)) {
            continue;
        }
        let mut own: Vec<(V, V)> = vec![];
        for v in [&mut op.a, &mut op.b, &mut op.t].into_iter().filter_map(Option::as_mut) {
            let Some(k) = known.get(v) else { continue };
            let new = own.iter().find(|o| o.0 == *v).map(|o| o.1).unwrap_or_else(|| {
                next += 1;
                own.push((*v, next));
                let dst = Some(next);
                out.push(Op { code: CONST, dst, a: None, b: None, t: None, at: None, w: 0.0, k: *k });
                next
            });
            *v = new;
        }
        out.push(op);
    }
    out
}

/// The program of `ops`, None when more values are live at once than there are registers.
fn given_registers(ops: &[Op]) -> Option<Program> {
    let mut last = HashMap::new();
    for (i, op) in ops.iter().enumerate() {
        for v in op.reads().chain(op.dst) {
            last.insert(v, i);
        }
    }
    let mut free: Vec<usize> = (0..SCRATCH).rev().collect();
    let mut held: HashMap<V, usize> = HashMap::new();
    let mut p = vec![[0.0f32; 4]; 1 + 2 * ops.len()];
    p[0][0] = ops.len() as f32;
    for (i, op) in ops.iter().enumerate() {
        let reg = |v: Option<V>| v.and_then(|v| held.get(&v)).map_or(0.0, |r| *r as f32);
        let (a, b, t) = (reg(op.a), reg(op.b), reg(op.t));
        // The interpreter reads every operand before it writes, so what dies here frees its register for dst.
        let dying: Vec<V> = op.reads().filter(|v| last[v] == i && Some(*v) != op.dst).collect();
        for v in dying {
            if let Some(r) = held.remove(&v) {
                free.push(r);
            }
        }
        let dst = match op.dst {
            None => SCRATCH,
            Some(v) => match held.get(&v) {
                Some(r) => *r,
                None => {
                    let r = free.pop()?;
                    held.insert(v, r);
                    r
                }
            },
        };
        if let Some(v) = op.dst.filter(|v| last[v] == i) {
            free.extend(held.remove(&v));
        }
        let mut k = op.k;
        if op.t.is_some() {
            k[0] = t;
        }
        p[1 + 2 * i] = [op.code, dst as f32, a, b];
        if [SEGMENT, PICTURE, tools::CURVE].contains(&op.code) {
            p[1 + 2 * i][3] = op.w;
        }
        p[2 + 2 * i] = k;
    }
    ops.iter().any(|op| (OUT_BASE..=OUT_PARAM).contains(&op.code)).then(|| {
        let driven = shader_mean::driven(&p);
        Program(p.into(), driven, None)
    })
}

#[derive(Clone, Copy)]
enum Sink<'a> {
    Input(&'a Node, &'static str),
    /// What bends the Material node's surface, see [`Compiler::normal`].
    Normal(&'a Node),
    /// How far its surface moves out with what bumps it, so it also shows where no moved mesh is drawn.
    Moved(&'a Node),
    /// A color source as it is, into an input that reads a value as well.
    Color(&'a Node, &'static str),
}
