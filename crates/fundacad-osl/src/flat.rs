//! The steps a script is worked out to. Every value is three numbers, a plain number three times over, so a renderer
//! holds all of them alike. Equal steps are taken once and what is known is folded while they are made.

use std::collections::HashMap;

/// A value, by its place in [`Flat::steps`].
pub type V = usize;

/// What a script reads from the surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Global {
    /// The place, in the units the script counts in.
    P,
    /// The way the surface faces.
    N,
    /// The way from the eye to the place.
    I,
    /// The place laid out flat on the surface, in the same units, the third 0.
    Uv,
    /// How wide a piece of the surface one sample stands for, in the same units.
    Foot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum One {
    Abs,
    Sign,
    Floor,
    Ceil,
    /// To the nearest whole, a half up.
    Round,
    /// The whole part.
    Trunc,
    /// The natural logarithm, 0 for what has none.
    Log,
    /// 0 for less than 0.
    Sqrt,
    Sin,
    Cos,
    Tan,
    /// Held to 0 to 1.
    Hold,
    /// Of length 1, no length staying so.
    Unit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Two {
    Add,
    Sub,
    Mul,
    /// 0 over 0.
    Div,
    Min,
    Max,
    /// A base below 0 counts as 0.
    Pow,
    /// What is left over the next lower multiple, 0 over 0.
    Mod,
    /// The angle of (second, first).
    Atan2,
    /// 1 where the first is less, else 0.
    Less,
    /// 1 where they are the same.
    Same,
    Cross,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Const([f32; 3]),
    Global(Global),
    /// A wired input, by its place in [`crate::Script::inputs`].
    Input(usize),
    One(One, V),
    Two(Two, V, V),
    /// The value times the number, plus the three.
    Scale(V, f32, [f32; 3]),
    /// The sum of its three numbers, each times its own.
    Weigh(V, [f32; 3]),
    /// The first number of each.
    Join(V, V, V),
    /// From the first to the second by the third, past either end too.
    Mix(V, V, V),
    /// The second where the third is 1, the first where it is 0.
    Pick(V, V, V),
    /// Gradient noise from 0 to 1 with cells 1 across, and a fourth coordinate.
    Noise(V, Option<V>),
    /// Three random numbers from 0 to 1 for the cell the place lies in, cells being 1 across.
    Hash(V),
}

impl Step {
    /// The values it reads.
    pub fn reads(&self) -> impl Iterator<Item = V> {
        let r = match *self {
            Step::Const(_) | Step::Global(_) | Step::Input(_) => [None; 3],
            Step::One(_, a) | Step::Scale(a, ..) | Step::Weigh(a, _) | Step::Hash(a) => [Some(a), None, None],
            Step::Two(_, a, b) => [Some(a), Some(b), None],
            Step::Join(a, b, c) | Step::Mix(a, b, c) | Step::Pick(a, b, c) => [Some(a), Some(b), Some(c)],
            Step::Noise(a, w) => [Some(a), w, None],
        };
        r.into_iter().flatten()
    }

    fn reads_mut(&mut self) -> impl Iterator<Item = &mut V> {
        let r = match self {
            Step::Const(_) | Step::Global(_) | Step::Input(_) => [None, None, None],
            Step::One(_, a) | Step::Scale(a, ..) | Step::Weigh(a, _) | Step::Hash(a) => [Some(a), None, None],
            Step::Two(_, a, b) => [Some(a), Some(b), None],
            Step::Join(a, b, c) | Step::Mix(a, b, c) | Step::Pick(a, b, c) => [Some(a), Some(b), Some(c)],
            Step::Noise(a, w) => [Some(a), w.as_mut(), None],
        };
        r.into_iter().flatten()
    }

    fn key(&self) -> (u32, [usize; 3], [u32; 4]) {
        let none = usize::MAX;
        let bits = |[a, b, c]: [f32; 3], d: f32| [a, b, c, d].map(f32::to_bits);
        match *self {
            Step::Const(k) => (0, [none; 3], bits(k, 0.0)),
            Step::Global(g) => (1, [g as usize, none, none], [0; 4]),
            Step::Input(i) => (2, [i, none, none], [0; 4]),
            Step::One(o, a) => (100 + o as u32, [a, none, none], [0; 4]),
            Step::Two(o, a, b) => (200 + o as u32, [a, b, none], [0; 4]),
            Step::Scale(a, f, k) => (3, [a, none, none], bits(k, f)),
            Step::Weigh(a, k) => (4, [a, none, none], bits(k, 0.0)),
            Step::Join(a, b, c) => (5, [a, b, c], [0; 4]),
            Step::Mix(a, b, c) => (6, [a, b, c], [0; 4]),
            Step::Pick(a, b, c) => (7, [a, b, c], [0; 4]),
            Step::Noise(a, w) => (8, [a, w.unwrap_or(none), none], [0; 4]),
            Step::Hash(a) => (9, [a, none, none], [0; 4]),
        }
    }
}

/// A script worked out: each step reads only ones before it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flat {
    pub steps: Vec<Step>,
    /// What each of [`crate::Script::outputs`] gives.
    pub outputs: Vec<V>,
}

