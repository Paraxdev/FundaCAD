//! Tokens to the tree in [`crate::ast`], by the precedence of C.

use std::sync::Arc;

use crate::ast::*;
use crate::lex::{Token, T};
use crate::{Error, Result, Why};

/// How deep an expression or a statement may nest, so no file can run the stack out that [`crate::Script::read`] gives.
/// Each pair of brackets takes three.
const DEEP: usize = 400;
/// The most levels of a tree, which a long sum fills without a bracket.
const HIGH: u32 = 250;
/// The longest text strings side by side come to.
pub const MAX_TEXT: usize = 4096;

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    deep: usize,
    structs: Vec<Struct>,
    functions: Vec<Arc<Function>>,
}

const OPS: [&[(&str, Op)]; 10] = [
    &[("||", Op::Or)],
    &[("&&", Op::And)],
    &[("|", Op::BitOr)],
    &[("^", Op::BitXor)],
    &[("&", Op::BitAnd)],
    &[("==", Op::Equal), ("!=", Op::Differ)],
    &[("<", Op::Less), (">", Op::More), ("<=", Op::AtMost), (">=", Op::AtLeast)],
    &[("<<", Op::Left), (">>", Op::Right)],
    &[("+", Op::Add), ("-", Op::Sub)],
    &[("*", Op::Mul), ("/", Op::Div), ("%", Op::Rem)],
];

const ASSIGNS: [(&str, Option<Op>); 11] = [
    ("=", None),
    ("+=", Some(Op::Add)),
    ("-=", Some(Op::Sub)),
    ("*=", Some(Op::Mul)),
    ("/=", Some(Op::Div)),
    ("%=", Some(Op::Rem)),
    ("&=", Some(Op::BitAnd)),
    ("|=", Some(Op::BitOr)),
    ("^=", Some(Op::BitXor)),
    ("<<=", Some(Op::Left)),
    (">>=", Some(Op::Right)),
];

fn builtin(name: &str) -> Option<Ty> {
    Some(match name {
        "void" => Ty::Void,
        "int" => Ty::Int,
        "float" => Ty::Float,
        "string" => Ty::Str,
        "color" => Ty::Triple(Triple::Color),
        "point" => Ty::Triple(Triple::Point),
        "vector" => Ty::Triple(Triple::Vector),
        "normal" => Ty::Triple(Triple::Normal),
        "matrix" => Ty::Matrix,
        _ => return None,
    })
}

pub fn file(tokens: Vec<Token>) -> Result<File> {
    Parser { tokens, at: 0, deep: 0, structs: vec![], functions: vec![] }.file()
}

/// The value of an `#if`.
pub fn whole_number(tokens: Vec<Token>) -> Result<i64> {
    let mut p = Parser { tokens, at: 0, deep: 0, structs: vec![], functions: vec![] };
    let e = p.pick()?;
    match p.peek() {
        T::End => value(&e).ok_or(Error { line: e.line, why: Why::Constant("#if".into()) }),
        _ => p.unexpected(),
    }
}

fn value(e: &Expr) -> Option<i64> {
    Some(match &e.e {
        E::Int(i) => i64::from(*i),
        E::Neg(a) => value(a)?.wrapping_neg(),
        E::Not(a) => i64::from(value(a)? == 0),
        E::Pick(c, a, b) => value(if value(c)? != 0 { a } else { b })?,
        E::Two(op, a, b) => {
            let (a, b) = (value(a)?, value(b)?);
            match op {
                Op::Add => a.wrapping_add(b),
                Op::Sub => a.wrapping_sub(b),
                Op::Mul => a.wrapping_mul(b),
                Op::Div => a.checked_div(b)?,
                Op::Rem => a.checked_rem(b)?,
                Op::Less => (a < b).into(),
                Op::More => (a > b).into(),
                Op::AtMost => (a <= b).into(),
                Op::AtLeast => (a >= b).into(),
                Op::Equal => (a == b).into(),
                Op::Differ => (a != b).into(),
                Op::And => (a != 0 && b != 0).into(),
                Op::Or => (a != 0 || b != 0).into(),
                _ => return None,
            }
        }
        _ => return None,
    })
}

