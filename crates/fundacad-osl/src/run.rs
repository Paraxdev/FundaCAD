//! Runs a script on values that are steps still to be drawn. What is known at once runs as any program does, what
//! depends on the place takes both ways and picks, so nothing but steps is left.

use std::rc::Rc;
use std::sync::Arc;

use crate::ast::*;
use crate::flat::{Builder, Flat, Global, One, Step, Two, V};
use crate::parse::MAX_TEXT;
use crate::{Error, Given, Input, Kind, Output, Result, Why};

/// How much of a script is run before it counts as one with no end.
const FUEL: usize = 1_500_000;
/// How deep calls and expressions may go into each other.
const DEEP: usize = 400;
/// How often a loop goes round whose end depends on the place.
const ROUNDS: usize = 512;
const MAX_LENGTH: usize = 4096;
/// Past this a whole number is no longer told from the next in what is drawn.
const EXACT: i32 = 1 << 24;

#[derive(Clone, Debug)]
pub enum Val {
    /// An int, a float or a triple.
    Num(Ty, V),
    /// A known int too large to be drawn exactly, which scripts mix numbers up with.
    Whole(i32),
    Str(Arc<str>),
    /// By rows.
    Mat(Rc<[V; 16]>),
    List(Ty, Rc<Vec<Val>>),
    Struct(usize, Rc<Vec<Val>>),
    None,
}

#[derive(Clone, Copy, PartialEq)]
enum Leave {
    Break,
    Continue,
    Return,
}

/// A way out of a loop or a function that only some places take.
struct Exit {
    how: Leave,
    /// 1 where it is taken.
    path: V,
    slots: Vec<Val>,
}

/// What a script writes to: a variable, or a part of one.
#[derive(Clone)]
pub struct Place {
    slot: usize,
    path: Vec<At>,
}

#[derive(Clone, Copy)]
enum At {
    Index(V),
    Field(usize),
}

type Around = Rc<Vec<std::ops::Range<usize>>>;

pub struct Run<'a> {
    file: &'a File,
    pub b: Builder,
    slots: Vec<Val>,
    scopes: Vec<Vec<(Arc<str>, usize)>>,
    /// The first scope of the function that runs now.
    frame: usize,
    /// The scopes around a function that was declared inside another.
    outer: Around,
    /// The functions declared inside others that are open, each with the scope it stands in.
    inner: Vec<(usize, Arc<Function>)>,
    exits: Vec<Exit>,
    /// 1 where the script runs on here.
    path: V,
    /// Where the function that runs now puts what it returns, and its type.
    gives: (usize, Ty),
    loops: usize,
    fuel: usize,
    deep: usize,
    pub line: u32,
    /// The shader's inputs that are wired, for isconnected.
    wired: Vec<Arc<str>>,
}

const FLOAT: Ty = Ty::Float;
pub const VECTOR: Ty = Ty::Triple(Triple::Vector);

fn kind_of(p: &Param) -> Option<Kind> {
    if p.closure || p.local.shape.array {
        return None;
    }
    let check = || {
        let widget = p.meta.iter().find(|m| &*m.name == "widget");
        widget.is_some_and(|m| matches!(&m.value.e, E::Str(s) if matches!(&**s, "checkBox" | "boolean" | "checkbox")))
    };
    Some(match p.local.shape.ty {
        Ty::Int if check() => Kind::Bool,
        Ty::Int => Kind::Int,
        Ty::Float => Kind::Float,
        Ty::Triple(Triple::Color) => Kind::Color,
        Ty::Triple(Triple::Point) => Kind::Point,
        Ty::Triple(_) => Kind::Vector,
        _ => return None,
    })
}