/// More than any program takes, where making them ends.
const MOST: usize = 60_000;
/// Past this a number is no longer told from the next.
const BIG: f32 = 1e18;

#[derive(Default)]
pub struct Builder {
    pub steps: Vec<Step>,
    seen: HashMap<(u32, [usize; 3], [u32; 4]), V>,
    /// Whether all three numbers are known to be the same.
    even: Vec<bool>,
    /// Whether it is 0 or 1 and nothing between.
    truth: Vec<bool>,
    /// Whether it is a whole number.
    whole: Vec<bool>,
    /// The least and the most any of the three can be, by which a loop's end or a branch is known early.
    span: Vec<Span>,
    /// How much each value changes over one sample, where it was asked for.
    wide: HashMap<V, V>,
}

type Span = [f32; 2];
const ANY: Span = [f32::NEG_INFINITY, f32::INFINITY];

fn hull(all: impl IntoIterator<Item = f32>) -> Span {
    let grow = |[lo, hi]: Span, x: f32| if x.is_nan() { ANY } else { [lo.min(x), hi.max(x)] };
    all.into_iter().fold([f32::INFINITY, f32::NEG_INFINITY], grow)
}

fn scaled([lo, hi]: Span, f: f32) -> Span {
    if f == 0.0 {
        return [0.0; 2];
    }
    hull([lo * f, hi * f])
}

pub fn one(o: One, a: [f32; 3]) -> [f32; 3] {
    if o == One::Unit {
        let l = a.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
        return a.map(|x| x / l);
    }
    a.map(|x| match o {
        One::Abs => x.abs(),
        One::Sign if x == 0.0 => 0.0,
        One::Sign => x.signum(),
        One::Floor => x.floor(),
        One::Ceil => x.ceil(),
        One::Round => (x + 0.5).floor(),
        One::Trunc => x.trunc(),
        One::Log if x <= 0.0 => 0.0,
        One::Log => x.ln(),
        One::Sqrt => x.max(0.0).sqrt(),
        One::Sin => x.sin(),
        One::Cos => x.cos(),
        One::Tan => x.tan().clamp(-1e4, 1e4),
        One::Hold | One::Unit => x.clamp(0.0, 1.0),
    })
}

pub fn two(o: Two, a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    if o == Two::Cross {
        return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    }
    std::array::from_fn(|i| {
        let (a, b) = (a[i], b[i]);
        let none = b.abs() < 1e-9;
        match o {
            Two::Add => a + b,
            Two::Sub => a - b,
            Two::Mul | Two::Cross => a * b,
            Two::Div | Two::Mod if none => 0.0,
            Two::Div => a / b,
            Two::Mod => a - b * (a / b).floor(),
            Two::Min => a.min(b),
            Two::Max => a.max(b),
            Two::Pow if a <= 0.0 && b > 0.0 => 0.0,
            Two::Pow => a.max(1e-12).powf(b).min(BIG),
            Two::Atan2 if a == 0.0 && b == 0.0 => 0.0,
            Two::Atan2 => a.atan2(b),
            Two::Less => f32::from(u8::from(a < b)),
            Two::Same => f32::from(u8::from((a - b).abs() <= 1e-5)),
        }
    })
}

fn all(a: [f32; 3], x: f32) -> bool {
    a == [x; 3]
}

impl Builder {
    /// Whether the script grew past what anything draws.
    pub fn full(&self) -> bool {
        self.steps.len() > MOST
    }

    pub fn known(&self, v: V) -> Option<[f32; 3]> {
        match self.steps[v] {
            Step::Const(k) => Some(k),
            _ => None,
        }
    }

    /// Whether `v` is a plain number.
    pub fn is_even(&self, v: V) -> bool {
        self.even[v]
    }

    pub fn is_truth(&self, v: V) -> bool {
        self.truth[v]
    }

