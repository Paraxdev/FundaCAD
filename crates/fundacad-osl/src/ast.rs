//! What a script is read into.

use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Triple {
    Color,
    Point,
    Vector,
    Normal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    Void,
    Int,
    Float,
    Str,
    Triple(Triple),
    Matrix,
    /// By its number in [`File::structs`].
    Struct(usize),
}

/// A type with the length of an array of it, 0 for one whose length its values give.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub ty: Ty,
    pub len: Option<Arc<Expr>>,
    pub array: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub line: u32,
    pub e: E,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Less,
    More,
    AtMost,
    AtLeast,
    Equal,
    Differ,
    And,
    Or,
    BitAnd,
    BitOr,
    BitXor,
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum E {
    Int(i32),
    Float(f32),
    Str(Arc<str>),
    Name(Arc<str>),
    Index(Box<Expr>, Box<Expr>),
    Field(Box<Expr>, Arc<str>),
    /// Written to, with what it is combined with, giving the new value or with the flag the one before.
    Assign(Box<Expr>, Option<Op>, Box<Expr>, bool),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    BitNot(Box<Expr>),
    Two(Op, Box<Expr>, Box<Expr>),
    Pick(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Arc<str>, Vec<Expr>),
    /// `color(a, b, c)` and `(color) a`.
    Make(Ty, Vec<Expr>),
    /// `{a, b}`.
    List(Vec<Expr>),
    Both(Box<Expr>, Box<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Local {
    pub line: u32,
    pub name: Arc<str>,
    pub shape: Shape,
    pub init: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub line: u32,
    pub s: S,
}

#[derive(Clone, Debug, PartialEq)]
pub enum S {
    Local(Vec<Local>),
    Expr(Expr),
    Block(Vec<Stmt>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    /// First, while, step, body, and whether the body goes before the first test.
    Loop(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>, bool),
    Break,
    Continue,
    Return(Option<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    pub name: Arc<str>,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub local: Local,
    pub output: bool,
    /// `closure color`, which nothing draws.
    pub closure: bool,
    pub meta: Vec<Meta>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub line: u32,
    pub name: String,
    pub gives: Shape,
    pub params: Vec<Param>,
    pub body: Vec<Stmt>,
    /// Declared inside another, whose variables it sees.
    pub inside: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Struct {
    pub name: Arc<str>,
    pub fields: Vec<Local>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub structs: Vec<Struct>,
    pub functions: Vec<Arc<Function>>,
    pub shader: Arc<Function>,
}
