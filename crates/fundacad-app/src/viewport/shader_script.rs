//! The Script node: a pattern written in Open Shading Language, read by the fundacad-osl crate, whose inputs and
//! outputs become the node's own and whose steps go into the program.

#[cfg(test)]
#[path = "shader_script_tests.rs"]
mod tests;

use std::sync::{Mutex, PoisonError};

use fundacad_osl::{self as osl, Flat, Given, Global, Kind, One, Script, Step, Two};

use super::vectors::{CHOOSE, CROSS, NORMALIZE, PLACE, VECTOR, VIEW};
use super::*;
use crate::viewport::shader_graph::{Input, Spec};

pub const SCRIPT: &str = "script";
/// Where the node keeps its source, and how many mm one unit of the script is.
pub const CODE: &str = "code";
pub const UNIT: &str = "unit";
pub const UNIT_MM: f32 = 10.0;

/// What a new node draws.
pub use fundacad_osl::STARTER;

pub const SPECS: [Spec; 1] = [Spec {
    kind: SCRIPT,
    group: "patterns",
    // The starter's, a node's own come from its script.
    outputs: &[("color", Socket::Color), ("value", Socket::Float)],
    inputs: &[],
    params: &[(CODE, Param::Code), (UNIT, Param::Float { lo: 0.1, hi: 1000.0, default: UNIT_MM })],
}];

/// A script as nodes show it.
pub struct Read {
    source: String,
    pub script: Result<Script, osl::Error>,
    /// The sockets of the script's inputs and of its outputs, in its order.
    pub inputs: Vec<Input>,
    pub outputs: Vec<(&'static str, Socket)>,
}

/// The last scripts read, as the editor asks for a node's sockets many times in a frame.
static READ: Mutex<Vec<Arc<Read>>> = Mutex::new(vec![]);
const KEPT: usize = 128;
/// Scripts worked out with what their inputs hold, as a drag of another node leaves them alone.
static FLAT: Mutex<Vec<Worked>> = Mutex::new(vec![]);
const FLATS: usize = 64;

struct Worked {
    read: Arc<Read>,
    given: Vec<Given>,
    flat: Result<Arc<Flat>, osl::Error>,
}

/// One copy of each name a script gives a socket, since sockets go by names that live as long as the app.
fn interned(name: &str) -> &'static str {
    static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    let names = names.get_or_insert_default();
    if let Some(known) = names.get(name) {
        return known;
    }
    let kept: &'static str = Box::leak(name.into());
    names.insert(kept);
    kept
}

/// The most a float's slider reaches when the script does not say.
fn range(default: f32) -> (f32, f32) {
    let most = if default.abs() <= 1.0 { 1.0 } else { (4.0 * default.abs()).ceil() };
    (if default < 0.0 { -most } else { 0.0 }, most)
}

fn socket(i: &osl::Input, key: &'static str) -> Input {
    let default = i.default.map_or(0.0, |d| d[0]);
    let (lo, hi) = range(default);
    let (lo, hi) = (i.min.unwrap_or(lo.min(i.max.unwrap_or(lo))), i.max.unwrap_or(hi));
    let (lo, hi) = (lo.min(default), hi.max(default).max(lo + 1e-3));
    let (socket, lo, hi) = match i.kind {
        Kind::Float => (Socket::Float, lo, hi),
        Kind::Int => (Socket::Whole, lo.round(), hi.round().max(lo.round() + 1.0)),
        Kind::Bool => (Socket::Switch, 0.0, 1.0),
        Kind::Color => (Socket::Color, 0.0, 1.0),
        Kind::Point | Kind::Vector => (Socket::Vector, 0.0, 1.0),
    };
    Input { key, socket, lo, hi, default }
}

/// The sockets of `source`, or why it cannot be drawn.
pub fn read(source: &str) -> Arc<Read> {
    let held = |all: &mut Vec<Arc<Read>>| {
        let at = all.iter().position(|r| r.source == source)?;
        all[..=at].rotate_right(1);
        Some(all[0].clone())
    };
    let kept = || READ.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(r) = held(&mut kept()) {
        return r;
    }
    let script = Script::read(source);
    let inputs = script.iter().flat_map(|s| s.inputs.iter().zip(s.keys(&[CODE, UNIT], &["Color"])));
    let inputs = inputs.map(|(i, key)| socket(i, interned(&key))).collect();
    let gives = |kind| match kind {
        Kind::Color => Socket::Color,
        Kind::Point | Kind::Vector => Socket::Vector,
        Kind::Float | Kind::Int | Kind::Bool => Socket::Float,
    };
    let outputs = script.iter().flat_map(|s| &s.outputs).map(|o| (interned(&o.name), gives(o.kind))).collect();
    let r = Arc::new(Read { source: source.into(), script, inputs, outputs });
    let mut all = kept();
    all.insert(0, r.clone());
    all.truncate(KEPT);
    r
}

