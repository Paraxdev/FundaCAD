//! Reads the pattern part of Open Shading Language and works a script out to a flat list of steps with no loops, calls
//! or branches left, which a renderer without a shader compiler can draw. Loops run while it is worked out, so how
//! often one goes round may not depend on the place, and both sides of an `if` that does are drawn and picked from.
//! Closures, textures and derivatives are refused by name.

mod ast;
mod calls;
mod flat;
mod lex;
mod parse;
mod run;

#[cfg(test)]
mod tests;

use std::fmt;

pub use flat::{Flat, Global, One, Step, Two, V};

/// Why a script cannot be drawn, and the line that says so, counted from 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Error {
    pub line: u32,
    pub why: Why,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// What was needed and what stood there.
    Expected(String, String),
    Unexpected(String),
    /// A name nothing declares.
    Unknown(String),
    /// A function there is, called with what it does not take.
    Arguments(String),
    /// A value of the wrong kind.
    Kind(String),
    /// A part of the language that is not drawn.
    Unsupported(String),
    /// A function that gives light or a whole material instead of a pattern.
    Closure(String),
    /// A function that reads a picture.
    Texture(String),
    /// A size, index or name that has to be known before drawing.
    Constant(String),
    /// A loop whose end depends on the place, or that has none.
    Endless,
    /// More steps than any renderer would take.
    Long,
    NoShader,
    NoOutputs,
}

impl Why {
    /// A stable name, and what it is about, for a caller with its own wording.
    pub fn parts(&self) -> (&'static str, &str, &str) {
        match self {
            Why::Expected(want, got) => ("expected", want, got),
            Why::Unexpected(a) => ("unexpected", a, ""),
            Why::Unknown(a) => ("unknown", a, ""),
            Why::Arguments(a) => ("arguments", a, ""),
            Why::Kind(a) => ("kind", a, ""),
            Why::Unsupported(a) => ("unsupported", a, ""),
            Why::Closure(a) => ("closure", a, ""),
            Why::Texture(a) => ("texture", a, ""),
            Why::Constant(a) => ("constant", a, ""),
            Why::Endless => ("endless", "", ""),
            Why::Long => ("long", "", ""),
            Why::NoShader => ("noShader", "", ""),
            Why::NoOutputs => ("noOutputs", "", ""),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.why {
            Why::Expected(want, got) => write!(f, "expected {want} but found {got}"),
            Why::Unexpected(a) => write!(f, "{a} does not belong here"),
            Why::Unknown(a) => write!(f, "{a} is not declared"),
            Why::Arguments(a) => write!(f, "{a} does not take these arguments"),
            Why::Kind(a) => write!(f, "{a} is of the wrong type here"),
            Why::Unsupported(a) => write!(f, "{a} is not supported"),
            Why::Closure(a) => write!(f, "{a} makes a whole material, give color, float or vector outputs instead"),
            Why::Texture(a) => write!(f, "{a} reads a picture, take it in through a color input instead"),
            Why::Constant(a) => write!(f, "{a} has to be known before drawing"),
            Why::Endless => write!(f, "this loop has no end that is known before drawing"),
            Why::Long => write!(f, "the script takes too many steps"),
            Why::NoShader => write!(f, "there is no shader in this file"),
            Why::NoOutputs => write!(f, "the shader has no output that can be wired"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// What an input takes or an output gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Float,
    Int,
    /// An int whose widget is a check box.
    Bool,
    Color,
    /// A place, counted in the units the script counts in.
    Point,
    /// A vector or a normal.
    Vector,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub name: String,
    /// The label its metadata gives, else its name with its words apart.
    pub label: String,
    pub kind: Kind,
    /// What it holds unwired, a float three times over. None for one read from the surface, such as `P`.
    pub default: Option<[f32; 3]>,
    pub min: Option<f32>,
    pub max: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub name: String,
    pub label: String,
    pub kind: Kind,
}

/// What an input holds when the script is worked out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Given {
    /// Its own default.
    Default,
    /// A number known now, which loops and branches may depend on.
    Known([f32; 3]),
    /// Something that changes over the surface.
    Wired,
}

/// A script that was read.
#[derive(Clone, Debug)]
pub struct Script {
    file: ast::File,
    /// The shader's own name.
    pub name: String,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
}

impl Script {
    /// Reads `source` and works it out once with its defaults, so what it cannot draw is known at once.
    pub fn read(source: &str) -> Result<Script> {
        let file = parse::file(lex::tokens(source)?)?;
        let (inputs, outputs) = run::sockets(&file)?;
        let s = Script { name: file.shader.name.clone(), file, inputs, outputs };
        s.flat(&|_| Given::Default)?;
        Ok(s)
    }

    /// The steps with each input as `given` tells.
    pub fn flat(&self, given: &dyn Fn(&str) -> Given) -> Result<Flat> {
        run::flat(&self.file, given)
    }
}