    fn push(&mut self, s: Step) -> V {
        let key = s.key();
        if let Some(v) = self.seen.get(&key) {
            return *v;
        }
        let even = match s {
            Step::Const(k) => all(k, k[0]),
            Step::Weigh(..) | Step::Noise(..) | Step::Global(Global::Foot) => true,
            Step::Global(_) | Step::Input(_) | Step::Join(..) | Step::Hash(..) => false,
            Step::Two(Two::Cross, ..) | Step::One(One::Unit, _) => false,
            Step::Scale(a, _, k) => self.even[a] && all(k, k[0]),
            _ => s.reads().all(|v| self.even[v]),
        };
        let truth = match s {
            Step::Const(k) => k.iter().all(|x| *x == 0.0 || *x == 1.0),
            Step::Two(Two::Less | Two::Same, ..) => true,
            Step::Two(Two::Mul | Two::Min | Two::Max, a, b) => self.truth[a] && self.truth[b],
            Step::Scale(a, f, k) => f == -1.0 && all(k, 1.0) && self.truth[a],
            _ => false,
        };
        let whole = match s {
            Step::Const(k) => k.iter().all(|x| x.fract() == 0.0),
            Step::One(o, a) => match o {
                One::Floor | One::Ceil | One::Round | One::Trunc | One::Sign => true,
                One::Abs | One::Hold => self.whole[a],
                _ => false,
            },
            Step::Two(Two::Add | Two::Sub | Two::Mul | Two::Min | Two::Max | Two::Mod, a, b) | Step::Pick(a, b, _) => {
                self.whole[a] && self.whole[b]
            }
            Step::Scale(a, f, k) => self.whole[a] && f.fract() == 0.0 && k.iter().all(|x| x.fract() == 0.0),
            Step::Join(a, b, c) => self.whole[a] && self.whole[b] && self.whole[c],
            _ => truth,
        };
        let span = self.span_of(&s);
        self.steps.push(s);
        self.span.push(span);
        self.truth.push(truth);
        self.whole.push(whole);
        self.even.push(even);
        self.seen.insert(key, self.steps.len() - 1);
        self.steps.len() - 1
    }

    fn span_of(&self, s: &Step) -> Span {
        let of = |v: V| self.span[v];
        match *s {
            Step::Const(k) => hull(k),
            Step::Global(Global::N | Global::I) => [-1.0, 1.0],
            Step::Global(Global::Foot) => [0.0, f32::INFINITY],
            Step::Global(_) | Step::Input(_) => ANY,
            Step::One(o, a) => match o {
                One::Sign | One::Sin | One::Cos | One::Unit => [-1.0, 1.0],
                One::Tan => [-1e4, 1e4],
                One::Abs if of(a)[0] >= 0.0 => of(a),
                One::Abs => [0.0, of(a)[1].max(-of(a)[0])],
                One::Log if of(a)[0] <= 0.0 => ANY,
                _ => of(a).map(|x| one(o, [x; 3])[0]),
            },
            Step::Two(o, a, b) => {
                let ([al, ah], [bl, bh]) = (of(a), of(b));
                match o {
                    Two::Add => [al + bl, ah + bh],
                    Two::Sub => [al - bh, ah - bl],
                    Two::Min => [al.min(bl), ah.min(bh)],
                    Two::Max => [al.max(bl), ah.max(bh)],
                    // Times itself.
                    Two::Mul if a == b => [0.0, al.abs().max(ah.abs()).powi(2)],
                    Two::Mul => hull([al * bl, al * bh, ah * bl, ah * bh]),
                    Two::Less | Two::Same => [0.0, 1.0],
                    Two::Mod if bl > 0.0 => [0.0, bh],
                    Two::Pow => [0.0, f32::INFINITY],
                    Two::Atan2 => [-3.1416, 3.1416],
                    _ => ANY,
                }
            }
            Step::Scale(a, f, k) => {
                let ([lo, hi], [kl, kh]) = (scaled(of(a), f), hull(k));
                [lo + kl, hi + kh]
            }
            Step::Weigh(a, k) => {
                let parts = k.map(|k| scaled(of(a), k));
                [parts.iter().map(|p| p[0]).sum(), parts.iter().map(|p| p[1]).sum()]
            }
            Step::Join(a, b, c) => hull([a, b, c].into_iter().flat_map(of)),
            Step::Mix(a, b, t) if of(t)[0] >= 0.0 && of(t)[1] <= 1.0 => hull([a, b].into_iter().flat_map(of)),
            Step::Mix(..) => ANY,
            Step::Pick(a, b, _) => hull([a, b].into_iter().flat_map(of)),
            Step::Noise(..) | Step::Hash(_) => [0.0, 1.0],
        }
    }