/// `baseColor` and `base_color` as "Base color".
fn words(name: &str) -> String {
    let mut out = String::new();
    let mut last = '_';
    for c in name.chars() {
        if c == '_' {
            last = c;
            continue;
        }
        let starts = last == '_' || (c.is_uppercase() && last.is_lowercase());
        if starts && !out.is_empty() {
            out.push(' ');
        }
        if out.is_empty() {
            out.extend(c.to_uppercase());
        } else if starts && last != '_' {
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
        last = c;
    }
    if out.is_empty() {
        name.to_string()
    } else {
        out
    }
}

pub fn sockets(file: &File) -> Result<(Vec<Input>, Vec<Output>)> {
    let mut run = Run::new(file)?;
    let (mut inputs, mut outputs) = (vec![], vec![]);
    for p in &file.shader.params {
        let v = if p.closure { Val::None } else { run.initial(&p.local)? };
        let default = run.known(&v);
        run.declare(&p.local.name, v);
        let Some(kind) = kind_of(p) else { continue };
        let name = p.local.name.to_string();
        let text = |key: &str| {
            p.meta.iter().find(|m| &*m.name == key).and_then(|m| match &m.value.e {
                E::Str(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                _ => None,
            })
        };
        let label = text("label").unwrap_or_else(|| words(&name));
        if p.output {
            outputs.push(Output { name, label, kind });
            continue;
        }
        let mut number = |key: &str| {
            let m = p.meta.iter().find(|m| &*m.name == key)?;
            let v = run.eval(&m.value, None).ok()?;
            Some(run.known(&v)?[0])
        };
        let (min, max) = (number("min"), number("max"));
        inputs.push(Input { name, label, kind, default, min, max });
    }
    if outputs.is_empty() {
        return Err(Error { line: file.shader.line, why: Why::NoOutputs });
    }
    Ok((inputs, outputs))
}

/// `given` in the order of the inputs [`sockets`] tells.
pub fn flat(file: &File, given: &[Given]) -> Result<Flat> {
    let mut run = Run::new(file)?;
    let mut held = vec![];
    let mut next = 0;
    for p in &file.shader.params {
        run.line = p.local.line;
        let ty = p.local.shape.ty;
        let kind = kind_of(p).filter(|_| !p.output);
        let value = match kind.map(|k| (k, given.get(next).copied().unwrap_or(Given::Default))) {
            Some((k, Given::Known(x))) => {
                let x = match k {
                    Kind::Int => [x[0].round(); 3],
                    Kind::Bool => [f32::from(u8::from(x[0] != 0.0)); 3],
                    Kind::Float => [x[0]; 3],
                    _ => x,
                };
                Val::Num(ty, run.b.konst(x))
            }
            Some((k, Given::Wired)) => {
                run.wired.push(p.local.name.clone());
                let v = run.b.input(next, !matches!(k, Kind::Color | Kind::Point | Kind::Vector));
                Val::Num(ty, if ty == Ty::Int { run.b.one(One::Round, v) } else { v })
            }
            _ if p.closure => Val::None,
            _ => run.initial(&p.local)?,
        };
        next += usize::from(kind.is_some());
        let slot = run.declare(&p.local.name, value);
        if p.output && kind_of(p).is_some() {
            held.push(slot);
        }
    }
    run.gives = (run.slots.len(), Ty::Void);
    run.slots.push(Val::None);
    run.body(&file.shader.body)?;
    let mut outputs = vec![];
    for slot in held {
        let v = run.slots[slot].clone();
        let Val::Num(_, v) = run.plain(v) else { return run.fail(Why::NoOutputs) };
        outputs.push(v);
    }
    Ok(run.b.done(outputs))
}

impl<'a> Run<'a> {
    fn new(file: &'a File) -> Result<Self> {
        let mut b = Builder::default();
        let path = b.num(1.0);
        let line = file.shader.line;
        let mut run = Run {
            file,
            b,
            slots: vec![],
            scopes: vec![vec![], vec![]],
            frame: 1,
            outer: Rc::default(),
            inner: vec![],
            exits: vec![],
            path,
            gives: (0, Ty::Void),
            loops: 0,
            fuel: FUEL,
            deep: 0,
            line,
            wired: vec![],
        };
        run.globals();
        Ok(run)
    }

    fn globals(&mut self) {
        let [p, n, i, uv] = [Global::P, Global::N, Global::I, Global::Uv].map(|g| self.b.global(g));
        let (u, v) = (self.b.part(uv, 0), self.b.part(uv, 1));
        let (none, x, y) = (self.b.num(0.0), self.b.konst([1.0, 0.0, 0.0]), self.b.konst([0.0, 1.0, 0.0]));
        let (point, normal) = (Ty::Triple(Triple::Point), Ty::Triple(Triple::Normal));
        let mut out: Vec<(&str, Ty, V)> = vec![
            ("P", point, p),
            ("Po", point, p),
            ("N", normal, n),
            ("Ng", normal, n),
            ("I", VECTOR, i),
            ("u", FLOAT, u),
            ("v", FLOAT, v),
            ("time", FLOAT, none),
            ("dtime", FLOAT, none),
            ("dPdu", VECTOR, x),
            ("dPdv", VECTOR, y),
            ("dPdt", VECTOR, none),
        ];
        use std::f32::consts::*;
        for (name, x) in [
            ("M_PI", PI),
            ("M_PI_2", FRAC_PI_2),
            ("M_PI_4", FRAC_PI_4),
            ("M_2_PI", FRAC_2_PI),
            ("M_1_PI", FRAC_1_PI),
            ("M_2PI", TAU),
            ("M_4PI", 2.0 * TAU),
            ("M_2_SQRTPI", FRAC_2_SQRT_PI),
            ("M_E", E),
            ("M_LN2", LN_2),
            ("M_LN10", LN_10),
            ("M_LOG2E", LOG2_E),
            ("M_LOG10E", LOG10_E),
            ("M_SQRT2", SQRT_2),
            ("M_SQRT1_2", FRAC_1_SQRT_2),
        ] {
            let v = self.b.num(x);
            out.push((name, FLOAT, v));
        }
        for (name, ty, v) in out {
            self.slots.push(Val::Num(ty, v));
            self.scopes[0].push((name.into(), self.slots.len() - 1));
        }
    }

    pub fn fail<R>(&self, why: Why) -> Result<R> {
        Err(Error { line: self.line, why })
    }

    fn burn(&mut self) -> Result<()> {
        self.spend(1)
    }

    fn spend(&mut self, much: usize) -> Result<()> {
        if self.fuel < much || self.b.full() {
            self.fuel = 0;
            return self.fail(Why::Long);
        }
        self.fuel -= much;
        Ok(())
    }

    /// What the variables hold now, to go back to.
    fn held(&mut self) -> Result<Vec<Val>> {
        self.spend(self.slots.len() / 32)?;
        Ok(self.slots.clone())
    }

    fn deeper<R>(&mut self, f: impl FnOnce(&mut Self) -> Result<R>) -> Result<R> {
        if self.deep >= DEEP {
            return self.fail(Why::Long);
        }
        self.deep += 1;
        let r = f(self);
        self.deep -= 1;
        r
    }

    /// The numbers of a value that is known.
    pub fn known(&self, v: &Val) -> Option<[f32; 3]> {
        match v {
            Val::Num(_, v) => self.b.known(*v),
            Val::Whole(i) => Some([*i as f32; 3]),
            _ => None,
        }
    }

    /// The int `v` is known to be.
    pub fn whole(&self, v: &Val) -> Option<i32> {
        match v {
            Val::Whole(i) => Some(*i),
            Val::Num(Ty::Int, v) => self.b.known(*v).map(|k| k[0] as i32),
            _ => None,
        }
    }

    pub fn int_val(&mut self, i: i32) -> Val {
        if (-EXACT..=EXACT).contains(&i) {
            Val::Num(Ty::Int, self.b.num(i as f32))
        } else {
            Val::Whole(i)
        }
    }

    /// `v` as it is drawn, where being off by a little does not matter.
    pub fn plain(&mut self, v: Val) -> Val {
        match v {
            Val::Whole(i) => Val::Num(Ty::Int, self.b.num(i as f32)),
            v => v,
        }
    }

    pub fn is_wired(&self, name: &str) -> bool {
        self.wired.iter().any(|w| &**w == name)
    }

    fn declare(&mut self, name: &Arc<str>, v: Val) -> usize {
        self.slots.push(v);
        let slot = self.slots.len() - 1;
        self.scopes.last_mut().expect("always one open").push((name.clone(), slot));
        slot
    }

    fn find(&self, name: &str) -> Option<usize> {
        let own = self.scopes[self.frame..].iter().rev();
        let own = own.chain(self.outer.iter().rev().flat_map(|r| self.scopes[r.clone()].iter().rev()));
        own.chain(self.scopes.first()).find_map(|s| s.iter().rev().find(|(n, _)| &**n == name)).map(|s| s.1)
    }

    // Values.

    pub fn zero(&mut self, ty: Ty) -> Result<Val> {
        self.burn()?;
        Ok(match ty {
            Ty::Void => Val::None,
            Ty::Str => Val::Str("".into()),
            Ty::Matrix => Val::Mat(Rc::new([self.b.num(0.0); 16])),
            Ty::Struct(i) => {
                let fields = &self.file.structs[i].fields;
                let fields = self.deeper(|r| fields.iter().map(|f| r.initial(f)).collect::<Result<Vec<_>>>())?;
                Val::Struct(i, Rc::new(fields))
            }
            _ => Val::Num(ty, self.b.num(0.0)),
        })
    }

    /// `v` as a `ty`.
    pub fn cast(&mut self, v: Val, ty: Ty) -> Result<Val> {
        if matches!((&v, ty), (Val::Whole(_), Ty::Int)) {
            return Ok(v);
        }
        Ok(match (self.plain(v), ty) {
            (Val::Num(from, v), Ty::Int) if from != Ty::Int => {
                if from != FLOAT {
                    return self.fail(Why::Kind("color".into()));
                }
                match self.b.known(v) {
                    Some([x, ..]) => self.int_val(x as i32),
                    None => Val::Num(ty, self.b.one(One::Trunc, v)),
                }
            }
            (Val::Num(Ty::Triple(_), v), Ty::Float) if !self.b.is_even(v) => {
                return self.fail(Why::Kind("color".into()));
            }
            (Val::Num(_, v), Ty::Int | Ty::Float | Ty::Triple(_)) => Val::Num(ty, v),
            (Val::Num(_, v), Ty::Matrix) => {
                let zero = self.b.num(0.0);
                Val::Mat(Rc::new(std::array::from_fn(|i| if i % 5 == 0 { v } else { zero })))
            }
            (v @ Val::Str(_), Ty::Str) | (v @ Val::Mat(_), Ty::Matrix) | (v @ Val::None, Ty::Void) => v,
            (Val::Struct(i, v), Ty::Struct(j)) if i == j => Val::Struct(i, v),
            (Val::List(_, parts), Ty::Triple(_)) if parts.len() == 3 => self.join(&parts, ty)?,
            (Val::List(_, parts), Ty::Struct(i)) => {
                let file = self.file;
                let fields = &file.structs[i].fields;
                if parts.len() > fields.len() {
                    return self.fail(Why::Kind("{".into()));
                }
                let mut out = vec![];
                for (k, f) in fields.iter().enumerate() {
                    out.push(match parts.get(k) {
                        Some(v) => self.fit(v.clone(), &f.shape)?,
                        None => self.initial(f)?,
                    });
                }
                Val::Struct(i, Rc::new(out))
            }
            (Val::Str(_), _) => return self.fail(Why::Kind("string".into())),
            (Val::Mat(_), _) => return self.fail(Why::Kind("matrix".into())),
            (Val::List(..), _) => return self.fail(Why::Kind("[ ]".into())),
            (Val::Struct(..), _) => return self.fail(Why::Kind("struct".into())),
            (_, Ty::Str) => return self.fail(Why::Kind("string".into())),
            _ => return self.fail(Why::Kind("void".into())),
        })
    }

    fn join(&mut self, parts: &[Val], ty: Ty) -> Result<Val> {
        let mut v = [0; 3];
        for (i, p) in parts.iter().take(3).enumerate() {
            v[i] = self.num(p.clone())?;
        }
        Ok(Val::Num(ty, self.b.join(v[0], v[1], v[2])))
    }

    /// A list or a value in the declared shape.
    fn fit(&mut self, v: Val, shape: &Shape) -> Result<Val> {
        if !shape.array {
            return self.cast(v, shape.ty);
        }
        let Val::List(_, list) = v else { return self.fail(Why::Kind("[ ]".into())) };
        let mut out = vec![];
        for v in list.iter() {
            out.push(self.cast(v.clone(), shape.ty)?);
        }
        if let Some(len) = &shape.len {
            let len = self.length(len)?;
            while out.len() < len {
                out.push(self.zero(shape.ty)?);
            }
            out.truncate(len);
        }
        Ok(Val::List(shape.ty, Rc::new(out)))
    }

    fn length(&mut self, e: &Expr) -> Result<usize> {
        let v = self.eval(e, None)?;
        match self.known(&v) {
            Some([n, ..]) if n >= 1.0 && n <= MAX_LENGTH as f32 => Ok(n as usize),
            _ => self.fail(Why::Constant("[ ]".into())),
        }
    }

    /// What a declaration holds first.
    fn initial(&mut self, l: &Local) -> Result<Val> {
        self.line = l.line;
        match &l.init {
            Some(e) => {
                let v = self.eval(e, Some(l.shape.ty))?;
                self.fit(v, &l.shape)
            }
            None if l.shape.array => {
                let len = match &l.shape.len {
                    Some(e) => self.length(e)?,
                    None => return self.fail(Why::Constant("[ ]".into())),
                };
                let one = self.zero(l.shape.ty)?;
                Ok(Val::List(l.shape.ty, Rc::new(vec![one; len])))
            }
            None => self.zero(l.shape.ty),
        }
    }

    /// A plain number.
    pub fn num(&mut self, v: Val) -> Result<V> {
        match self.cast(v, FLOAT)? {
            Val::Num(_, v) => Ok(v),
            _ => self.fail(Why::Kind("float".into())),
        }
    }

    /// An int, a float or a triple alike.
    pub fn triple(&mut self, v: Val) -> Result<V> {
        match self.cast(v, VECTOR)? {
            Val::Num(_, v) => Ok(v),
            _ => self.fail(Why::Kind("color".into())),
        }
    }

    /// 1 where `v` counts as true, else 0.
    pub fn truth(&mut self, v: Val) -> Result<V> {
        let Val::Num(ty, v) = self.plain(v) else { return self.fail(Why::Kind("int".into())) };
        if self.b.is_truth(v) && self.b.is_even(v) {
            return Ok(v);
        }
        let zero = self.b.num(0.0);
        let same = self.same(ty, v, zero);
        Ok(self.b.not(same))
    }

    /// 1 where all of `a` and `b` are the same.
    fn same(&mut self, ty: Ty, a: V, b: V) -> V {
        let each = self.b.two(Two::Same, a, b);
        if !matches!(ty, Ty::Triple(_)) || self.b.is_even(each) {
            return each;
        }
        let sum = self.b.weigh(each, [1.0; 3]);
        let most = self.b.num(2.5);
        self.b.two(Two::Less, most, sum)
    }

    /// `b` where `c` is 1, else `a`.
    pub fn pick(&mut self, a: &Val, b: &Val, c: V) -> Result<Val> {
        if let Some([k, ..]) = self.b.known(c) {
            return Ok(if k == 0.0 { a.clone() } else { b.clone() });
        }
        self.burn()?;
        Ok(match (a, b) {
            (Val::Whole(x), Val::Whole(y)) if x == y => a.clone(),
            (Val::Whole(x), Val::Num(Ty::Int, _) | Val::Whole(_)) | (Val::Num(Ty::Int, _), Val::Whole(x)) => {
                return self.too_large(*x)
            }
            (Val::Whole(_), Val::Num(..)) | (Val::Num(..), Val::Whole(_)) => {
                let (a, b) = (self.plain(a.clone()), self.plain(b.clone()));
                self.pick(&a, &b, c)?
            }
            (Val::Num(ta, a), Val::Num(tb, b)) => {
                let ty = wider(*ta, *tb);
                Val::Num(ty, self.b.pick(*a, *b, c))
            }
            (Val::Str(x), Val::Str(y)) if x == y => a.clone(),
            (Val::Str(_), Val::Str(_)) => return self.fail(Why::Constant("string".into())),
            (Val::Mat(x), Val::Mat(y)) if Rc::ptr_eq(x, y) => a.clone(),
            (Val::Mat(x), Val::Mat(y)) => Val::Mat(Rc::new(std::array::from_fn(|i| self.b.pick(x[i], y[i], c)))),
            (Val::List(_, x), Val::List(_, y)) if Rc::ptr_eq(x, y) => a.clone(),
            (Val::Struct(_, x), Val::Struct(_, y)) if Rc::ptr_eq(x, y) => a.clone(),
            (Val::List(t, x), Val::List(_, y)) => Val::List(*t, self.pick_all(x, y, c)?),
            (Val::Struct(i, x), Val::Struct(_, y)) => Val::Struct(*i, self.pick_all(x, y, c)?),
            // Not written on one of the ways.
            (Val::None, v) | (v, Val::None) => v.clone(),
            _ => return self.fail(Why::Kind("?".into())),
        })
    }

    fn too_large<R>(&self, i: i32) -> Result<R> {
        self.fail(Why::Unsupported(i.to_string()))
    }

    fn pick_all(&mut self, a: &[Val], b: &[Val], c: V) -> Result<Rc<Vec<Val>>> {
        Ok(Rc::new(a.iter().zip(b).map(|(a, b)| self.pick(a, b, c)).collect::<Result<_>>()?))
    }

    /// Makes the variables what `slots` holds where `c` is 1.
    fn merge(&mut self, slots: Vec<Val>, c: V) -> Result<()> {
        for (i, v) in slots.into_iter().enumerate().take(self.slots.len()) {
            if let (Val::Num(_, a), Val::Num(_, b)) = (&self.slots[i], &v) {
                if a == b {
                    continue;
                }
            }
            let own = std::mem::replace(&mut self.slots[i], Val::None);
            self.slots[i] = self.pick(&own, &v, c)?;
        }
        Ok(())
    }

    // Statements, each telling whether anything runs on behind it.

    fn scoped(&mut self, f: impl FnOnce(&mut Self) -> Result<bool>) -> Result<bool> {
        let (held, inner) = (self.slots.len(), self.inner.len());
        self.scopes.push(vec![]);
        let go = f(self)?;
        self.scopes.pop();
        self.slots.truncate(held);
        self.inner.truncate(inner);
        Ok(go)
    }

    /// Runs a function's or the shader's statements and brings all its returns together.
    fn body(&mut self, body: &[Stmt]) -> Result<()> {
        let mark = self.exits.len();
        let (path, loops) = (self.path, std::mem::take(&mut self.loops));
        let go = self.scoped(|r| r.stmts(body))?;
        self.loops = loops;
        self.leave(mark, Leave::Return, go)?;
        self.path = path;
        Ok(())
    }

    /// Takes the exits of one kind past `mark` back in, telling whether anything gets here.
    fn leave(&mut self, mark: usize, how: Leave, go: bool) -> Result<bool> {
        let (mine, rest): (Vec<_>, Vec<_>) = self.exits.drain(mark..).partition(|e| e.how == how);
        self.exits.extend(rest);
        let mut path = go.then_some(self.path);
        for e in mine {
            match path {
                None => {
                    let held = self.slots.len();
                    self.slots = e.slots;
                    self.slots.truncate(held);
                    path = Some(e.path);
                }
                Some(p) => {
                    self.merge(e.slots, e.path)?;
                    path = Some(self.b.or(p, e.path));
                }
            }
        }
        if let Some(p) = path {
            self.path = p;
        }
        Ok(path.is_some())
    }

    fn stmts(&mut self, list: &[Stmt]) -> Result<bool> {
        for s in list {
            if !self.stmt(s)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn stmt(&mut self, s: &Stmt) -> Result<bool> {
        self.burn()?;
        self.line = s.line;
        match &s.s {
            S::Local(list) => {
                for l in list {
                    let v = self.initial(l)?;
                    self.declare(&l.name, v);
                }
                Ok(true)
            }
            S::Expr(e) => self.eval(e, None).map(|_| true),
            S::Block(list) => self.deeper(|r| r.scoped(|r| r.stmts(list))),
            S::If(c, yes, no) => self.deeper(|r| r.branch(c, yes, no.as_deref())),
            S::Loop(first, test, step, body, late) => self.deeper(|r| {
                r.scoped(|r| {
                    if let Some(s) = first {
                        r.stmt(s)?;
                    }
                    r.rounds(test.as_ref(), step.as_ref(), body, *late)
                })
            }),
            S::Break if self.loops > 0 => self.exit(Leave::Break),
            S::Continue if self.loops > 0 => self.exit(Leave::Continue),
            S::Break => self.fail(Why::Unexpected("break".into())),
            S::Continue => self.fail(Why::Unexpected("continue".into())),
            S::Return(v) => {
                let (slot, ty) = self.gives;
                if let Some(e) = v {
                    let v = self.eval(e, Some(ty))?;
                    self.slots[slot] = self.cast(v, ty)?;
                }
                self.exit(Leave::Return)
            }
            S::Function(f) => {
                self.inner.push((self.scopes.len() - 1, f.clone()));
                Ok(true)
            }
        }
    }

    fn exit(&mut self, how: Leave) -> Result<bool> {
        let slots = self.held()?;
        self.exits.push(Exit { how, path: self.path, slots });
        Ok(false)
    }

    fn branch(&mut self, c: &Expr, yes: &Stmt, no: Option<&Stmt>) -> Result<bool> {
        let c = self.eval(c, None)?;
        let c = self.truth(c)?;
        if let Some([k, ..]) = self.b.known(c) {
            return match (k != 0.0, no) {
                (true, _) => self.scoped(|r| r.stmt(yes)),
                (false, Some(no)) => self.scoped(|r| r.stmt(no)),
                _ => Ok(true),
            };
        }
        let not = self.b.not(c);
        let start = self.path;
        let before = self.held()?;
        let into = self.b.and(start, c);
        self.path = into;
        let go_yes = self.scoped(|r| r.stmt(yes))?;
        let after = std::mem::replace(&mut self.slots, before);
        let path_yes = self.path;
        let past = self.b.and(start, not);
        self.path = past;
        let go_no = match no {
            Some(no) => self.scoped(|r| r.stmt(no))?,
            None => true,
        };
        match (go_yes, go_no) {
            (true, true) => {
                self.merge(after, c)?;
                self.path = if path_yes == into && self.path == past { start } else { self.b.or(path_yes, self.path) };
            }
            (true, false) => {
                self.slots = after;
                self.path = path_yes;
            }
            _ => {}
        }
        Ok(go_yes || go_no)
    }

    fn rounds(&mut self, test: Option<&Expr>, step: Option<&Expr>, body: &Stmt, late: bool) -> Result<bool> {
        let line = self.line;
        let mark = self.exits.len();
        let start = self.path;
        let mut unsure = 0;
        let mut round = 0;
        self.loops += 1;
        let go = loop {
            self.burn()?;
            if let Some(test) = test.filter(|_| !late || round > 0) {
                let c = self.eval(test, None)?;
                let c = self.truth(c)?;
                match self.b.known(c) {
                    Some([0.0, ..]) => break true,
                    Some(_) => {}
                    None => {
                        unsure += 1;
                        let not = self.b.not(c);
                        let path = self.b.and(self.path, not);
                        let slots = self.held()?;
                        self.exits.push(Exit { how: Leave::Break, path, slots });
                        self.path = self.b.and(self.path, c);
                    }
                }
            }
            if unsure > ROUNDS {
                self.line = line;
                return self.fail(Why::Endless);
            }
            let (inner, before) = (self.exits.len(), self.path);
            let go = self.scoped(|r| r.stmt(body))?;
            if !self.leave(inner, Leave::Continue, go)? {
                break false;
            }
            if self.exits.len() == inner {
                self.path = before;
            } else if test.is_none() {
                unsure += 1;
            }
            if let Some(step) = step {
                self.eval(step, None)?;
            }
            round += 1;
        };
        self.loops -= 1;
        let go = self.leave(mark, Leave::Break, go)?;
        if go && self.exits.len() == mark {
            self.path = start;
        }
        Ok(go)
    }

    // Expressions.

    /// The value of `e`, which goes where a `want` is needed: noise gives one number or three by that.
    pub fn eval(&mut self, e: &Expr, want: Option<Ty>) -> Result<Val> {
        self.burn()?;
        self.line = e.line;
        self.deeper(|r| match &e.e {
            E::Int(i) => Ok(r.int_val(*i)),
            E::Float(f) => Ok(Val::Num(FLOAT, r.b.num(*f))),
            E::Str(s) => Ok(Val::Str(s.clone())),
            E::Name(n) => match r.find(n) {
                Some(slot) => Ok(r.slots[slot].clone()),
                None if &**n == "Ci" => r.fail(Why::Closure("Ci".into())),
                None => r.fail(Why::Unknown(n.to_string())),
            },
            E::Index(a, i) => r.index(a, i),
            E::Field(a, name) => {
                let v = r.eval(a, None)?;
                let at = r.field(&v, name)?;
                r.get(&v, at)
            }
            E::Assign(to, op, v, before) => r.assign(to, *op, v, *before),
            E::Neg(a) => match r.eval(a, want)? {
                Val::Whole(i) => Ok(r.int_val(i.wrapping_neg())),
                Val::Num(ty, v) => Ok(Val::Num(ty, r.b.scale(v, -1.0, [0.0; 3]))),
                Val::Mat(m) => Ok(Val::Mat(Rc::new(std::array::from_fn(|i| r.b.scale(m[i], -1.0, [0.0; 3]))))),
                _ => r.fail(Why::Kind("-".into())),
            },
            E::Not(a) => {
                let v = r.eval(a, None)?;
                let v = r.truth(v)?;
                Ok(Val::Num(Ty::Int, r.b.not(v)))
            }
            E::BitNot(a) => {
                let v = r.eval(a, None)?;
                match r.whole(&v) {
                    Some(x) => Ok(r.int_val(!x)),
                    None => r.fail(Why::Constant("~".into())),
                }
            }
            E::Two(op @ (Op::And | Op::Or), a, b) => r.both(*op, a, b),
            E::Two(op, a, b) => {
                let want = want.filter(|_| matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div));
                let (a, b) = (r.eval(a, want)?, r.eval(b, want)?);
                r.binary(*op, a, b)
            }
            E::Pick(c, a, b) => {
                let c = r.eval(c, None)?;
                let c = r.truth(c)?;
                match r.b.known(c) {
                    Some([k, ..]) => r.eval(if k != 0.0 { a } else { b }, want),
                    None => {
                        let not = r.b.not(c);
                        let a = r.under(c, |r| r.eval(a, want))?;
                        let b = r.under(not, |r| r.eval(b, want))?;
                        r.pick(&b, &a, c)
                    }
                }
            }
            E::Call(name, args) => r.call(name, args, want),
            E::Make(ty, args) => r.make(*ty, args),
            E::List(list) => {
                let mut out = vec![];
                for e in list {
                    out.push(r.eval(e, want)?);
                }
                Ok(Val::List(want.unwrap_or(FLOAT), Rc::new(out)))
            }
            E::Both(a, b) => {
                r.eval(a, None)?;
                r.eval(b, want)
            }
        })
    }

    fn both(&mut self, op: Op, a: &Expr, b: &Expr) -> Result<Val> {
        let a = self.eval(a, None)?;
        let a = self.truth(a)?;
        // The second is not looked at where the first says it all, it may read past an array's end.
        if let Some([k, ..]) = self.b.known(a) {
            if (op == Op::And) == (k == 0.0) {
                return Ok(Val::Num(Ty::Int, a));
            }
        }
        let on = if op == Op::And { a } else { self.b.not(a) };
        let b = self.under(on, |r| {
            let b = r.eval(b, None)?;
            r.truth(b)
        })?;
        Ok(Val::Num(Ty::Int, if op == Op::And { self.b.and(a, b) } else { self.b.or(a, b) }))
    }

    /// Runs a part of an expression that is only come to where `c` is 1, so what it writes is written there alone.
    fn under<R>(&mut self, c: V, f: impl FnOnce(&mut Self) -> Result<R>) -> Result<R> {
        if self.b.known(c).is_some() {
            return f(self);
        }
        let start = self.path;
        let before = self.held()?;
        self.path = self.b.and(start, c);
        let out = f(self)?;
        self.path = start;
        let after = std::mem::replace(&mut self.slots, before);
        self.merge(after, c)?;
        Ok(out)
    }

    /// A type made of `args`.
    fn make(&mut self, ty: Ty, args: &[Expr]) -> Result<Val> {
        let mut vals = vec![];
        for a in args {
            vals.push(self.eval(a, (args.len() == 1).then_some(ty))?);
        }
        let mut space = None;
        while let Some(Val::Str(s)) = vals.first() {
            if ty == Ty::Str {
                break;
            }
            space = Some(s.to_string());
            vals.remove(0);
        }
        let n = vals.len();
        match (ty, n) {
            (Ty::Matrix, 0) if space.is_some() => {
                self.space(space.as_deref().unwrap_or_default())?;
                let one = self.b.num(1.0);
                self.cast(Val::Num(FLOAT, one), ty)
            }
            (_, 1) => {
                let v = vals.remove(0);
                self.cast(v, ty)
            }
            (Ty::Triple(kind), 3) => {
                let v = self.join(&vals, ty)?;
                match space {
                    Some(s) if kind == Triple::Color => {
                        let v = self.triple(v)?;
                        self.from_space(&s, v)
                    }
                    Some(s) => self.space(&s).map(|_| v),
                    None => Ok(v),
                }
            }
            (Ty::Matrix, 16) => {
                let mut m = [0; 16];
                for (m, v) in m.iter_mut().zip(vals) {
                    *m = self.num(v)?;
                }
                Ok(Val::Mat(Rc::new(m)))
            }
            _ => self.fail(Why::Arguments(name_of(ty).into())),
        }
    }

    pub fn binary(&mut self, op: Op, a: Val, b: Val) -> Result<Val> {
        let truth = |v| Ok(Val::Num(Ty::Int, v));
        if let (Some(x), Some(y)) = (self.whole(&a), self.whole(&b)) {
            return self.wholes_known(op, x, y);
        }
        if matches!(op, Op::Add | Op::Sub | Op::Mul) {
            if let (Val::Whole(i), Val::Num(Ty::Int, _)) | (Val::Num(Ty::Int, _), Val::Whole(i)) = (&a, &b) {
                return self.too_large(*i);
            }
        }
        let (ta, a, tb, b) = match (self.plain(a), self.plain(b)) {
            (Val::Num(ta, a), Val::Num(tb, b)) => (ta, a, tb, b),
            (Val::Str(a), Val::Str(b)) => {
                let v = match op {
                    Op::Add if a.len() + b.len() > MAX_TEXT => return self.fail(Why::Long),
                    Op::Add => return Ok(Val::Str(format!("{a}{b}").into())),
                    Op::Equal => a == b,
                    Op::Differ => a != b,
                    _ => return self.fail(Why::Kind("string".into())),
                };
                return truth(self.b.num(f32::from(u8::from(v))));
            }
            (a @ Val::Mat(_), b) | (a, b @ Val::Mat(_)) => return self.matrices(op, a, b),
            _ => return self.fail(Why::Kind(sign(op).into())),
        };
        let ty = wider(ta, tb);
        let plain = |r: &mut Self, o| Ok(Val::Num(ty, r.b.two(o, a, b)));
        match op {
            Op::Add => plain(self, Two::Add),
            Op::Sub => plain(self, Two::Sub),
            Op::Mul => plain(self, Two::Mul),
            Op::Div => {
                if ty == Ty::Int {
                    return Ok(Val::Num(ty, self.wholes(a, b)));
                }
                Ok(Val::Num(ty, self.b.two(Two::Div, a, b)))
            }
            Op::Rem => Ok(Val::Num(ty, self.left_over(a, b, ty == Ty::Int))),
            Op::Less | Op::AtLeast | Op::More | Op::AtMost => {
                if matches!(ty, Ty::Triple(_)) {
                    return self.fail(Why::Kind(sign(op).into()));
                }
                let (x, y) = if matches!(op, Op::Less | Op::AtLeast) { (a, b) } else { (b, a) };
                let v = self.b.two(Two::Less, x, y);
                truth(if matches!(op, Op::Less | Op::More) { v } else { self.b.not(v) })
            }
            Op::Equal => truth(self.same(ty, a, b)),
            Op::Differ => {
                let v = self.same(ty, a, b);
                truth(self.b.not(v))
            }
            Op::And | Op::Or => self.fail(Why::Unexpected(sign(op).into())),
            Op::BitAnd | Op::BitOr | Op::BitXor | Op::Left | Op::Right => {
                if ty != Ty::Int {
                    return self.fail(Why::Kind(sign(op).into()));
                }
                if self.b.is_truth(a) && self.b.is_truth(b) {
                    match op {
                        Op::BitAnd => return truth(self.b.and(a, b)),
                        Op::BitOr => return truth(self.b.or(a, b)),
                        Op::BitXor => {
                            let v = self.same(ty, a, b);
                            return truth(self.b.not(v));
                        }
                        _ => {}
                    }
                }
                if let (Op::Left | Op::Right, true, Some([by, ..])) = (op, self.unknown(a), self.b.known(b)) {
                    if (0.0..=20.0).contains(&by) {
                        let f = by.trunc().exp2();
                        let v = self.b.scale(a, if op == Op::Left { f } else { 1.0 / f }, [0.0; 3]);
                        return truth(if op == Op::Left { v } else { self.b.one(One::Floor, v) });
                    }
                }
                if op == Op::BitAnd {
                    let (v, bits) = if self.unknown(a) { (a, b) } else { (b, a) };
                    if let (true, Some([bits, ..])) = (self.unknown(v), self.b.known(bits)) {
                        if let Some(v) = self.masked(v, bits) {
                            return truth(v);
                        }
                    }
                }
                self.fail(Why::Constant(sign(op).into()))
            }
        }
    }

    fn wholes_known(&mut self, op: Op, x: i32, y: i32) -> Result<Val> {
        let v = match op {
            Op::Add => x.wrapping_add(y),
            Op::Sub => x.wrapping_sub(y),
            Op::Mul => x.wrapping_mul(y),
            Op::Div | Op::Rem if y == 0 => 0,
            Op::Div => x.wrapping_div(y),
            Op::Rem => x.wrapping_rem(y),
            Op::Less => (x < y).into(),
            Op::More => (x > y).into(),
            Op::AtMost => (x <= y).into(),
            Op::AtLeast => (x >= y).into(),
            Op::Equal => (x == y).into(),
            Op::Differ => (x != y).into(),
            Op::And => (x != 0 && y != 0).into(),
            Op::Or => (x != 0 || y != 0).into(),
            Op::BitAnd => x & y,
            Op::BitOr => x | y,
            Op::BitXor => x ^ y,
            Op::Left => x.wrapping_shl(y as u32),
            Op::Right => x.wrapping_shr(y as u32),
        };
        Ok(self.int_val(v))
    }

    /// `v & bits` for one bit or for all below one, None for others.
    fn masked(&mut self, v: V, bits: f32) -> Option<V> {
        let bits = (bits >= 1.0 && bits < 1e6).then_some(bits as u32)?;
        let all = (bits + 1).is_power_of_two();
        if !all && !bits.is_power_of_two() {
            return None;
        }
        let over = self.b.num(if all { bits + 1 } else { bits * 2 } as f32);
        let rest = self.b.two(Two::Mod, v, over);
        if all {
            return Some(rest);
        }
        let least = self.b.num(bits as f32);
        let under = self.b.two(Two::Less, rest, least);
        Some(self.b.scale(under, -(bits as f32), [bits as f32; 3]))
    }

    /// How often one int goes into another.
    fn wholes(&mut self, a: V, b: V) -> V {
        let mut q = self.b.two(Two::Div, a, b);
        if self.unknown(q) {
            // A float's 49 / 49 may come out just under 1.
            q = self.b.scale(q, 1.000001, [0.0; 3]);
        }
        self.b.one(One::Trunc, q)
    }

    /// What dividing leaves, with the sign of `a`.
    pub fn left_over(&mut self, a: V, b: V, ints: bool) -> V {
        let q = if ints {
            self.wholes(a, b)
        } else {
            let q = self.b.two(Two::Div, a, b);
            self.b.one(One::Trunc, q)
        };
        let m = self.b.two(Two::Mul, q, b);
        self.b.two(Two::Sub, a, m)
    }

    fn matrices(&mut self, op: Op, a: Val, b: Val) -> Result<Val> {
        let whole = matches!((&a, &b), (Val::Mat(_), Val::Mat(_)));
        let (Val::Mat(x), Val::Mat(y)) = (self.cast(a, Ty::Matrix)?, self.cast(b, Ty::Matrix)?) else {
            return self.fail(Why::Kind("matrix".into()));
        };
        match op {
            Op::Mul => Ok(Val::Mat(Rc::new(self.times(&x, &y)))),
            Op::Div if !whole => {
                let d = y[0];
                Ok(Val::Mat(Rc::new(std::array::from_fn(|i| self.b.two(Two::Div, x[i], d)))))
            }
            Op::Equal | Op::Differ => {
                let mut all = self.b.num(1.0);
                for i in 0..16 {
                    let v = self.b.two(Two::Same, x[i], y[i]);
                    all = self.b.and(all, v);
                }
                Ok(Val::Num(Ty::Int, if op == Op::Equal { all } else { self.b.not(all) }))
            }
            _ => self.fail(Why::Unsupported(format!("matrix {}", sign(op)))),
        }
    }

    fn times(&mut self, x: &[V; 16], y: &[V; 16]) -> [V; 16] {
        std::array::from_fn(|i| {
            let mut sum = self.b.num(0.0);
            for k in 0..4 {
                let v = self.b.two(Two::Mul, x[4 * (i / 4) + k], y[4 * k + i % 4]);
                sum = self.b.two(Two::Add, sum, v);
            }
            sum
        })
    }

    // Parts of values.

    fn field(&self, v: &Val, name: &str) -> Result<At> {
        match v {
            Val::Num(Ty::Triple(_), _) => match name {
                "x" | "r" => Ok(At::Field(0)),
                "y" | "g" => Ok(At::Field(1)),
                "z" | "b" => Ok(At::Field(2)),
                _ => self.fail(Why::Unknown(name.into())),
            },
            Val::Struct(i, _) => match self.file.structs[*i].fields.iter().position(|f| &*f.name == name) {
                Some(k) => Ok(At::Field(k)),
                None => self.fail(Why::Unknown(name.into())),
            },
            _ => self.fail(Why::Kind(name.into())),
        }
    }

    fn index(&mut self, a: &Expr, i: &Expr) -> Result<Val> {
        let v = self.eval(a, None)?;
        let i = self.eval(i, None)?;
        let i = self.num(i)?;
        self.get(&v, At::Index(i))
    }

    /// The parts `v` is made of.
    fn parts(&mut self, v: &Val) -> Result<Rc<Vec<Val>>> {
        Ok(match v {
            Val::Num(Ty::Triple(_), v) => Rc::new((0..3).map(|i| Val::Num(FLOAT, self.b.part(*v, i))).collect()),
            Val::Mat(m) => {
                let row = |i: usize| Rc::new((0..4).map(|k| Val::Num(FLOAT, m[4 * i + k])).collect::<Vec<_>>());
                Rc::new((0..4).map(|i| Val::List(FLOAT, row(i))).collect())
            }
            Val::List(_, l) | Val::Struct(_, l) => l.clone(),
            _ => return self.fail(Why::Kind("[ ]".into())),
        })
    }

    fn get(&mut self, v: &Val, at: At) -> Result<Val> {
        if let (Val::Num(Ty::Triple(_), v), At::Field(i)) = (v, at) {
            return Ok(Val::Num(FLOAT, self.b.part(*v, i)));
        }
        let parts = self.parts(v)?;
        match at {
            At::Field(i) => Ok(parts[i].clone()),
            At::Index(i) => match self.b.known(i) {
                // Past either end the nearest counts, as the standard leaves it open.
                Some([k, ..]) => match parts.len() {
                    0 => self.fail(Why::Kind("[ ]".into())),
                    n => Ok(parts[(k.max(0.0) as usize).min(n - 1)].clone()),
                },
                None => {
                    let Some(mut out) = parts.first().cloned() else { return self.fail(Why::Kind("[ ]".into())) };
                    for (k, p) in parts.iter().enumerate().skip(1) {
                        let here = if k + 1 == parts.len() {
                            let k = self.b.num(k as f32 - 0.5);
                            self.b.two(Two::Less, k, i)
                        } else {
                            let k = self.b.num(k as f32);
                            self.b.two(Two::Same, i, k)
                        };
                        out = self.pick(&out, p, here)?;
                    }
                    Ok(out)
                }
            },
        }
    }

    /// `v` with what `path` names set to `new`.
    fn put(&mut self, v: &Val, path: &[At], new: Val) -> Result<Val> {
        let Some((at, rest)) = path.split_first() else {
            return match v {
                Val::Num(ty, _) => self.cast(new, *ty),
                Val::Whole(_) => self.cast(new, Ty::Int),
                Val::List(ty, l) => {
                    let Val::List(_, n) = new else { return self.fail(Why::Kind("[ ]".into())) };
                    let mut out = vec![];
                    for i in 0..l.len() {
                        out.push(match n.get(i) {
                            Some(v) => self.cast(v.clone(), *ty)?,
                            None => l[i].clone(),
                        });
                    }
                    Ok(Val::List(*ty, Rc::new(out)))
                }
                Val::Mat(_) => self.cast(new, Ty::Matrix),
                Val::Str(_) => self.cast(new, Ty::Str),
                Val::Struct(i, _) => self.cast(new, Ty::Struct(*i)),
                Val::None => Ok(new),
            };
        };
        let mut parts = self.parts(v)?.to_vec();
        self.spend(parts.len() / 32)?;
        match *at {
            At::Field(i) => parts[i] = self.put(&parts[i], rest, new)?,
            At::Index(i) => match self.b.known(i) {
                Some([k, ..]) => {
                    if k >= 0.0 && (k as usize) < parts.len() {
                        let k = k as usize;
                        parts[k] = self.put(&parts[k], rest, new)?;
                    }
                }
                None => {
                    for (k, p) in parts.iter_mut().enumerate() {
                        let k = self.b.num(k as f32);
                        let here = self.b.two(Two::Same, i, k);
                        let v = self.put(p, rest, new.clone())?;
                        *p = self.pick(p, &v, here)?;
                    }
                }
            },
        }
        Ok(match v {
            Val::Num(ty, _) => self.join(&parts, *ty)?,
            Val::Mat(_) => {
                let mut m = [0; 16];
                for (i, row) in parts.iter().enumerate() {
                    let Val::List(_, row) = row else { continue };
                    for (k, v) in row.iter().enumerate() {
                        m[4 * i + k] = self.num(v.clone())?;
                    }
                }
                Val::Mat(Rc::new(m))
            }
            Val::Struct(i, _) => Val::Struct(*i, Rc::new(parts)),
            Val::List(ty, _) => Val::List(*ty, Rc::new(parts)),
            _ => return self.fail(Why::Kind("=".into())),
        })
    }

    /// What `e` names to write to, None for a value.
    pub fn place(&mut self, e: &Expr) -> Result<Option<Place>> {
        Ok(match &e.e {
            E::Name(n) => match self.find(n) {
                Some(slot) => Some(Place { slot, path: vec![] }),
                None if &**n == "Ci" => return self.fail(Why::Closure("Ci".into())),
                None => return self.fail(Why::Unknown(n.to_string())),
            },
            E::Index(a, i) => {
                let Some(mut p) = self.place(a)? else { return Ok(None) };
                let i = self.eval(i, None)?;
                p.path.push(At::Index(self.num(i)?));
                Some(p)
            }
            E::Field(a, name) => {
                let Some(mut p) = self.place(a)? else { return Ok(None) };
                let v = self.read(&p)?;
                p.path.push(self.field(&v, name)?);
                Some(p)
            }
            _ => None,
        })
    }

    pub fn read(&mut self, p: &Place) -> Result<Val> {
        let mut v = self.slots[p.slot].clone();
        for at in &p.path {
            v = self.get(&v, *at)?;
        }
        Ok(v)
    }

    pub fn write(&mut self, p: &Place, v: Val) -> Result<()> {
        let own = self.slots[p.slot].clone();
        self.slots[p.slot] = self.put(&own, &p.path, v)?;
        Ok(())
    }

    fn assign(&mut self, to: &Expr, op: Option<Op>, v: &Expr, before: bool) -> Result<Val> {
        let line = self.line;
        let Some(p) = self.place(to)? else { return self.fail(Why::Kind("=".into())) };
        let own = self.read(&p)?;
        let want = match &own {
            Val::Num(ty, _) | Val::List(ty, _) => Some(*ty),
            Val::Whole(_) => Some(Ty::Int),
            Val::Struct(i, _) => Some(Ty::Struct(*i)),
            _ => None,
        };
        let mut v = self.eval(v, want)?;
        self.line = line;
        if let Some(op) = op {
            v = self.binary(op, own.clone(), v)?;
        }
        self.write(&p, v)?;
        if before {
            Ok(own)
        } else {
            self.read(&p)
        }
    }

    // Calls.

    /// The scopes seen from scope `at`, as far as it goes itself, None where it is not seen from here.
    fn around(&self, at: usize) -> Option<Around> {
        let own = self.frame..self.scopes.len();
        let mut seen: Vec<_> = self.outer.iter().cloned().chain([own]).filter(|r| r.start <= at).collect();
        let last = seen.last_mut().filter(|r| r.contains(&at))?;
        last.end = at + 1;
        Some(Rc::new(seen))
    }

    /// The functions called `name` that take `count` arguments, from the innermost scope that has any.
    fn named(&self, name: &str, count: usize) -> Vec<(Arc<Function>, Around)> {
        let fits = |f: &Function| f.name == name && f.params.len() == count;
        let mut found: Vec<(Arc<Function>, Around)> = vec![];
        let mut scope = None;
        for (at, f) in self.inner.iter().rev().filter(|(_, f)| fits(f)) {
            if scope.is_some_and(|s| s != *at) {
                break;
            }
            if let Some(seen) = self.around(*at) {
                scope = Some(*at);
                found.push((f.clone(), seen));
            }
        }
        if found.is_empty() {
            found.extend(self.file.functions.iter().filter(|f| fits(f)).map(|f| (f.clone(), Rc::default())));
        }
        found
    }

    fn call(&mut self, name: &str, args: &[Expr], want: Option<Ty>) -> Result<Val> {
        let file = self.file;
        let line = self.line;
        let mut fits = self.named(name, args.len());
        if fits.is_empty() {
            if let Some(i) = file.structs.iter().position(|s| &*s.name == name) {
                let list = Expr::new(line, E::List(args.to_vec()));
                let v = self.eval(&list, None)?;
                return self.cast(v, Ty::Struct(i));
            }
            let declared = file.functions.iter().chain(self.inner.iter().map(|i| &i.1)).any(|f| f.name == name);
            if declared && !crate::calls::is_known(name) {
                return self.fail(Why::Arguments(name.into()));
            }
            return self.builtin(name, args, want);
        }
        let mut vals = vec![];
        if fits.len() > 1 {
            for a in args {
                vals.push(self.eval(a, None)?);
            }
            // The one that has to turn the fewest values into another type.
            let cost = |f: &Function| f.params.iter().zip(&vals).map(|(p, v)| turn(v, &p.local.shape)).sum::<u32>();
            fits.sort_by_key(|(f, _)| (cost(f), want.is_some_and(|w| w != f.gives.ty)));
        }
        let (f, around) = fits.swap_remove(0);
        let mut back = vec![];
        for (i, (p, a)) in f.params.iter().zip(args).enumerate() {
            let v = if p.output {
                let place = self.place(a)?;
                let v = match &place {
                    Some(p) => self.read(p)?,
                    None => self.eval(a, None)?,
                };
                back.push((i, place));
                v
            } else {
                match vals.get(i) {
                    Some(v) => v.clone(),
                    None => self.eval(a, Some(p.local.shape.ty))?,
                }
            };
            let v = match (&v, p.local.shape.array) {
                // An array goes in whole, whatever length the function names.
                (Val::List(..), true) => v,
                _ => self.fit(v, &p.local.shape)?,
            };
            if i < vals.len() {
                vals[i] = v;
            } else {
                vals.push(v);
            }
        }
        self.line = line;
        self.deeper(|r| r.enter(&f, around, vals, back))
    }

    fn enter(
        &mut self,
        f: &Function,
        around: Around,
        args: Vec<Val>,
        back: Vec<(usize, Option<Place>)>,
    ) -> Result<Val> {
        let line = self.line;
        let first = self.slots.len();
        let outer = std::mem::replace(&mut self.outer, around);
        let frame = std::mem::replace(&mut self.frame, self.scopes.len());
        self.scopes.push(vec![]);
        for (p, v) in f.params.iter().zip(args) {
            self.declare(&p.local.name, v);
        }
        let gives = std::mem::replace(&mut self.gives, (self.slots.len(), f.gives.ty));
        let none = self.zero(f.gives.ty)?;
        self.slots.push(none);
        self.body(&f.body)?;
        let out = self.slots[self.gives.0].clone();
        let given: Vec<_> = back.into_iter().map(|(i, p)| (p, self.slots[first + i].clone())).collect();
        self.gives = gives;
        self.scopes.pop();
        self.frame = frame;
        self.outer = outer;
        self.slots.truncate(first);
        self.line = line;
        for (p, v) in given {
            if let Some(p) = p {
                self.write(&p, v)?;
            }
        }
        Ok(out)
    }

    /// Whether a step gives a value nothing before drawing knows.
    fn unknown(&self, v: V) -> bool {
        !matches!(self.b.steps[v], Step::Const(_))
    }
}

/// How far `v` is from what a parameter takes.
fn turn(v: &Val, to: &Shape) -> u32 {
    match (v, to.ty) {
        (Val::List(a, _), b) if to.array => u32::from(*a != b),
        (Val::List(..), _) => 100,
        _ if to.array => 100,
        (Val::Num(a, _), b) if *a == b => 0,
        (Val::Whole(_), Ty::Int) => 0,
        (Val::Whole(_), Ty::Float) => 1,
        (Val::Whole(_), Ty::Triple(_)) => 4,
        (Val::Num(Ty::Triple(_), _), Ty::Triple(_)) => 1,
        (Val::Num(Ty::Int, _), Ty::Float) => 1,
        (Val::Num(Ty::Int | Ty::Float, _), Ty::Triple(_)) => 4,
        (Val::Num(Ty::Float, _), Ty::Int) => 20,
        (Val::Str(_), Ty::Str) | (Val::Mat(_), Ty::Matrix) => 0,
        (Val::Struct(i, _), Ty::Struct(j)) if *i == j => 0,
        _ => 100,
    }
}

pub fn wider(a: Ty, b: Ty) -> Ty {
    match (a, b) {
        (Ty::Triple(Triple::Color), _) | (_, Ty::Triple(Triple::Color)) => Ty::Triple(Triple::Color),
        (Ty::Triple(_), _) => a,
        (_, Ty::Triple(_)) => b,
        (Ty::Int, Ty::Int) => Ty::Int,
        _ => Ty::Float,
    }
}

fn name_of(ty: Ty) -> &'static str {
    match ty {
        Ty::Void => "void",
        Ty::Int => "int",
        Ty::Float => "float",
        Ty::Str => "string",
        Ty::Triple(Triple::Color) => "color",
        Ty::Triple(Triple::Point) => "point",
        Ty::Triple(Triple::Vector) => "vector",
        Ty::Triple(Triple::Normal) => "normal",
        Ty::Matrix => "matrix",
        Ty::Struct(_) => "struct",
    }
}

fn sign(op: Op) -> &'static str {
    match op {
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => "/",
        Op::Rem => "%",
        Op::Less => "<",
        Op::More => ">",
        Op::AtMost => "<=",
        Op::AtLeast => ">=",
        Op::Equal => "==",
        Op::Differ => "!=",
        Op::And => "&&",
        Op::Or => "||",
        Op::BitAnd => "&",
        Op::BitOr => "|",
        Op::BitXor => "^",
        Op::Left => "<<",
        Op::Right => ">>",
    }
}