impl Parser {
    fn peek(&self) -> &T {
        self.ahead(0)
    }

    fn ahead(&self, n: usize) -> &T {
        &self.tokens[(self.at + n).min(self.tokens.len() - 1)].t
    }

    fn line(&self) -> u32 {
        self.tokens[self.at.min(self.tokens.len() - 1)].line
    }

    fn next(&mut self) -> T {
        let t = self.peek().clone();
        self.at += 1;
        t
    }

    fn fail<R>(&self, why: Why) -> Result<R> {
        Err(Error { line: self.line(), why })
    }

    fn unexpected<R>(&self) -> Result<R> {
        self.fail(Why::Unexpected(self.peek().shown()))
    }

    fn is(&self, m: &str) -> bool {
        matches!(self.peek(), T::Mark(x) if *x == m)
    }

    fn word(&self, w: &str) -> bool {
        matches!(self.peek(), T::Name(x) if &**x == w)
    }

    fn eat(&mut self, m: &str) -> bool {
        let yes = self.is(m);
        self.at += usize::from(yes);
        yes
    }

    fn eat_word(&mut self, w: &str) -> bool {
        let yes = self.word(w);
        self.at += usize::from(yes);
        yes
    }

    fn need(&mut self, m: &str) -> Result<()> {
        if self.eat(m) {
            Ok(())
        } else {
            self.fail(Why::Expected(m.into(), self.peek().shown()))
        }
    }