impl Read {
    /// The steps with the inputs as given.
    fn flat(self: &Arc<Self>, given: Vec<Given>) -> Result<Arc<Flat>, osl::Error> {
        let kept = || FLAT.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let mut all = kept();
            if let Some(at) = all.iter().position(|w| Arc::ptr_eq(&w.read, self) && w.given == given) {
                all[..=at].rotate_right(1);
                return all[0].flat.clone();
            }
        }
        let script = self.script.as_ref().map_err(Clone::clone)?;
        let of = |name: &str| {
            let at = script.inputs.iter().position(|i| i.name == name);
            at.and_then(|i| given.get(i)).copied().unwrap_or(Given::Default)
        };
        let flat = script.flat(&of).map(Arc::new);
        let mut all = kept();
        all.insert(0, Worked { read: self.clone(), given, flat: flat.clone() });
        all.truncate(FLATS);
        flat
    }

    fn kind(&self, input: usize) -> Option<Kind> {
        Some(self.script.as_ref().ok()?.inputs.get(input)?.kind)
    }

    /// What input `i` holds on `n` without a wire.
    fn unwired(&self, n: &Node, i: usize) -> Given {
        let input = &self.inputs[i];
        match input.socket {
            Socket::Color => {
                let key = shader_graph::colour_key(input.key);
                match n.params.get(&key).and_then(crate::viewport::material::as_hex) {
                    Some(c) => {
                        let [r, g, b, _] = look::linear(c, 1.0);
                        Given::Known([r, g, b])
                    }
                    None => Given::Default,
                }
            }
            Socket::Vector => Given::Default,
            _ if !n.params.contains_key(input.key) => Given::Default,
            socket => {
                let v = n.number(input.key, input.default);
                Given::Known([if socket == Socket::Float { v } else { v.round() }; 3])
            }
        }
    }
}

/// The script of `n`, None for another kind of node.
pub fn of(n: &Node) -> Option<Arc<Read>> {
    (n.kind == SCRIPT).then(|| read(n.text(CODE).unwrap_or(STARTER)))
}

/// The label a script gives input or output `key` of `n`, None for what it does not name.
pub fn label(n: &Node, key: &str, output: bool) -> Option<String> {
    let r = of(n)?;
    let s = r.script.as_ref().ok()?;
    let label = if output {
        &s.outputs.get(r.outputs.iter().position(|o| o.0 == key)?)?.label
    } else {
        &s.inputs.get(r.inputs.iter().position(|i| i.key == key)?)?.label
    };
    Some(label.clone())
}

/// Whether the first output of a Script node is a place, not a direction.
pub fn gives_place(n: &Node) -> bool {
    let first = || Some(of(n)?.script.as_ref().ok()?.outputs.first()?.kind);
    first() == Some(Kind::Point)
}

/// The color a color input of `n` shows before one is set.
pub fn default_colour(n: &Node, key: &str) -> u32 {
    let own = || {
        let r = of(n)?;
        let i = r.inputs.iter().position(|i| i.key == key)?;
        let c = r.script.as_ref().ok()?.inputs[i].default?;
        Some(look::srgb(c))
    };
    own().unwrap_or(shader_graph::UNPLUGGED)
}

/// Why nothing of `n` is drawn as it is set and wired in `g`.
pub fn trouble(g: &Graph, n: &Node) -> Option<osl::Error> {
    let r = of(n)?;
    let given = |wired: &dyn Fn(usize) -> Option<Given>| -> Vec<Given> {
        (0..r.inputs.len()).map(|i| wired(i).unwrap_or_else(|| r.unwired(n, i))).collect()
    };
    let any = |i: usize| n.links.contains_key(r.inputs[i].key).then_some(Given::Wired);
    let first = r.flat(given(&any)).err()?;
    if r.script.is_err() || n.links.is_empty() {
        return Some(first);
    }
    // A wire may well carry a number that is known, which a loop can count to.
    let g = &*g.straight();
    let mut c = Compiler::new(g);
    let (given, _) = c.given_to(g.node(&n.id)?, &r)?;
    r.flat(given).err()
}