    /// How much `v` changes over the width of one sample, at most: what is flat on the surface gives 0.
    pub fn wide(&mut self, v: V) -> V {
        let mut todo = vec![v];
        while let Some(&v) = todo.last() {
            let first = todo.len();
            if !self.wide.contains_key(&v) {
                todo.extend(self.steps[v].reads().filter(|r| !self.wide.contains_key(r)));
                if todo.len() == first {
                    let w = self.widened(self.steps[v]);
                    self.wide.insert(v, w);
                }
            }
            if todo.len() == first {
                todo.pop();
            }
        }
        self.wide[&v]
    }

    /// [`Builder::wide`] of a step whose own values are worked out.
    fn widened(&mut self, step: Step) -> V {
        let w: Vec<V> = step.reads().map(|r| self.wide[&r]).collect();
        match step {
            Step::Global(Global::P | Global::Uv) => self.global(Global::Foot),
            Step::Const(_) | Step::Global(_) | Step::Input(_) | Step::Hash(_) => self.num(0.0),
            Step::One(One::Floor | One::Ceil | One::Round | One::Trunc | One::Sign, _) => self.num(0.0),
            Step::Two(Two::Less | Two::Same, ..) => self.num(0.0),
            Step::Scale(_, by, _) => self.scale(w[0], by.abs(), [0.0; 3]),
            Step::Weigh(_, k) => self.weigh(w[0], k.map(f32::abs)),
            Step::Join(..) => self.join(w[0], w[1], w[2]),
            Step::Two(Two::Mul, a, b) => {
                let (a, b) = (self.one(One::Abs, a), self.one(One::Abs, b));
                let (x, y) = (self.two(Two::Mul, a, w[1]), self.two(Two::Mul, b, w[0]));
                self.two(Two::Add, x, y)
            }
            Step::Two(Two::Div, a, b) => {
                let (x, y) = (self.two(Two::Mul, w[0], b), self.two(Two::Mul, w[1], a));
                let (x, y, under) = (self.one(One::Abs, x), self.one(One::Abs, y), self.two(Two::Mul, b, b));
                let over = self.two(Two::Add, x, y);
                self.two(Two::Div, over, under)
            }
            Step::Two(Two::Add | Two::Sub, ..) => self.two(Two::Add, w[0], w[1]),
            _ => w.into_iter().reduce(|a, b| self.two(Two::Max, a, b)).unwrap_or_else(|| self.num(0.0)),
        }
    }

    /// Whether `a` is never above `b`.
    fn below(&self, a: V, b: V) -> bool {
        self.span[a][1] <= self.span[b][0]
    }

    pub fn konst(&mut self, k: [f32; 3]) -> V {
        // -0 and 0 are one value, and nothing past a float's reach is kept.
        self.push(Step::Const(k.map(|x| if x.is_nan() { 0.0 } else { x.clamp(-BIG, BIG) + 0.0 })))
    }

    pub fn num(&mut self, x: f32) -> V {
        self.konst([x; 3])
    }

    pub fn global(&mut self, g: Global) -> V {
        self.push(Step::Global(g))
    }

    pub fn input(&mut self, i: usize, plain: bool) -> V {
        let v = self.push(Step::Input(i));
        self.even[v] = plain;
        v
    }

    pub fn one(&mut self, o: One, a: V) -> V {
        if let Some(k) = self.known(a) {
            return self.konst(one(o, k));
        }
        match o {
            One::Floor | One::Ceil | One::Round | One::Trunc if self.whole[a] => a,
            One::Hold if self.span[a][0] >= 0.0 && self.span[a][1] <= 1.0 => a,
            One::Abs if self.span[a][0] >= 0.0 => a,
            _ => self.push(Step::One(o, a)),
        }
    }

    pub fn scale(&mut self, a: V, f: f32, k: [f32; 3]) -> V {
        if let Some(a) = self.known(a) {
            return self.konst(std::array::from_fn(|i| a[i] * f + k[i]));
        }
        if f == 0.0 {
            return self.konst(k);
        }
        if f == 1.0 && all(k, 0.0) {
            return a;
        }
        if let Step::Scale(b, g, j) = self.steps[a] {
            return self.scale(b, g * f, std::array::from_fn(|i| j[i] * f + k[i]));
        }
        self.push(Step::Scale(a, f, k.map(|x| x + 0.0)))
    }

