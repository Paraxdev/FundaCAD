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
    Radius,
    Sides,
    FirstRadius,
    SecondRadius,
}

/// How many sides a drawn polygon can have.
pub const SIDES: std::ops::RangeInclusive<u32> = 3..=64;

impl Name {
    pub fn kind(self) -> Kind {
        match self {
            Name::Angle => Kind::Angle,
            Name::Sides => Kind::Count,
            _ => Kind::Length,
        }
    }

    /// A key of the catalog.
    pub fn key(self) -> &'static str {
        match self {
            Name::Length => "field.length",
            Name::Angle => "sketch.dim.angle",
            Name::Width => "field.width",
            Name::Height => "field.height",
            Name::Diameter => "field.diameter",
            Name::Radius => "field.radius",
            Name::Sides => "sketch.dim.sides",
            Name::FirstRadius => "sketch.dim.firstRadius",
            Name::SecondRadius => "sketch.dim.secondRadius",
        }
    }

    pub fn icon(self) -> Option<&'static str> {
        match self {
            Name::Angle => Some("angle"),
            Name::Diameter => Some("diameter"),
            _ => None,
        }
    }
}

/// The fields of `tool` once the points `pts` are placed.
pub fn names(tool: Tool, pts: &[DVec2]) -> &'static [Name] {
    match (tool, pts.len()) {
        (_, 0) => &[],
        (Tool::Line, _) => &[Name::Length, Name::Angle],
        (Tool::Rectangle | Tool::CenterRectangle, _) => &[Name::Width, Name::Height],
        (Tool::Rectangle3, 1) => &[Name::Width, Name::Angle],
        (Tool::Rectangle3, _) => &[Name::Height],
        (Tool::Circle | Tool::Circle2, _) => &[Name::Diameter],
        (Tool::Arc, 2) => &[Name::Radius],
        (Tool::Polygon, _) => &[Name::Radius, Name::Sides],
        (Tool::Slot, 1) => &[Name::Length, Name::Width],
        (Tool::Slot, _) => &[Name::Width],
        (Tool::Ellipse, 1) => &[Name::FirstRadius, Name::SecondRadius, Name::Angle],
        (Tool::Ellipse, _) => &[Name::SecondRadius],
        _ => &[],
    }
}

/// The smallest radius an arc between the two placed ends can have, half the chord; 0 for every other shape.
pub fn radius_floor(tool: Tool, pts: &[DVec2]) -> f64 {
    match (tool, pts) {
        (Tool::Arc, [a, b]) => a.distance(*b) / 2.,
        _ => 0.,
    }
}

/// What the cursor alone makes of each field, mm or degrees in the order of `names`. The cursor says nothing about a
/// polygon's sides, the editor fills those in, nor about a slot's width before both centers are placed or an
/// ellipse's second radius before the first, those are NaN.
pub fn live(tool: Tool, pts: &[DVec2], cursor: DVec2) -> Vec<f64> {
    let Some(&a) = pts.first() else { return Vec::new() };
    let d = cursor - a;
    match (tool, pts) {
        (Tool::Line, _) => vec![d.length(), d.y.atan2(d.x).to_degrees()],
        (Tool::Rectangle, _) => vec![d.x.abs(), d.y.abs()],
        (Tool::CenterRectangle, _) => vec![2. * d.x.abs(), 2. * d.y.abs()],
        (Tool::Rectangle3, [a, b]) => vec![d.dot((b - a).normalize_or(DVec2::X).perp()).abs()],
        (Tool::Rectangle3, _) => vec![d.length(), d.y.atan2(d.x).to_degrees()],
        (Tool::Circle, _) => vec![2. * d.length()],
        (Tool::Circle2, _) => vec![d.length()],
        (Tool::Polygon, _) => vec![d.length(), 0.],
        (Tool::Slot, [a, b]) => vec![2. * super::draw::slot_half(*a, *b, cursor)],
        (Tool::Slot, _) => vec![d.length(), f64::NAN],
        (Tool::Ellipse, [a, b]) => vec![super::oval::second_radius(*a, *b, cursor)],
        (Tool::Ellipse, _) => vec![d.length(), f64::NAN, d.y.atan2(d.x).to_degrees()],
        // A cursor in line with both ends draws no arc, the half chord stands in.
        (Tool::Arc, [a, b]) => vec![super::draw::circle3(*a, *b, cursor).map_or(a.distance(*b) / 2., |(_, r)| r)],
        _ => Vec::new(),
    }
}

