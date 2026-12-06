//! A material's node graph compiled to the op list `fundacad_tracer::GRAPH_WGSL` interprets, so the studio view and
//! the tracer draw the same patterns from one storage of the program, with no shader built per material.

use std::collections::HashMap;

#[cfg(test)]
#[path = "shader_program_tests.rs"]
mod tests;

use super::look;
use super::shader_graph::{self, Graph, Node, Param, MATH_OPS, OUTPUT, PRINCIPLED};

/// The program's vec4s: a header, then two per instruction.
pub const LEN: usize = 48;
const MAX_OPS: usize = (LEN - 1) / 2;
const REGS: usize = 12;
/// Where sinks write the value nothing reads.
const SCRATCH: usize = REGS - 1;

const CONST: f32 = 1.0;
const NOISE: f32 = 2.0;
const VORONOI: f32 = 3.0;
const WAVE: f32 = 4.0;
const SCRATCHES: f32 = 5.0;
const BRUSHED: f32 = 6.0;
const FRESNEL: f32 = 7.0;
const MIX: f32 = 8.0;
const SEGMENT: f32 = 9.0;
const MATH: f32 = 10.0;
const OUT_BASE: f32 = 20.0;
const OUT_ROUGH: f32 = 21.0;
const OUT_METAL: f32 = 22.0;
const OUT_HEIGHT: f32 = 23.0;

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

    /// The header and the instructions, what the tracer uploads; empty for no program.
    pub fn used(&self) -> &[[f32; 4]] {
        if self.is_empty() {
            &[]
        } else {
            &self.0[..1 + 2 * self.ops()]
        }
    }
}

/// The program for `g`, empty when it changes nothing the renderers draw or does not fit.
pub fn compile(g: &Graph) -> Program {
    let mut c = Compiler { g, ops: vec![], regs: 0, done: HashMap::new() };
    if c.sinks().is_none() || !c.ops.iter().any(|op| op[0][0] >= OUT_BASE) {
        return Program::default();
    }
    let mut p = Program::default();
    p.0[0][0] = c.ops.len() as f32;
    for (i, [h, k]) in c.ops.iter().enumerate() {
        p.0[1 + 2 * i] = *h;
        p.0[2 + 2 * i] = *k;
    }
    p
}

struct Compiler<'a> {
    g: &'a Graph,
    ops: Vec<[[f32; 4]; 2]>,
    regs: usize,
    done: HashMap<String, usize>,
}

fn param(n: &Node, key: &str) -> f32 {
    let spec = n.spec().and_then(|s| s.params.iter().find(|p| p.0 == key));
    let default = match spec.map(|p| p.1) {
        Some(Param::Float { default, .. }) => default,
        _ => 0.0,
    };
    n.number(key, default)
}

fn colour(n: &Node, key: &str) -> [f32; 4] {
    let default = match n.spec().and_then(|s| s.params.iter().find(|p| p.0 == key)).map(|p| p.1) {
        Some(Param::Colour(c)) => c,
        _ => 0x808080,
    };
    look::linear(shader_graph::colour_param(n, key, default), 1.0)
}

impl<'a> Compiler<'a> {
    fn emit(&mut self, h: [f32; 4], k: [f32; 4]) -> Option<()> {
        (self.ops.len() < MAX_OPS).then(|| self.ops.push([h, k]))
    }

    fn reg(&mut self) -> Option<usize> {
        (self.regs < SCRATCH).then(|| {
            self.regs += 1;
            self.regs - 1
        })
    }

    fn konst(&mut self, v: [f32; 4]) -> Option<usize> {
        let r = self.reg()?;
        self.emit([CONST, r as f32, 0.0, 0.0], v)?;
        Some(r)
    }