    fn name(&mut self) -> Result<Arc<str>> {
        match self.peek().clone() {
            T::Name(n) => {
                self.at += 1;
                Ok(n)
            }
            t => self.fail(Why::Expected("a name".into(), t.shown())),
        }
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

    fn tree(&self, line: u32, e: E) -> Result<Expr> {
        let e = Expr::new(line, e);
        if e.high > HIGH {
            return Err(Error { line, why: Why::Long });
        }
        Ok(e)
    }

    fn ty_at(&self, n: usize) -> Option<Ty> {
        let T::Name(name) = self.ahead(n) else { return None };
        builtin(name).or_else(|| self.structs.iter().position(|s| s.name == *name).map(Ty::Struct))
    }

    fn file(mut self) -> Result<File> {
        let mut shader = None;
        loop {
            match self.peek().clone() {
                T::End => break,
                T::Mark(";") => self.at += 1,
                T::Name(n) if &*n == "struct" => self.strukt()?,
                T::Name(n) if matches!(&*n, "shader" | "surface" | "displacement" | "volume") => {
                    let line = self.line();
                    self.at += 1;
                    let name = self.name()?.to_string();
                    if self.is("[") {
                        self.meta()?;
                    }
                    let (params, body) = (self.params()?, self.body()?);
                    let gives = Shape { ty: Ty::Void, len: None, array: false };
                    // Of several shaders in one file the first is the one to draw.
                    shader.get_or_insert(Arc::new(Function { line, name, gives, params, body }));
                }
                _ => {
                    let line = self.line();
                    while self.eat_word("public") || self.eat_word("static") || self.eat_word("inline") {}
                    if self.word("closure") {
                        return self.fail(Why::Closure("closure color".into()));
                    }
                    let Some(ty) = self.ty_at(0) else {
                        return self.fail(Why::Expected("a shader or a function".into(), self.peek().shown()));
                    };
                    let f = self.function(line, ty)?;
                    self.functions.push(f);
                }
            }
        }
        match shader {
            Some(shader) => Ok(File { structs: self.structs, functions: self.functions, shader }),
            None => self.fail(Why::NoShader),
        }
    }

    fn function(&mut self, line: u32, ty: Ty) -> Result<Arc<Function>> {
        self.at += 1;
        let name = self.name()?.to_string();
        let gives = Shape { ty, len: None, array: false };
        let (params, body) = (self.params()?, self.body()?);
        Ok(Arc::new(Function { line, name, gives, params, body }))
    }

    fn strukt(&mut self) -> Result<()> {
        self.at += 1;
        let name = self.name()?;
        self.need("{")?;
        let mut fields = vec![];
        while !self.eat("}") {
            let Some(ty) = self.ty_at(0) else { return self.fail(Why::Expected("a type".into(), self.peek().shown())) };
            self.at += 1;
            fields.extend(self.locals(ty)?);
            self.need(";")?;
        }
        self.eat(";");
        self.structs.push(Struct { name, fields });
        Ok(())
    }

    /// `[[ type name = value, ... ]]`.
    fn meta(&mut self) -> Result<Vec<Meta>> {
        self.need("[")?;
        self.need("[")?;
        let mut out = vec![];
        while !self.is("]") {
            if self.ty_at(0).is_none() {
                return self.fail(Why::Expected("a type".into(), self.peek().shown()));
            }
            self.at += 1;
            let name = self.name()?;
            if self.eat("[") {
                if !self.is("]") {
                    self.pick()?;
                }
                self.need("]")?;
            }
            self.need("=")?;
            let value = self.initial()?;
            out.push(Meta { name, value });
            if !self.eat(",") {
                break;
            }
        }
        self.need("]")?;
        self.need("]")?;
        Ok(out)
    }

    fn params(&mut self) -> Result<Vec<Param>> {
        self.need("(")?;
        let mut out = vec![];
        while !self.is(")") {
            if out.is_empty() && self.word("void") && *self.ahead(1) == T::Mark(")") {
                self.at += 1;
                break;
            }
            let output = self.eat_word("output");
            let closure = self.eat_word("closure");
            let line = self.line();
            let Some(ty) = self.ty_at(0) else { return self.fail(Why::Expected("a type".into(), self.peek().shown())) };
            self.at += 1;
            let name = self.name()?;
            let shape = self.shape(ty)?;
            let init = if self.eat("=") { Some(self.initial()?) } else { None };
            let meta = if self.is("[") { self.meta()? } else { vec![] };
            out.push(Param { local: Local { line, name, shape, init }, output, closure, meta });
            if !self.eat(",") {
                break;
            }
        }
        self.need(")")?;
        // A shader may carry its metadata here too.
        if self.is("[") {
            self.meta()?;
        }
        Ok(out)
    }

    fn body(&mut self) -> Result<Vec<Stmt>> {
        self.need("{")?;
        let mut out = vec![];
        while !self.eat("}") {
            if *self.peek() == T::End {
                return self.fail(Why::Expected("}".into(), T::End.shown()));
            }
            out.push(self.stmt()?);
        }
        Ok(out)
    }

    /// What stands behind a name that is declared: nothing, or an array's length.
    fn shape(&mut self, ty: Ty) -> Result<Shape> {
        if !self.eat("[") {
            return Ok(Shape { ty, len: None, array: false });
        }
        let len = if self.is("]") { None } else { Some(Arc::new(self.pick()?)) };
        self.need("]")?;
        Ok(Shape { ty, len, array: true })
    }

    fn locals(&mut self, ty: Ty) -> Result<Vec<Local>> {
        let mut out = vec![];
        loop {
            let line = self.line();
            let name = self.name()?;
            let shape = self.shape(ty)?;
            let init = if self.eat("=") { Some(self.initial()?) } else { None };
            out.push(Local { line, name, shape, init });
            if !self.eat(",") {
                return Ok(out);
            }
        }
    }

    fn initial(&mut self) -> Result<Expr> {
        let line = self.line();
        if !self.eat("{") {
            return self.assign();
        }
        self.deeper(|p| {
            let mut list = vec![];
            while !p.is("}") {
                list.push(p.initial()?);
                if !p.eat(",") {
                    break;
                }
            }
            p.need("}")?;
            p.tree(line, E::List(list))
        })
    }

    fn stmt(&mut self) -> Result<Stmt> {
        self.deeper(Self::stmt_in)
    }

    fn stmt_in(&mut self) -> Result<Stmt> {
        let line = self.line();
        let s = |s| Ok(Stmt { line, s });
        if self.eat(";") {
            return s(S::Block(vec![]));
        }
        if self.is("{") {
            return s(S::Block(self.body()?));
        }
        let word = match self.peek() {
            T::Name(n) => n.clone(),
            _ => "".into(),
        };
        match &*word {
            "if" => {
                self.at += 1;
                self.need("(")?;
                let c = self.expr()?;
                self.need(")")?;
                let yes = self.stmt()?;
                let no = if self.eat_word("else") { Some(Box::new(self.stmt()?)) } else { None };
                return s(S::If(c, Box::new(yes), no));
            }
            "while" => {
                self.at += 1;
                self.need("(")?;
                let c = self.expr()?;
                self.need(")")?;
                return s(S::Loop(None, Some(c), None, Box::new(self.stmt()?), false));
            }
            "do" => {
                self.at += 1;
                let body = self.stmt()?;
                if !self.eat_word("while") {
                    return self.fail(Why::Expected("while".into(), self.peek().shown()));
                }
                self.need("(")?;
                let c = self.expr()?;
                self.need(")")?;
                self.need(";")?;
                return s(S::Loop(None, Some(c), None, Box::new(body), true));
            }
            "for" => {
                self.at += 1;
                self.need("(")?;
                let first = self.stmt()?;
                let c = if self.is(";") { None } else { Some(self.expr()?) };
                self.need(";")?;
                let step = if self.is(")") { None } else { Some(self.expr()?) };
                self.need(")")?;
                return s(S::Loop(Some(Box::new(first)), c, step, Box::new(self.stmt()?), false));
            }
            "break" | "continue" => {
                self.at += 1;
                self.need(";")?;
                return s(if &*word == "break" { S::Break } else { S::Continue });
            }
            "return" => {
                self.at += 1;
                let v = if self.is(";") { None } else { Some(self.initial()?) };
                self.need(";")?;
                return s(S::Return(v));
            }
            "closure" => return self.fail(Why::Closure("closure color".into())),
            _ => {}
        }
        let out = match self.ty_at(0) {
            Some(ty) if matches!(self.ahead(1), T::Name(_)) && *self.ahead(2) == T::Mark("(") => {
                return s(S::Function(self.function(line, ty)?));
            }
            Some(ty) if matches!(self.ahead(1), T::Name(_)) => {
                self.at += 1;
                S::Local(self.locals(ty)?)
            }
            _ => S::Expr(self.expr()?),
        };
        self.need(";")?;
        s(out)
    }

    fn expr(&mut self) -> Result<Expr> {
        let mut e = self.assign()?;
        while self.is(",") {
            let line = self.line();
            self.at += 1;
            let b = self.assign()?;
            e = self.tree(line, E::Both(Box::new(e), Box::new(b)))?;
        }
        Ok(e)
    }

    fn assign(&mut self) -> Result<Expr> {
        self.deeper(|p| {
            let to = p.pick()?;
            let line = p.line();
            let T::Mark(m) = *p.peek() else { return Ok(to) };
            let Some((_, op)) = ASSIGNS.iter().find(|a| a.0 == m) else { return Ok(to) };
            p.at += 1;
            let v = p.initial()?;
            p.tree(line, E::Assign(Box::new(to), *op, Box::new(v), false))
        })
    }

    fn pick(&mut self) -> Result<Expr> {
        self.deeper(|p| {
            let c = p.two(0)?;
            let line = p.line();
            if !p.eat("?") {
                return Ok(c);
            }
            let a = p.assign()?;
            p.need(":")?;
            let b = p.assign()?;
            p.tree(line, E::Pick(Box::new(c), Box::new(a), Box::new(b)))
        })
    }

    fn two(&mut self, level: usize) -> Result<Expr> {
        let Some(ops) = OPS.get(level) else { return self.unary() };
        let mut a = self.two(level + 1)?;
        loop {
            let m = match self.peek() {
                T::Mark(m) => *m,
                T::Name(n) if &**n == "or" => "||",
                T::Name(n) if &**n == "and" => "&&",
                _ => return Ok(a),
            };
            let Some((_, op)) = ops.iter().find(|o| o.0 == m) else { return Ok(a) };
            let line = self.line();
            self.at += 1;
            let b = self.two(level + 1)?;
            a = self.tree(line, E::Two(*op, Box::new(a), Box::new(b)))?;
        }
    }

    fn unary(&mut self) -> Result<Expr> {
        self.deeper(|p| {
            let line = p.line();
            let one = Box::new(Expr::new(line, E::Int(1)));
            if p.eat("-") {
                let e = E::Neg(Box::new(p.unary()?));
                return p.tree(line, e);
            }
            if p.eat("+") {
                return p.unary();
            }
            if p.eat("!") || p.eat_word("not") {
                let e = E::Not(Box::new(p.unary()?));
                return p.tree(line, e);
            }
            if p.eat("~") {
                let e = E::BitNot(Box::new(p.unary()?));
                return p.tree(line, e);
            }
            if p.eat("++") {
                let e = E::Assign(Box::new(p.unary()?), Some(Op::Add), one, false);
                return p.tree(line, e);
            }
            if p.eat("--") {
                let e = E::Assign(Box::new(p.unary()?), Some(Op::Sub), one, false);
                return p.tree(line, e);
            }
            if p.is("(") && *p.ahead(2) == T::Mark(")") {
                if let Some(ty) = p.ty_at(1) {
                    p.at += 3;
                    let v = p.unary()?;
                    let e = E::Make(ty, vec![v]);
                    return p.tree(line, e);
                }
            }
            p.postfix()
        })
    }

    fn postfix(&mut self) -> Result<Expr> {
        let mut a = self.primary()?;
        loop {
            let line = self.line();
            let one = Box::new(Expr::new(line, E::Int(1)));
            // `[[` opens metadata, no index starts with a bracket.
            let e = if self.is("[") && *self.ahead(1) != T::Mark("[") {
                self.at += 1;
                let i = self.expr()?;
                self.need("]")?;
                E::Index(Box::new(a), Box::new(i))
            } else if self.eat(".") {
                E::Field(Box::new(a), self.name()?)
            } else if self.eat("++") {
                E::Assign(Box::new(a), Some(Op::Add), one, true)
            } else if self.eat("--") {
                E::Assign(Box::new(a), Some(Op::Sub), one, true)
            } else {
                return Ok(a);
            };
            a = self.tree(line, e)?;
        }
    }

    fn args(&mut self) -> Result<Vec<Expr>> {
        self.need("(")?;
        let mut out = vec![];
        while !self.is(")") {
            out.push(self.initial()?);
            if !self.eat(",") {
                break;
            }
        }
        self.need(")")?;
        Ok(out)
    }

    fn primary(&mut self) -> Result<Expr> {
        let line = self.line();
        let e = match self.next() {
            T::Int(i) => E::Int(i),
            T::Float(f) => E::Float(f),
            T::Str(s) => {
                if !matches!(self.peek(), T::Str(_)) {
                    return self.tree(line, E::Str(s));
                }
                // Strings side by side are one.
                let mut s = s.to_string();
                while let T::Str(more) = self.peek().clone() {
                    self.at += 1;
                    s += &more;
                    if s.len() > MAX_TEXT {
                        return self.fail(Why::Long);
                    }
                }
                E::Str(s.into())
            }
            T::Mark("(") => {
                let e = self.expr()?;
                self.need(")")?;
                return Ok(e);
            }
            T::Name(n) if self.is("(") => {
                let ty = builtin(&n);
                let args = self.args()?;
                match ty {
                    Some(ty) => E::Make(ty, args),
                    None => E::Call(n, args),
                }
            }
            T::Name(n) => E::Name(n),
            _ => {
                self.at -= 1;
                return self.unexpected();
            }
        };
        self.tree(line, e)
    }
}
