//! FC1 dimInput.ts for the drag tools: the size fields float by the cursor and track it, typing holds a field,
//! Tab locks it and moves on, so the cursor then drives only the fields left free, and Enter commits.

use glam::DVec2;

use super::Tool;
use crate::inspector::fields::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name {
    Length,
    Angle,
    Width,
    Height,
    Diameter,
}

impl Name {
    pub fn kind(self) -> Kind {
        if self == Name::Angle {
            Kind::Angle
        } else {
            Kind::Length
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Name::Length => "L",
            Name::Angle => "∠",
            Name::Width => "W",
            Name::Height => "H",
            Name::Diameter => "⌀",
        }
    }
}

pub fn names(tool: Tool) -> &'static [Name] {
    match tool {
        Tool::Line => &[Name::Length, Name::Angle],
        Tool::Rectangle => &[Name::Width, Name::Height],
        Tool::Circle => &[Name::Diameter],
        _ => &[],
    }
}

/// What the cursor alone makes of each field, mm or degrees in the order of `names`.
pub fn live(tool: Tool, a: DVec2, cursor: DVec2) -> Vec<f64> {
    let d = cursor - a;
    match tool {
        Tool::Line => vec![d.length(), d.y.atan2(d.x).to_degrees()],
        Tool::Rectangle => vec![d.x.abs(), d.y.abs()],
        Tool::Circle => vec![2. * d.length()],
        _ => Vec::new(),
    }
}

/// The point that ends the shape from `a`, each field `held` taken over what the cursor says.
pub fn end(tool: Tool, a: DVec2, cursor: DVec2, held: impl Fn(Name) -> Option<f64>) -> DVec2 {
    let d = cursor - a;
    let dir = if d.length_squared() < 1e-16 { DVec2::X } else { d.normalize() };
    match tool {
        Tool::Line if held(Name::Length).is_none() && held(Name::Angle).is_none() => cursor,
        Tool::Line => {
            let len = held(Name::Length).unwrap_or(d.length());
            let ang = held(Name::Angle).map_or(d.y.atan2(d.x), f64::to_radians);
            a + DVec2::new(ang.cos(), ang.sin()) * len
        }
        Tool::Rectangle => {
            let sign = |v: f64| if v < 0. { -1. } else { 1. };
            let x = held(Name::Width).map_or(cursor.x, |w| a.x + sign(d.x) * w);
            let y = held(Name::Height).map_or(cursor.y, |h| a.y + sign(d.y) * h);
            DVec2::new(x, y)
        }
        Tool::Circle => held(Name::Diameter).map_or(cursor, |dia| a + dir * dia / 2.),
        _ => cursor,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DimField {
    pub name: Name,
    /// mm or degrees, what the cursor made of it last, frozen once the field is locked.
    pub live: f64,
    /// The text typed over the live value, None while it shows the live value.
    pub text: Option<String>,
    pub locked: bool,
    /// The typed text read in mm or degrees, None when it reads as no usable value.
    pub value: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DimFields {
    /// The shape's first point, a new one starts the fields afresh.
    pub from: DVec2,
    pub fields: Vec<DimField>,
    pub focus: usize,
    pub problem: Option<String>,
}

pub enum Step {
    /// Not a key for the fields, it goes on to the tool.
    Pass,
    Kept,
    Commit,
}

impl DimFields {
    pub fn new(tool: Tool, from: DVec2, cursor: DVec2) -> Option<Self> {
        let names = names(tool);
        if names.is_empty() {
            return None;
        }
        let fields = names
            .iter()
            .zip(live(tool, from, cursor))
            .map(|(&name, live)| DimField { name, live, text: None, locked: false, value: None })
            .collect();
        Some(Self { from, fields, focus: 0, problem: None })
    }

    pub fn track(&mut self, tool: Tool, cursor: DVec2) {
        for (f, v) in self.fields.iter_mut().zip(live(tool, self.from, cursor)) {
            if !f.locked {
                f.live = v;
            }
        }
    }

    /// A locked field's value: what was typed when it reads, else the live value it was locked at.
    pub fn held(&self, name: Name) -> Option<f64> {
        let f = self.fields.iter().find(|f| f.name == name && f.locked)?;
        match &f.text {
            Some(_) => f.value,
            None => Some(f.live),
        }
    }

    pub fn touched(&self) -> bool {
        self.fields.iter().any(|f| f.locked)
    }

    fn read(f: &mut DimField, length_unit: f64) -> Result<(), String> {
        let Some(text) = &f.text else { return Ok(()) };
        let bare = if f.name == Name::Angle { 1. } else { length_unit };
        let v = crate::inspector::parse::parse_in(f.name.kind(), text, bare);
        f.value = v.as_ref().ok().copied().filter(|v| v.is_finite() && (f.name == Name::Angle || *v > 0.));
        match v {
            Err(e) => Err(e),
            Ok(_) if f.value.is_none() => Err(crate::i18n::t("field.problem.notPositive")),
            Ok(_) => Ok(()),
        }
    }

    /// A key typed into the focused field, `length_unit` the mm a bare length number means.
    pub fn key(&mut self, key: &str, ch: Option<&str>, back: bool, length_unit: f64) -> Step {
        let n = self.fields.len();
        let touched = self.touched();
        let f = &mut self.fields[self.focus];
        match key {
            "enter" if touched => {
                for f in &mut self.fields {
                    if let Err(e) = Self::read(f, length_unit) {
                        self.problem = Some(e);
                        return Step::Kept;
                    }
                }
                return Step::Commit;
            }
            "tab" => {
                f.locked = true;
                self.problem = Self::read(f, length_unit).err();
                self.focus = (self.focus + if back { n - 1 } else { 1 }) % n;
                return Step::Kept;
            }
            "backspace" if f.text.is_some() => {
                f.text.as_mut().map(String::pop);
            }
            "backspace" => f.text = Some(String::new()),
            "enter" | "escape" => return Step::Pass,
            _ => match ch.filter(|c| !c.is_empty() && c.chars().all(|c| !c.is_control())) {
                // @ before anything is typed asks for X and Y of the end point instead.
                Some("@") if f.text.as_deref().unwrap_or("").is_empty() => return Step::Pass,
                Some(c) => f.text.get_or_insert_with(String::new).push_str(c),
                None => return Step::Pass,
            },
        }
        f.locked = true;
        let _ = Self::read(f, length_unit);
        self.problem = None;
        Step::Kept
    }
}
