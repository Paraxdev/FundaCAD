//! A material's node graph compiled to the op list `fundacad_tracer::GRAPH_WGSL` interprets, so the studio view and
//! the tracer draw the same patterns from one storage of the program, with no shader built per material.

use std::collections::{HashMap, HashSet};

#[cfg(test)]
#[path = "shader_program_tests.rs"]
mod tests;

use super::look;
use super::pictures::{self, Use};
use super::shader_graph::{
    self, Convert, Graph, Node, Param, Socket, AXES, CELL_FEATURES, CELL_METRICS, EDGE_SIDES, MATH_OPS, NOISE_DIMS,
    NOISE_KINDS, OUTPUT, PRINCIPLED, PROJECTIONS, REPEATS, WAVE_PROFILES,
};

/// The program's vec4s: a header, then two per instruction.
pub const LEN: usize = 66;
/// What a graph may take of it, the rest is for the wear drawn over it, [`super::wear`].
pub const MAX_OPS: usize = 23;
const REGS: usize = 12;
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
/// Every op code the compiler emits, each one graph.wgsl must interpret.
#[cfg(test)]
pub const CODES: [f32; 25] = [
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
    OUT_BASE,
    OUT_ROUGH,
    OUT_METAL,
    OUT_HEIGHT,
    OUT_NORMAL,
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
/// A picture into the base color: its transparent parts keep the material's own.
const SEE_THROUGH: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Program(pub [[f32; 4]; LEN]);

impl Default for Program {
    fn default() -> Self {
        Program([[0.0; 4]; LEN])
    }
}

impl Program {
    pub fn ops(&self) -> usize {
        self.0[0][0] as usize
    }

    pub fn is_empty(&self) -> bool {
        self.ops() == 0
    }

    /// The program for a body whose box is `lo` to `hi`, which its pictures are projected from.
    pub fn placed(mut self, (lo, hi): (glam::Vec3, glam::Vec3)) -> Program {
        if !self.is_empty() {
            let (center, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
            self.0[0][1..].copy_from_slice(&center.to_array());
            self.0[1 + 2 * self.ops()] = half.extend(0.0).to_array();
        }
        self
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

/// The settings of a Picture node as picture.wgsl unpacks them, `bends` for its normal map output.
fn picture_settings(n: &Node, bends: bool) -> f32 {
    let at = |key: &str, options: &[&str]| options.iter().position(|o| *o == n.choice(key)).unwrap_or(0);
    let axis = [2, 0, 1][at("axis", &AXES)];
    let bits = at("projection", &PROJECTIONS)
        | axis << 2
        | at("repeat", &REPEATS) << 4
        | usize::from(n.choice("pixels") == "sharp") << 6
        | usize::from(n.choice("use") != "asColor") << 7
        | usize::from(bends) << 8;
    bits as f32
}

/// The program for `g`, empty when it changes nothing the renderers draw.
pub fn compile(g: &Graph) -> Program {
    compile_report(g).0
}

/// The program for `g` and the inputs it leaves undrawn: a linked one the renderers do not take yet, or one whose
/// nodes do not fit the program or are not drawn, which is dropped alone.
pub fn compile_report(g: &Graph) -> (Program, Vec<&'static str>) {
    let mut c =
        Compiler { g, ops: vec![], vregs: 0, done: HashMap::new(), konsts: HashMap::new(), visiting: HashSet::new() };
    let mut skipped = vec![];
    let mut sinks = vec![];
    for (key, op, from, k) in c.sinks(&mut skipped) {
        let mark = c.mark();
        if c.sink(op, from, k).is_some() {
            sinks.push((key, mark));
        } else {
            c.back_to(mark);
            skipped.push(key);
        }
    }
    let program = loop {
        if let Some(p) = c.allocate() {
            break p;
        }
        // More values live at once than there are registers: the last sink goes, and the ones before it stay.
        let Some((key, mark)) = sinks.pop() else { break Program::default() };
        c.back_to(mark);
        skipped.push(key);
    };
    (program, skipped)
}

/// The program that ends at `node`'s output, written to the base colour sink, what its preview shows. None for a
/// node with no value or colour output, or one whose chain does not fit the program.
pub fn preview(g: &Graph, node: &str) -> Option<Program> {
    let n = g.node(node)?;
    if !matches!(n.output(), Some(Socket::Float | Socket::Color)) {
        return None;
    }
    let mut c =
        Compiler { g, ops: vec![], vregs: 0, done: HashMap::new(), konsts: HashMap::new(), visiting: HashSet::new() };
    let r = c.node(n)?;
    let k = [1.0, if n.kind == "picture" { SEE_THROUGH } else { 0.0 }, 0.0, 0.0];
    c.emit(Op { code: OUT_BASE, dst: None, a: Some(r), b: None, t: None, w: 0.0, k })?;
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
    /// MIX reads its factor from k.x, a register too.
    t: Option<V>,
    /// SEGMENT's start position or PICTURE's number, in the header's w.
    w: f32,
    k: [f32; 4],
}

impl Op {
    fn reads(&self) -> impl Iterator<Item = V> + '_ {
        // SEGMENT folds into the register it writes, so it reads it too.
        let own = (self.code == SEGMENT).then_some(self.dst).flatten();
        [self.a, self.b, self.t, own].into_iter().flatten()
    }
}

struct Compiler<'a> {
    g: &'a Graph,
    ops: Vec<Op>,
    vregs: usize,
    done: HashMap<String, V>,
    konsts: HashMap<[u32; 4], V>,
    visiting: HashSet<String>,
}

struct Mark {
    ops: usize,
    done: HashMap<String, V>,
    konsts: HashMap<[u32; 4], V>,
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

fn colour(n: &Node, key: &str) -> [f32; 4] {
    let default = match n.spec().and_then(|s| s.params.iter().find(|p| p.0 == key)).map(|p| p.1) {
        Some(Param::Colour(c)) => c,
        _ => 0x808080,
    };
    look::linear(shader_graph::colour_param(n, key, default), 1.0)
}

/// The Material node inputs the renderers take from the graph, and the ones they do not yet.
const DRAWN: [(&str, f32); 3] = [("baseColor", OUT_BASE), ("roughness", OUT_ROUGH), ("metallic", OUT_METAL)];
const UNDRAWN: [&str; 12] = [
    "ior",
    "transmission",
    "dispersion",
    "tint",
    "tintDepth",
    "subsurface",
    "subsurfaceRadius",
    "emission",
    "coat",
    "coatRoughness",
    "film",
    "filmIor",
];

/// Whether the renderers draw what a link into the Material node's `key` input carries.
pub fn drawn(key: &str) -> bool {
    key == "normal" || DRAWN.iter().any(|d| d.0 == key)
}

impl<'a> Compiler<'a> {
    fn mark(&self) -> Mark {
        Mark { ops: self.ops.len(), done: self.done.clone(), konsts: self.konsts.clone() }
    }

    fn back_to(&mut self, m: Mark) {
        self.ops.truncate(m.ops);
        self.done = m.done;
        self.konsts = m.konsts;
    }

    fn emit(&mut self, op: Op) -> Option<()> {
        (self.ops.len() < MAX_OPS).then(|| self.ops.push(op))
    }

    fn fresh(&mut self) -> V {
        self.vregs += 1;
        self.vregs - 1
    }

    fn out(&mut self, code: f32, a: Option<V>, b: Option<V>, k: [f32; 4]) -> Option<V> {
        let dst = self.fresh();
        self.emit(Op { code, dst: Some(dst), a, b, t: None, w: 0.0, k })?;
        Some(dst)
    }

    fn konst(&mut self, v: [f32; 4]) -> Option<V> {
        let bits = v.map(f32::to_bits);
        if let Some(r) = self.konsts.get(&bits) {
            return Some(*r);
        }
        let r = self.out(CONST, None, None, v)?;
        self.konsts.insert(bits, r);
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
                let luminance = match want.and_then(|want| shader_graph::conversion(gives, want)) {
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
            None => {
                let d = n.input(key).map_or(0.0, |i| n.number(key, i.default));
                self.konst([d; 4])
            }
        }
    }

    /// The value of output `key` of `n`.
    fn given(&mut self, n: &'a Node, key: &'static str) -> Option<V> {
        if n.kind != "picture" || key == "color" {
            return self.node(n);
        }
        let name = n.reference(key);
        if let Some(r) = self.done.get(&name) {
            return Some(*r);
        }
        let r = match key {
            "normal" => self.picture(n, true)?,
            "alpha" => {
                let p = self.node(n)?;
                self.out(CHANNEL, Some(p), None, [0.0, 0.0, 0.0, 1.0])?
            }
            _ => {
                let p = self.node(n)?;
                self.out(LUMINANCE, Some(p), None, [0.0; 4])?
            }
        };
        self.done.insert(name, r);
        Some(r)
    }

    fn picture(&mut self, n: &Node, bends: bool) -> Option<V> {
        let how = if n.choice("use") == "asColor" { Use::Color } else { Use::Data };
        let id = n.text("image").map_or(0, |hash| pictures::number(hash, how));
        let a = self.konst([picture_settings(n, bends), param(n, "blend"), param(n, "strength"), 0.0])?;
        let dst = self.fresh();
        let k = [param(n, "width").max(0.01), param(n, "turn"), param(n, "offsetX"), param(n, "offsetY")];
        self.emit(Op { code: PICTURE, dst: Some(dst), a: Some(a), b: None, t: None, w: id as f32, k })?;
        Some(dst)
    }

    fn node(&mut self, n: &'a Node) -> Option<V> {
        if let Some(r) = self.done.get(&n.id) {
            return Some(*r);
        }
        // A stored graph may loop even though the editor refuses to link one.
        if !self.visiting.insert(n.id.clone()) {
            return None;
        }
        let r = self.node_ops(n);
        self.visiting.remove(&n.id);
        let r = r?;
        self.done.insert(n.id.clone(), r);
        Some(r)
    }

    fn node_ops(&mut self, n: &'a Node) -> Option<V> {
        let pat = [param(n, "scale"), param(n, "angle"), 0.0, 0.0];
        Some(match n.kind.as_str() {
            "noise" => {
                let k = [param(n, "scale"), param(n, "detail"), param(n, "roughness"), param(n, "distortion")];
                let lacunarity = param(n, "lacunarity");
                let (dims, kind) = (n.choice("dims"), n.choice("kind"));
                if dims == "3d" && kind == "fractal" && lacunarity == 2.0 {
                    self.out(NOISE, None, None, k)?
                } else {
                    let kind = NOISE_KINDS.iter().position(|o| *o == kind).unwrap_or(0) as f32;
                    let dims = NOISE_DIMS.iter().position(|o| *o == dims).unwrap_or(0) as f32;
                    let x = self.konst([lacunarity, param(n, "offset"), param(n, "gain"), kind + 8.0 * dims])?;
                    let w = if n.input("w").is_some() { Some(self.input(n, "w")?) } else { None };
                    self.out(NOISE_KIND, Some(x), w, k)?
                }
            }
            "voronoi" => {
                let metric = CELL_METRICS.iter().position(|o| *o == n.choice("metric")).unwrap_or(0) as f32;
                let feature = CELL_FEATURES.iter().position(|o| *o == n.choice("feature")).unwrap_or(0) as f32;
                if metric == 0.0 && feature == 0.0 {
                    self.out(VORONOI, None, None, pat)?
                } else {
                    self.out(CELLS, None, None, [param(n, "scale"), metric, feature, 0.0])?
                }
            }
            "wave" => {
                let profile = WAVE_PROFILES.iter().position(|o| *o == n.choice("profile")).unwrap_or(0) as f32;
                self.out(WAVE, None, None, [pat[0], pat[1], param(n, "distortion"), profile])?
            }
            "picture" => self.picture(n, false)?,
            "scratches" => self.out(SCRATCHES, None, None, pat)?,
            "brushed" => self.out(BRUSHED, None, None, pat)?,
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
                let stops = shader_graph::stops(n.text("stops"));
                let first = stops.first().map_or(0, |s| s.1);
                // Its own CONST, not a shared one, since the segments fold into it.
                let r = self.out(CONST, None, None, look::linear(first, 1.0))?;
                for w in stops.windows(2) {
                    let [cr, cg, cb, _] = look::linear(w[1].1, 1.0);
                    let op = Op {
                        code: SEGMENT,
                        dst: Some(r),
                        a: Some(t),
                        b: None,
                        t: None,
                        w: w[0].0,
                        k: [cr, cg, cb, w[1].0],
                    };
                    self.emit(op)?;
                }
                r
            }
            "math" => {
                let (a, b) = (self.input(n, "a")?, self.input(n, "b")?);
                let op = n.text("op").and_then(|o| MATH_OPS.iter().position(|m| *m == o)).unwrap_or(0);
                self.out(MATH, Some(a), Some(b), [op as f32, 0.0, 0.0, 0.0])?
            }
            _ => return None,
        })
    }

    fn mix(&mut self, t: V, a: V, b: V) -> Option<V> {
        let dst = self.fresh();
        self.emit(Op { code: MIX, dst: Some(dst), a: Some(a), b: Some(b), t: Some(t), w: 0.0, k: [0.0; 4] })?;
        Some(dst)
    }

    fn sink(&mut self, op: f32, from: Sink<'a>, k: [f32; 4]) -> Option<()> {
        let Sink::Input(n, key) = from;
        let r = self.input(n, key)?;
        self.emit(Op { code: op, dst: None, a: Some(r), b: None, t: None, w: 0.0, k })
    }

    /// What the Material node's linked inputs and the output's older inputs take from the graph, each with the
    /// input it stands for; the linked inputs no sink takes go to `skipped`.
    fn sinks(&self, skipped: &mut Vec<&'static str>) -> Vec<(&'static str, f32, Sink<'a>, [f32; 4])> {
        let mut out = vec![];
        let Some(o) = self.g.node(&self.g.output).filter(|n| n.kind == OUTPUT) else { return out };
        if let Some(p) = self.source(o, "surface").filter(|p| p.kind == PRINCIPLED) {
            for (key, op) in DRAWN {
                if let Some(src) = self.source(p, key) {
                    let clear =
                        op == OUT_BASE && src.kind == "picture" && self.fed(p, key).is_some_and(|f| f.0 == "color");
                    let k = [1.0, if clear { SEE_THROUGH } else { 0.0 }, 0.0, 0.0];
                    out.push((key, op, Sink::Input(p, key), k));
                }
            }
            match self.source(p, "normal") {
                Some(b) if b.kind == "bump" => {
                    let k = [param(b, "strength"), param(b, "distance"), 0.0, 0.0];
                    out.push(("normal", OUT_HEIGHT, Sink::Input(b, "height"), k));
                }
                Some(src) if src.kind == "picture" && self.fed(p, "normal").is_some_and(|f| f.1 == Socket::Vector) => {
                    out.push(("normal", OUT_NORMAL, Sink::Input(p, "normal"), [1.0, 0.0, 0.0, 0.0]));
                }
                Some(_) if self.fed(p, "normal").is_some_and(|f| matches!(f.1, Socket::Float | Socket::Color)) => {
                    let k = [param_default("bump", "strength"), param_default("bump", "distance"), 0.0, 0.0];
                    out.push(("normal", OUT_HEIGHT, Sink::Input(p, "normal"), k));
                }
                Some(_) => skipped.push("normal"),
                None => {}
            }
            skipped.extend(UNDRAWN.into_iter().filter(|key| self.source(p, key).is_some()));
        }
        for (key, amount, op) in [
            ("color", "colorAmount", OUT_BASE),
            ("roughness", "roughAmount", OUT_ROUGH),
            ("bump", "bumpAmount", OUT_HEIGHT),
        ] {
            if self.source(o, key).is_none() {
                continue;
            }
            let a = o.number(amount, 0.5).clamp(0.0, 1.0);
            out.push((key, op, Sink::Input(o, key), [a, 1.0, 0.0, 0.0]));
        }
        out
    }

    /// The ops with registers given out, each freed after its last read; None when more are live at once than fit.
    fn allocate(&self) -> Option<Program> {
        let mut last = HashMap::new();
        for (i, op) in self.ops.iter().enumerate() {
            for v in op.reads().chain(op.dst) {
                last.insert(v, i);
            }
        }
        let mut free: Vec<usize> = (0..SCRATCH).rev().collect();
        let mut held: HashMap<V, usize> = HashMap::new();
        let mut p = Program::default();
        p.0[0][0] = self.ops.len() as f32;
        for (i, op) in self.ops.iter().enumerate() {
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
            if op.code == MIX {
                k[0] = t;
            }
            p.0[1 + 2 * i] = [op.code, dst as f32, a, b];
            if op.code == SEGMENT || op.code == PICTURE {
                p.0[1 + 2 * i][3] = op.w;
            }
            p.0[2 + 2 * i] = k;
        }
        (self.ops.iter().any(|op| (OUT_BASE..EDGE).contains(&op.code))).then_some(p)
    }
}

#[derive(Clone, Copy)]
enum Sink<'a> {
    Input(&'a Node, &'static str),
}