/// The arc's through point for radius `r` between `a` and `b`, on the cursor's side of the chord (left of a to b
/// when on it), the long way round when the cursor's own arc has its centre on that side.
pub fn arc_through(a: DVec2, b: DVec2, cursor: DVec2, r: f64) -> DVec2 {
    let (m, h) = ((a + b) / 2., a.distance(b) / 2.);
    let u = (b - a).normalize_or(DVec2::X);
    let left = DVec2::new(-u.y, u.x);
    let n = if (cursor - m).dot(left) < 0. { -left } else { left };
    let long = super::draw::circle3(a, b, cursor).is_some_and(|(o, _)| (o - m).dot(n) > 0.);
    let s = (r * r - h * h).max(0.).sqrt();
    m + n * if long { r + s } else { r - s }
}

/// The end of a line from `a` toward `cursor`, its length or angle taken from what is typed.
fn aimed(a: DVec2, cursor: DVec2, length: Option<f64>, angle: Option<f64>) -> DVec2 {
    if length.is_none() && angle.is_none() {
        return cursor;
    }
    let d = cursor - a;
    let ang = angle.map_or(d.y.atan2(d.x), f64::to_radians);
    a + DVec2::new(ang.cos(), ang.sin()) * length.unwrap_or(d.length())
}

/// `far` mm from `a` square to the edge `a` to `b`, on the side `d` points to.
fn beside(a: DVec2, b: DVec2, d: DVec2, far: f64) -> DVec2 {
    let side = (b - a).normalize_or(DVec2::X).perp();
    a + side * far * if d.dot(side) < 0. { -1. } else { 1. }
}