/// How many registers it takes to work out each step, where nothing is shared.
fn needs(flat: &Flat) -> Vec<u32> {
    let mut need = vec![0u32; flat.steps.len()];
    for (i, s) in flat.steps.iter().enumerate() {
        let mut each: Vec<u32> = s.reads().map(|v| need[v]).collect();
        each.sort_unstable_by(|a, b| b.cmp(a));
        need[i] = each.iter().enumerate().map(|(k, n)| n + k as u32).max().unwrap_or(0).max(1);
    }
    need
}

/// The steps behind `end` in an order that holds few values at once: what takes the most room is worked out first.
fn order(flat: &Flat, end: usize) -> Vec<usize> {
    let need = needs(flat);
    let mut seen = vec![false; flat.steps.len()];
    let mut out = vec![];
    let mut todo = vec![(end, false)];
    while let Some((v, read)) = todo.pop() {
        if read {
            out.push(v);
            continue;
        }
        if std::mem::replace(&mut seen[v], true) {
            continue;
        }
        todo.push((v, true));
        let mut parts: Vec<usize> = flat.steps[v].reads().filter(|p| !seen[*p]).collect();
        parts.sort_by_key(|p| need[*p]);
        todo.extend(parts.into_iter().map(|p| (p, false)));
    }
    out
}

const E: f32 = std::f32::consts::E;

impl<'a> Compiler<'a> {
    /// What each input of the script on `n` holds, and the values wired in. None when what is wired is not drawn.
    fn given_to(&mut self, n: &'a Node, r: &Read) -> Option<(Vec<Given>, Vec<Option<V>>)> {
        let mut given = vec![];
        let mut wired = vec![];
        for (i, input) in r.inputs.iter().enumerate() {
            if self.source(n, input.key).is_none() {
                given.push(r.unwired(n, i));
                wired.push(None);
                continue;
            }
            let mut v = self.input(n, input.key)?;
            if r.kind(i) == Some(Kind::Point) {
                v = self.linear(v, 1.0 / unit(n), [0.0; 3])?;
            }
            given.push(match self.value(v) {
                Some(k) => Given::Known([k[0], k[1], k[2]]),
                None => Given::Wired,
            });
            wired.push(Some(v));
        }
        Some((given, wired))
    }

    fn linear(&mut self, v: V, by: f32, plus: [f32; 3]) -> Option<V> {
        if by == 1.0 && plus == [0.0; 3] {
            return Some(v);
        }
        self.tool(tools::LINEAR, v, None, None, [by, plus[0], plus[1], plus[2]])
    }

    /// Output `key` of a Script node.
    pub(super) fn script(&mut self, n: &'a Node, key: &str) -> Option<V> {
        let r = of(n)?;
        let which = r.outputs.iter().position(|o| o.0 == key)?;
        let (given, wired) = self.given_to(n, &r)?;
        let flat = match r.flat(given) {
            Ok(f) => f,
            Err(e) => {
                self.full |= e.why == osl::Why::Long;
                return None;
            }
        };
        let end = *flat.outputs.get(which)?;
        let mut at: Vec<Option<V>> = vec![None; flat.steps.len()];
        for i in order(&flat, end) {
            at[i] = Some(self.script_step(&flat.steps[i], &at, &wired, unit(n))?);
        }
        let v = at[end]?;
        let kind = r.script.as_ref().ok()?.outputs[which].kind;
        self.linear(v, if kind == Kind::Point { unit(n) } else { 1.0 }, [0.0; 3])
    }