    pub fn two(&mut self, o: Two, a: V, b: V) -> V {
        let (x, y) = (self.known(a), self.known(b));
        if let (Some(x), Some(y)) = (x, y) {
            return self.konst(two(o, x, y));
        }
        let plain = |k: Option<[f32; 3]>| k.filter(|k| all(*k, k[0])).map(|k| k[0]);
        match (o, x, y) {
            (Two::Add, Some(k), _) => return self.scale(b, 1.0, k),
            (Two::Add, _, Some(k)) => return self.scale(a, 1.0, k),
            (Two::Sub, _, Some(k)) => return self.scale(a, 1.0, k.map(|x| -x)),
            (Two::Sub, Some(k), _) => return self.scale(b, -1.0, k),
            (Two::Mul, ..) if plain(x).is_some() => return self.scale(b, plain(x).unwrap_or(0.0), [0.0; 3]),
            (Two::Mul, ..) if plain(y).is_some() => return self.scale(a, plain(y).unwrap_or(0.0), [0.0; 3]),
            (Two::Div, _, Some(k)) => {
                let k = self.konst(k.map(|x| if x.abs() < 1e-9 { 0.0 } else { 1.0 / x }));
                return self.two(Two::Mul, a, k);
            }
            (Two::Pow, _, Some(k)) if all(k, 1.0) => {
                let zero = self.num(0.0);
                return self.two(Two::Max, a, zero);
            }
            (Two::Pow, _, Some(k)) if all(k, 0.0) => return self.num(1.0),
            (Two::Pow, _, Some(k)) if all(k, 0.5) => return self.one(One::Sqrt, a),
            _ => {}
        }
        if a == b {
            match o {
                Two::Sub => return self.num(0.0),
                Two::Min | Two::Max => return a,
                Two::Less => return self.num(0.0),
                Two::Same => return self.num(1.0),
                _ => {}
            }
        }
        match o {
            Two::Less if self.span[a][1] < self.span[b][0] => return self.num(1.0),
            Two::Less if self.below(b, a) => return self.num(0.0),
            Two::Same if self.span[a][1] + 1e-3 < self.span[b][0] || self.span[b][1] + 1e-3 < self.span[a][0] => {
                return self.num(0.0)
            }
            Two::Min if self.below(a, b) => return a,
            Two::Min if self.below(b, a) => return b,
            Two::Max if self.below(a, b) => return b,
            Two::Max if self.below(b, a) => return a,
            _ => {}
        }
        // Holding to 0 and 1 is one step.
        if let (Two::Min, Some(k), Step::Two(Two::Max, c, d)) = (o, y, self.steps[a]) {
            if all(k, 1.0) && self.known(d).is_some_and(|k| all(k, 0.0)) {
                return self.one(One::Hold, c);
            }
        }
        if let (Two::Max, Some(k), Step::Two(Two::Min, c, d)) = (o, y, self.steps[a]) {
            if all(k, 0.0) && self.known(d).is_some_and(|k| all(k, 1.0)) {
                return self.one(One::Hold, c);
            }
        }
        let turned = matches!(o, Two::Add | Two::Mul | Two::Min | Two::Max | Two::Same) && b < a && y.is_none();
        self.push(if turned { Step::Two(o, b, a) } else { Step::Two(o, a, b) })
    }

    pub fn weigh(&mut self, a: V, k: [f32; 3]) -> V {
        if let Some(a) = self.known(a) {
            return self.num((0..3).map(|i| a[i] * k[i]).sum());
        }
        if self.even[a] {
            return self.scale(a, k.iter().sum(), [0.0; 3]);
        }
        if let Step::Join(x, y, z) = self.steps[a] {
            match k {
                [1.0, 0.0, 0.0] => return x,
                [0.0, 1.0, 0.0] => return y,
                [0.0, 0.0, 1.0] => return z,
                _ => {}
            }
        }
        if let (Step::Scale(b, f, j), 1) = (self.steps[a], k.iter().filter(|x| **x != 0.0).count()) {
            let more = (0..3).map(|i| j[i] * k[i]).sum::<f32>();
            let v = self.weigh(b, k);
            return self.scale(v, f, [more; 3]);
        }
        self.push(Step::Weigh(a, k))
    }

    /// One of the three as a plain number.
    pub fn part(&mut self, a: V, i: usize) -> V {
        let mut k = [0.0; 3];
        k[i.min(2)] = 1.0;
        self.weigh(a, k)
    }