/// The point that ends the shape from the placed `pts`, each field `held` taken over what the cursor says.
pub fn end(tool: Tool, pts: &[DVec2], cursor: DVec2, held: impl Fn(Name) -> Option<f64>) -> DVec2 {
    let Some(&a) = pts.first() else { return cursor };
    let d = cursor - a;
    let dir = if d.length_squared() < 1e-16 { DVec2::X } else { d.normalize() };
    match tool {
        Tool::Line => aimed(a, cursor, held(Name::Length), held(Name::Angle)),
        Tool::Rectangle | Tool::CenterRectangle => {
            let part = if tool == Tool::Rectangle { 1. } else { 0.5 };
            let sign = |v: f64| if v < 0. { -part } else { part };
            let x = held(Name::Width).map_or(cursor.x, |w| a.x + sign(d.x) * w);
            let y = held(Name::Height).map_or(cursor.y, |h| a.y + sign(d.y) * h);
            DVec2::new(x, y)
        }
        Tool::Rectangle3 => match (pts, held(Name::Height)) {
            (&[a, b], Some(h)) => beside(a, b, d, h),
            (&[_, _], None) => cursor,
            _ => aimed(a, cursor, held(Name::Width), held(Name::Angle)),
        },
        Tool::Circle2 => held(Name::Diameter).map_or(cursor, |dia| a + dir * dia),
        Tool::Circle => held(Name::Diameter).map_or(cursor, |dia| a + dir * dia / 2.),
        Tool::Polygon => held(Name::Radius).map_or(cursor, |r| a + dir * r),
        Tool::Slot => match (pts, held(Name::Length), held(Name::Width)) {
            (&[_], Some(len), _) => a + dir * len,
            (&[a, b], _, Some(w)) => beside(a, b, d, w / 2.),
            _ => cursor,
        },
        Tool::Ellipse => match (pts, held(Name::SecondRadius)) {
            (&[a, b], Some(r)) => beside(a, b, d, r),
            (&[_, _], None) => cursor,
            _ => aimed(a, cursor, held(Name::FirstRadius), held(Name::Angle)),
        },
        Tool::Arc => match (pts, held(Name::Radius)) {
            ([a, b], Some(r)) => arc_through(*a, *b, cursor, r),
            _ => cursor,
        },
        _ => cursor,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DimField {
    pub name: Name,
    /// mm, degrees or a count, what the cursor made of it last, frozen once the field is locked.
    pub live: f64,
    /// The text typed over the live value, None while it shows the live value.
    pub text: Option<String>,
    pub locked: bool,
    /// The typed text read the same way, None when it reads as no usable value.
    pub value: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DimFields {
    /// The points placed so far, other ones start the fields afresh.
    pub pts: Vec<DVec2>,
    /// The width a 3 point rectangle's first edge was locked at.
    pub edge: Option<f64>,
    /// The least a typed length may be, half the chord for an arc radius.
    pub floor: f64,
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

pub fn sides_range() -> String {
    crate::i18n::tr!("sketch.dim.sidesRange", min = *SIDES.start(), max = *SIDES.end())
}

impl DimFields {
    pub fn new(tool: Tool, pts: &[DVec2], cursor: DVec2) -> Option<Self> {
        let names = names(tool, pts);
        if names.is_empty() {
            return None;
        }
        let fields = names
            .iter()
            .zip(live(tool, pts, cursor))
            .map(|(&name, live)| DimField { name, live, text: None, locked: false, value: None })
            .collect();
        Some(Self { pts: pts.to_vec(), edge: None, floor: radius_floor(tool, pts), fields, focus: 0, problem: None })
    }

    pub fn track(&mut self, tool: Tool, cursor: DVec2) {
        for (f, v) in self.fields.iter_mut().zip(live(tool, &self.pts, cursor)) {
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

    /// Whether a count of sides is typed that no polygon can have.
    pub fn sides_refused(&self) -> bool {
        let typed = |f: &DimField| f.text.as_ref().is_some_and(|t| !t.trim().is_empty());
        self.fields.iter().any(|f| f.name == Name::Sides && typed(f) && f.value.is_none())
    }

    pub fn touched(&self) -> bool {
        self.fields.iter().any(|f| f.locked)
    }

    fn read(f: &mut DimField, length_unit: f64, floor: f64) -> Result<(), String> {
        let Some(text) = &f.text else { return Ok(()) };
        let bare = if f.name.kind() == Kind::Length { length_unit } else { 1. };
        let v = crate::inspector::parse::parse_in(f.name.kind(), text, bare);
        f.value = v.as_ref().ok().copied().filter(|v| v.is_finite() && (f.name == Name::Angle || *v > 0.));
        let count = |v: &f64| v.fract() == 0. && (f64::from(*SIDES.start())..=f64::from(*SIDES.end())).contains(v);
        let sides = f.name == Name::Sides;
        if sides {
            f.value = f.value.filter(count);
        }
        let short = f.name == Name::Radius && f.value.is_some_and(|v| v < floor - 1e-9);
        if short {
            f.value = None;
        }
        match &v {
            Err(e) => Err(e.clone()),
            Ok(_) if sides && f.value.is_none() => Err(sides_range()),
            Ok(_) if short => {
                let min = crate::prefs::units::display_round(floor / length_unit) + 0.;
                let min = crate::i18n::show_stored(&min.to_string(), crate::i18n::decimal_mark());
                Err(crate::i18n::tr!("sketch.dim.radiusShort", min = min))
            }
            Ok(n) if f.value.is_none() => {
                let value = crate::prefs::units::display_round(n / length_unit) + 0.;
                Err(crate::i18n::tr!("sketch.problem.notSize", value = value))
            }
            Ok(_) => Ok(()),
        }
    }

    /// A key typed into the focused field, `length_unit` the mm a bare length number means.
    pub fn key(&mut self, key: &str, ch: Option<&str>, back: bool, length_unit: f64) -> Step {
        let n = self.fields.len();
        let touched = self.touched();
        let floor = self.floor;
        let f = &mut self.fields[self.focus];
        match key {
            "enter" if touched => {
                for f in &mut self.fields {
                    if let Err(e) = Self::read(f, length_unit, floor) {
                        self.problem = Some(e);
                        return Step::Kept;
                    }
                }
                return Step::Commit;
            }
            "tab" => {
                f.locked |= f.text.is_some() || !f.live.is_nan();
                self.problem = Self::read(f, length_unit, floor).err();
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
        let read = Self::read(f, length_unit, floor);
        // More digits can still make a small count fit, a count past the end never will.
        let over = f.name == Name::Sides
            && crate::inspector::parse::parse_in(Kind::Count, f.text.as_deref().unwrap_or_default(), 1.)
                .is_ok_and(|v| v > f64::from(*SIDES.end()));
        self.problem = read.err().filter(|_| over);
        Step::Kept
    }
}