    fn script_step(&mut self, s: &Step, at: &[Option<V>], wired: &[Option<V>], unit: f32) -> Option<V> {
        let of = |v: usize| at.get(v).copied().flatten();
        match *s {
            Step::Const([x, y, z]) => self.konst([x, y, z, 1.0]),
            Step::Input(i) => wired.get(i).copied().flatten(),
            Step::Global(Global::P) => {
                let p = self.out(PLACE, None, None, [1.0, 0.0, 0.0, 0.0])?;
                self.linear(p, 1.0 / unit, [0.0; 3])
            }
            Step::Global(Global::Uv) => {
                let p = self.out(coords::PROJECT, None, None, [2.0 * 8.0, 0.0, 0.0, 0.0])?;
                self.linear(p, 1.0 / unit, [0.0; 3])
            }
            Step::Global(Global::Foot) => self.out(grain::FOOT, None, None, [1.0 / unit, 0.0, 0.0, 0.0]),
            Step::Global(Global::N) => self.out(FACING, None, None, [0.0; 4]),
            Step::Global(Global::I) => {
                let v = self.out(VIEW, None, None, [0.0; 4])?;
                self.linear(v, -1.0, [0.0; 3])
            }
            Step::One(One::Unit, a) => self.out(VECTOR, Some(of(a)?), None, [0.0, NORMALIZE, 0.0, 0.0]),
            Step::One(One::Log, a) => {
                let e = self.konst([E; 4])?;
                self.shade(1.0, of(a)?, Some(e), None)
            }
            Step::One(op, a) => {
                let op = match op {
                    One::Sqrt => 2.0,
                    One::Abs => 3.0,
                    One::Sign => 4.0,
                    One::Round => 10.0,
                    One::Floor => 11.0,
                    One::Ceil => 12.0,
                    One::Sin => 18.0,
                    One::Cos => 19.0,
                    One::Tan => 20.0,
                    One::Trunc => tools::TRUNC,
                    One::Hold | One::Log | One::Unit => tools::CLAMP,
                };
                self.shade(op, of(a)?, None, None)
            }
            Step::Two(op, a, b) => {
                let (a, b) = (of(a)?, of(b)?);
                let (plain, further) = match op {
                    Two::Add => (Some(0.0), 0.0),
                    Two::Sub => (Some(1.0), 0.0),
                    Two::Mul => (Some(2.0), 0.0),
                    Two::Min => (Some(3.0), 0.0),
                    Two::Max => (Some(4.0), 0.0),
                    Two::Pow => (Some(5.0), 0.0),
                    Two::Div => (None, 0.0),
                    Two::Less => (None, 8.0),
                    Two::Same => (None, 9.0),
                    Two::Mod => (None, 14.0),
                    Two::Atan2 => (None, tools::ATAN2),
                    Two::Cross => return self.out(VECTOR, Some(a), Some(b), [0.0, CROSS, 0.0, 0.0]),
                };
                match plain {
                    Some(op) => self.out(MATH, Some(a), Some(b), [op, 0.0, 0.0, 0.0]),
                    None => {
                        let near = if op == Two::Same { Some(self.konst([0.0; 4])?) } else { None };
                        self.shade(further, a, Some(b), near)
                    }
                }
            }
            Step::Scale(a, by, plus) => self.linear(of(a)?, by, plus),
            Step::Weigh(a, [x, y, z]) => self.out(CHANNEL, Some(of(a)?), None, [x, y, z, 0.0]),
            Step::Join(x, y, z) => self.combine(of(x)?, of(y)?, of(z)?),
            Step::Mix(a, b, t) => self.shade(tools::LERP, of(a)?, Some(of(b)?), Some(of(t)?)),
            Step::Pick(a, b, t) => {
                let (a, b, t) = (of(a)?, of(b)?, of(t)?);
                match self.value(t) {
                    Some([t, ..]) => Some(if t > 0.5 { b } else { a }),
                    None => self.three_way(CHOOSE, a, b, t, 1.0),
                }
            }
            Step::Noise(a, None) => self.pattern(Some(of(a)?), NOISE, None, None, [1.0, 0.0, 0.0, 0.0]),
            Step::Noise(a, Some(w)) => {
                let kind = self.konst([2.0, 1.0, 1.0, 2.0 * 8.0])?;
                self.pattern(Some(of(a)?), NOISE_KIND, Some(kind), Some(of(w)?), [1.0, 0.0, 0.0, 0.0])
            }
            Step::Hash(a) => self.pattern(None, patterns::RANDOM, Some(of(a)?), None, [1.0, 1.0, 0.0, 0.0]),
        }
    }
}

fn unit(n: &Node) -> f32 {
    let mm = n.number(UNIT, UNIT_MM);
    if mm > 1e-3 {
        mm
    } else {
        UNIT_MM
    }
}