    /// Of three plain numbers.
    pub fn join(&mut self, a: V, b: V, c: V) -> V {
        if a == b && b == c {
            return a;
        }
        if let (Some(a), Some(b), Some(c)) = (self.known(a), self.known(b), self.known(c)) {
            return self.konst([a[0], b[0], c[0]]);
        }
        if let (Step::Weigh(x, [1.0, 0.0, 0.0]), Step::Weigh(y, [0.0, 1.0, 0.0]), Step::Weigh(z, [0.0, 0.0, 1.0])) =
            (self.steps[a], self.steps[b], self.steps[c])
        {
            if x == y && y == z {
                return x;
            }
        }
        self.push(Step::Join(a, b, c))
    }

    /// `t` a plain number.
    pub fn mix(&mut self, a: V, b: V, t: V) -> V {
        if a == b {
            return a;
        }
        if let Some([t, ..]) = self.known(t) {
            if t == 0.0 || t == 1.0 {
                return if t == 0.0 { a } else { b };
            }
            let (x, y) = (self.scale(a, 1.0 - t, [0.0; 3]), self.scale(b, t, [0.0; 3]));
            return self.two(Two::Add, x, y);
        }
        if let (Some(x), Some(y)) = (self.known(a), self.known(b)) {
            if all(x, x[0]) {
                let by: [f32; 3] = std::array::from_fn(|i| y[i] - x[i]);
                if all(by, by[0]) {
                    return self.scale(t, by[0], x);
                }
            }
        }
        self.push(Step::Mix(a, b, t))
    }

    /// `b` where the plain number `c` is 1, `a` where it is 0.
    pub fn pick(&mut self, a: V, b: V, c: V) -> V {
        if a == b {
            return a;
        }
        if let Some([c, ..]) = self.known(c) {
            return if c == 0.0 { a } else { b };
        }
        if let (Some(x), Some(y)) = (self.known(a), self.known(b)) {
            if all(x, 0.0) && all(y, y[0]) || all(x, x[0]) && all(y, 0.0) {
                return self.scale(c, y[0] - x[0], x);
            }
        }
        self.push(Step::Pick(a, b, c))
    }

    pub fn noise(&mut self, at: V, w: Option<V>) -> V {
        self.push(Step::Noise(at, w.filter(|w| self.known(*w) != Some([0.0; 3]))))
    }

    pub fn hash(&mut self, at: V) -> V {
        self.push(Step::Hash(at))
    }

    // The truths, each 0 or 1.
    pub fn not(&mut self, a: V) -> V {
        self.scale(a, -1.0, [1.0; 3])
    }

    pub fn and(&mut self, a: V, b: V) -> V {
        if a == b {
            return a;
        }
        self.two(Two::Mul, a, b)
    }

    pub fn or(&mut self, a: V, b: V) -> V {
        if a == b {
            return a;
        }
        match (self.known(a), self.known(b)) {
            (Some(k), _) if k[0] != 0.0 => a,
            (_, Some(k)) if k[0] != 0.0 => b,
            (Some(_), _) => b,
            (_, Some(_)) => a,
            _ => {
                let (x, y) = (self.not(a), self.not(b));
                if x == b {
                    return self.num(1.0);
                }
                let neither = self.and(x, y);
                self.not(neither)
            }
        }
    }

    pub fn dot(&mut self, a: V, b: V) -> V {
        for (a, b) in [(a, b), (b, a)] {
            if let Some(k) = self.known(b) {
                return self.weigh(a, k);
            }
        }
        let m = self.two(Two::Mul, a, b);
        self.weigh(m, [1.0; 3])
    }

    pub fn length(&mut self, a: V) -> V {
        let d = self.dot(a, a);
        self.one(One::Sqrt, d)
    }

    /// The steps `outputs` need, in order.
    pub fn done(self, outputs: Vec<V>) -> Flat {
        let mut used = vec![false; self.steps.len()];
        outputs.iter().for_each(|v| used[*v] = true);
        for i in (0..used.len()).rev() {
            if used[i] {
                self.steps[i].reads().for_each(|v| used[v] = true);
            }
        }
        let mut place = vec![0; used.len()];
        let mut steps = vec![];
        for (i, mut s) in self.steps.into_iter().enumerate().filter(|(i, _)| used[*i]) {
            s.reads_mut().for_each(|v| *v = place[*v]);
            place[i] = steps.len();
            steps.push(s);
        }
        Flat { steps, outputs: outputs.into_iter().map(|v| place[v]).collect() }
    }
}