    /// The node feeding `key` of `n`, a muted one counting as none.
    fn source(&self, n: &Node, key: &str) -> Option<&'a Node> {
        let id = n.links.get(key)?;
        self.g.node(id).filter(|s| !s.muted)
    }

    /// The register holding `key` of `n`: what feeds it, else the input's own value.
    fn input(&mut self, n: &Node, key: &str) -> Option<usize> {
        match self.source(n, key) {
            Some(src) => self.node(src),
            None => {
                let d = n.input(key).map_or(0.0, |i| n.number(key, i.default));
                self.konst([d; 4])
            }
        }
    }

    fn pattern(&mut self, op: f32, k: [f32; 4]) -> Option<usize> {
        let r = self.reg()?;
        self.emit([op, r as f32, 0.0, 0.0], k)?;
        Some(r)
    }

    fn node(&mut self, n: &'a Node) -> Option<usize> {
        if let Some(r) = self.done.get(&n.id) {
            return Some(*r);
        }
        let pat = |op| (op, [param(n, "scale"), param(n, "angle"), 0.0, 0.0]);
        let r = match n.kind.as_str() {
            "noise" => {
                let k = [param(n, "scale"), param(n, "detail"), param(n, "roughness"), param(n, "distortion")];
                self.pattern(NOISE, k)?
            }
            "voronoi" | "wave" | "scratches" | "brushed" => {
                let op = match n.kind.as_str() {
                    "voronoi" => VORONOI,
                    "wave" => WAVE,
                    "scratches" => SCRATCHES,
                    _ => BRUSHED,
                };
                let (op, k) = pat(op);
                self.pattern(op, k)?
            }
            "fresnel" => self.pattern(FRESNEL, [param(n, "power"), 0.0, 0.0, 0.0])?,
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
                let r = self.konst(look::linear(first, 1.0))?;
                for w in stops.windows(2) {
                    let [cr, cg, cb, _] = look::linear(w[1].1, 1.0);
                    self.emit([SEGMENT, r as f32, t as f32, w[0].0], [cr, cg, cb, w[1].0])?;
                }
                r
            }
            "math" => {
                let (a, b) = (self.input(n, "a")?, self.input(n, "b")?);
                let op = n.text("op").and_then(|o| MATH_OPS.iter().position(|m| *m == o)).unwrap_or(0);
                let r = self.reg()?;
                self.emit([MATH, r as f32, a as f32, b as f32], [op as f32, 0.0, 0.0, 0.0])?;
                r
            }
            _ => return None,
        };
        self.done.insert(n.id.clone(), r);
        Some(r)
    }

    fn mix(&mut self, t: usize, a: usize, b: usize) -> Option<usize> {
        let r = self.reg()?;
        self.emit([MIX, r as f32, a as f32, b as f32], [t as f32, 0.0, 0.0, 0.0])?;
        Some(r)
    }

    fn sink(&mut self, op: f32, from: usize, k: [f32; 4]) -> Option<()> {
        self.emit([op, SCRATCH as f32, from as f32, 0.0], k)
    }

    /// What the Principled BSDF's linked inputs and the output's older inputs take from the graph.
    fn sinks(&mut self) -> Option<()> {
        let out = self.g.node(&self.g.output).filter(|n| n.kind == OUTPUT)?;
        if let Some(p) = self.source(out, "surface").filter(|p| p.kind == PRINCIPLED) {
            for (key, op) in [("baseColor", OUT_BASE), ("roughness", OUT_ROUGH), ("metallic", OUT_METAL)] {
                if let Some(src) = self.source(p, key) {
                    let r = self.node(src)?;
                    self.sink(op, r, [1.0, 0.0, 0.0, 0.0])?;
                }
            }
            if let Some(b) = self.source(p, "normal").filter(|b| b.kind == "bump") {
                let h = self.input(b, "height")?;
                self.sink(OUT_HEIGHT, h, [param(b, "strength"), param(b, "distance"), 0.0, 0.0])?;
            }
        }
        for (key, amount, op) in [
            ("color", "colorAmount", OUT_BASE),
            ("roughness", "roughAmount", OUT_ROUGH),
            ("bump", "bumpAmount", OUT_HEIGHT),
        ] {
            let Some(src) = self.source(out, key) else { continue };
            let r = self.node(src)?;
            let a = out.number(amount, 0.5).clamp(0.0, 1.0);
            self.sink(op, r, [a, 1.0, 0.0, 0.0])?;
        }
        Some(())
    }
}
