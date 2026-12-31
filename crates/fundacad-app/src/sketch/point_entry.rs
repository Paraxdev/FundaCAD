//! The X and Y box a draw tool opens on Enter, a digit, minus, a point or @, as FundaCAD 1's keyDrawFlow.ts and
//! pointEntry.ts: absolute values, @dx,dy relative to the last placed point, and a pair typed into one field. A lone
//! comma is split here only in a language with a decimal point, with a decimal comma a pair takes a semicolon.

use glam::DVec2;

use super::Tool;
use crate::i18n::{self, tr};
use crate::inspector::fields::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    X,
    Y,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Empty,
    NotNumber(String),
    Ambiguous(String),
    TwoAtMost,
    OneHere,
    Semicolon,
    TooFar(Field),
}

impl Problem {
    pub fn text(&self) -> String {
        match self {
            Problem::Empty => i18n::t("sketch.point.typeNumber"),
            Problem::NotNumber(n) => tr!("sketch.point.notNumberText", text = n.as_str()),
            Problem::Ambiguous(n) => tr!(
                "field.problem.ambiguousNumber",
                number = n.as_str(),
                mark = if i18n::decimal_mark() == ',' { "comma" } else { "point" }
            ),
            Problem::TwoAtMost => i18n::t("sketch.point.twoAtMost"),
            Problem::OneHere => i18n::t("sketch.point.oneHere"),
            Problem::Semicolon => i18n::t("sketch.point.semicolon"),
            Problem::TooFar(f) => tr!("sketch.point.tooFar", axis = if *f == Field::X { "X" } else { "Y" }),
        }
    }
}

pub struct Typing<'a> {
    pub x: &'a str,
    pub y: &'a str,
    pub x_typed: bool,
    pub y_typed: bool,
    /// A field left alone is this value in mm, since its text went through the display rounding.
    pub at: DVec2,
}

pub type Read = Result<DVec2, (Field, Problem)>;

// The kernel built a true solid at 1e7 mm and an empty body at 1e8, and tidy moves values past 9e6.
pub const POINT_LIMIT_MM: f64 = 1e6;

pub fn within(v: f64) -> bool {
    v.abs() <= POINT_LIMIT_MM
}

// 1.5 in times 25.4 is 38.099999999999994, and a typed point is meant to stay as typed.
fn tidy(v: f64) -> f64 {
    (v * 1e9).round() / 1e9
}

pub fn opens(tool: Tool) -> bool {
    matches!(tool, Tool::Line | Tool::Rectangle | Tool::Circle | Tool::Ellipse)
}

/// Whether a key opens the box: Enter always, a digit, -, . or @ only while single key shortcuts are on.
pub fn opener(key: &str, ch: Option<&str>, single_keys: bool) -> bool {
    key == "enter" || (single_keys && ch.is_some_and(|c| matches!(c.as_bytes(), [b'0'..=b'9' | b'-' | b'.' | b'@'])))
}

/// @ in an untouched size field turns it into the X and Y box, typing a character is no single key shortcut.
pub fn box_opener(key: &str, ch: Option<&str>, single_keys: bool, in_flight: bool) -> bool {
    opener(key, ch, single_keys) || (in_flight && ch == Some("@"))
}

fn number(text: &str, unit: f64, mark: char) -> Result<f64, Problem> {
    let shown = text.trim();
    if shown.is_empty() {
        return Err(Problem::Empty);
    }
    let t = shown.replace('\u{2212}', "-");
    let t = if mark == ',' {
        i18n::read_typed(&t, mark).map_err(|a| Problem::Ambiguous(a.number))?
    } else {
        lone_comma(&t, shown)?
    };
    crate::inspector::parse::parse_in(Kind::Length, &t, unit).map_err(|_| Problem::NotNumber(shown.to_owned()))
}

/// measure.ts canonicalTyping: a lone comma is a decimal, except before exactly three digits, a thousands mark nobody
/// can be sure of.
fn lone_comma(t: &str, shown: &str) -> Result<String, Problem> {
    let Some((whole, rest)) = t.split_once(',') else { return Ok(t.to_owned()) };
    if rest.contains(',') {
        return Err(Problem::NotNumber(shown.to_owned()));
    }
    if whole.ends_with(|c: char| c.is_ascii_digit()) && rest.chars().take_while(char::is_ascii_digit).count() == 3 {
        return Err(Problem::Ambiguous(shown.to_owned()));
    }
    Ok(format!("{whole}.{rest}"))
}

fn split(body: &str, mark: char) -> Result<Vec<&str>, Problem> {
    if body.contains(';') {
        let parts: Vec<_> = body.split(';').collect();
        return if parts.len() == 2 { Ok(parts) } else { Err(Problem::TwoAtMost) };
    }
    if mark == ',' {
        return Ok(vec![body]);
    }
    match body.matches(',').count() {
        0 => Ok(vec![body]),
        1 => Ok(body.split(',').collect()),
        _ => Err(Problem::Semicolon),
    }
}

fn three_digits_after_comma(t: &str) -> bool {
    t.rsplit_once(',').is_some_and(|(_, tail)| tail.len() == 3 && tail.chars().all(|c| c.is_ascii_digit()))
}

fn read(t: &Typing, units: (f64, f64), from: DVec2, mark: char) -> Read {
    let x_text = t.x_typed.then(|| t.x.trim());
    let y_text = t.y_typed.then(|| t.y.trim());
    let unit = |f: Field| if f == Field::X { units.0 } else { units.1 };
    let at = |f: Field| move |p: Problem| (f, p);
    let rel = |f: Field, text: &str| -> Result<f64, Problem> {
        let parts = split(text, mark)?;
        if parts.len() != 1 {
            return Err(Problem::OneHere);
        }
        number(parts[0], unit(f), mark)
    };
    let abs = |f: Field, text: &str| number(text, unit(f), mark);
    // @dx,dy in X, or in Y while X is untouched: both axes, relative.
    let pair_in = |f: Field, text: &str| -> Option<Read> {
        let parts = match split(&text[1..], mark) {
            Ok(p) => p,
            Err(p) => return Some(Err((f, p))),
        };
        if parts.len() != 2 {
            return None;
        }
        let r = (|| Ok(from + DVec2::new(number(parts[0], units.0, mark)?, number(parts[1], units.1, mark)?)))();
        Some(r.map_err(at(f)))
    };

    if let Some(xt) = x_text.filter(|s| s.starts_with('@')) {
        if let Some(r) = pair_in(Field::X, xt) {
            return r;
        }
        let dx = rel(Field::X, &xt[1..]).map_err(at(Field::X))?;
        return match y_text {
            None => Ok(DVec2::new(from.x + dx, from.y)),
            Some(yt) if yt.starts_with('@') => {
                Ok(DVec2::new(from.x + dx, from.y + rel(Field::Y, &yt[1..]).map_err(at(Field::Y))?))
            }
            Some(yt) => Ok(DVec2::new(from.x + dx, abs(Field::Y, yt).map_err(at(Field::Y))?)),
        };
    }
    if let Some(yt) = y_text.filter(|s| s.starts_with('@')) {
        if x_text.is_none() {
            if let Some(r) = pair_in(Field::Y, yt) {
                return r;
            }
        }
        let dy = rel(Field::Y, &yt[1..]).map_err(at(Field::Y))?;
        let x = match x_text {
            None => from.x,
            Some(xt) => abs(Field::X, xt).map_err(at(Field::X))?,
        };
        return Ok(DVec2::new(x, from.y + dy));
    }
    if let (Some(xt), None) = (x_text, y_text) {
        let pair_wanted = xt.contains(';') || (mark == '.' && xt.contains(',') && !three_digits_after_comma(xt));
        if pair_wanted {
            let parts = split(xt, mark).map_err(at(Field::X))?;
            if parts.len() == 2 {
                let x = abs(Field::X, parts[0]).map_err(at(Field::X))?;
                let y = number(parts[1], units.1, mark).map_err(at(Field::X))?;
                return Ok(DVec2::new(x, y));
            }
        }
    }
    let x = match x_text {
        None => t.at.x,
        Some(xt) => abs(Field::X, xt).map_err(at(Field::X))?,
    };
    let y = match y_text {
        None => t.at.y,
        Some(yt) => abs(Field::Y, yt).map_err(at(Field::Y))?,
    };
    Ok(DVec2::new(x, y))
}

/// The point the box reads, in mm. `units` are the mm per bare number of each field, `from` the last placed point.
pub fn read_point(t: &Typing, units: (f64, f64), from: DVec2, mark: char) -> Read {
    let p = read(t, units, from, mark)?;
    // The field to mark is the one holding the text, as @dx,dy in X can put Y out of reach.
    if !within(p.x) {
        return Err((if !t.x_typed && t.y_typed { Field::Y } else { Field::X }, Problem::TooFar(Field::X)));
    }
    if !within(p.y) {
        return Err((if !t.y_typed && t.x_typed { Field::X } else { Field::Y }, Problem::TooFar(Field::Y)));
    }
    Ok(DVec2::new(tidy(p.x), tidy(p.y)))
}

/// The open box: each field's text, whether it was typed, the focused field and the last refusal.
#[derive(Clone, Debug, PartialEq)]
pub struct PointBox {
    pub x: String,
    pub y: String,
    pub x_typed: bool,
    pub y_typed: bool,
    pub field: Field,
    pub at: DVec2,
    pub problem: Option<String>,
}

pub enum Step {
    Kept,
    Close,
    Place,
}

impl PointBox {
    /// Seeded with the cursor as the fields show it, `x` and `y` already in the person's unit and mark.
    pub fn new(at: DVec2, x: String, y: String) -> Self {
        Self { x, y, x_typed: false, y_typed: false, field: Field::X, at, problem: None }
    }

    fn focused(&mut self) -> (&mut String, &mut bool) {
        match self.field {
            Field::X => (&mut self.x, &mut self.x_typed),
            Field::Y => (&mut self.y, &mut self.y_typed),
        }
    }

    /// Typing into a field nobody touched replaces its seeded text, as a selected input would.
    pub fn type_text(&mut self, s: &str) {
        let (text, typed) = self.focused();
        if !*typed {
            text.clear();
            *typed = true;
        }
        text.push_str(s);
    }

    pub fn key(&mut self, key: &str, ch: Option<&str>) -> Step {
        match key {
            "enter" => return Step::Place,
            "escape" => return Step::Close,
            "tab" => self.field = if self.field == Field::X { Field::Y } else { Field::X },
            "backspace" => {
                let (text, typed) = self.focused();
                if *typed {
                    text.pop();
                } else {
                    text.clear();
                    *typed = true;
                }
            }
            _ => match ch.filter(|c| !c.is_empty() && c.chars().all(|c| !c.is_control())) {
                Some(c) => self.type_text(c),
                None => return Step::Kept,
            },
        }
        self.problem = None;
        Step::Kept
    }

    pub fn read(&self, units: (f64, f64), from: DVec2, mark: char) -> Read {
        let t = Typing { x: &self.x, y: &self.y, x_typed: self.x_typed, y_typed: self.y_typed, at: self.at };
        read_point(&t, units, from, mark)
    }
}

impl super::Editor {
    /// Opens the box on the cursor, the fields showing it in `unit` with the language's `mark`.
    pub fn open_point(&mut self, unit: crate::prefs::units::Unit, mark: char) {
        let at = self.cursor.as_ref().map_or(DVec2::ZERO, |c| c.p);
        let show =
            |mm: f64| i18n::show_stored(&(crate::prefs::units::display_round(unit.length(mm)) + 0.).to_string(), mark);
        self.point_box = Some(PointBox::new(at, show(at.x), show(at.y)));
    }

    /// The point @dx,dy adds to: the shape's first point in flight, else the last placed one, else the origin.
    pub fn point_from(&self) -> DVec2 {
        self.clicks.last().map(|c| c.p).or(self.last_point).unwrap_or(DVec2::ZERO)
    }

    /// A key while the box is open, the undo label when Enter drew a shape.
    pub fn point_key(&mut self, key: &str, ch: Option<&str>, units: (f64, f64), mark: char) -> Option<String> {
        let from = self.point_from();
        let b = self.point_box.as_mut()?;
        match b.key(key, ch) {
            Step::Kept => None,
            Step::Close => {
                self.point_box = None;
                None
            }
            Step::Place => match b.read(units, from, mark) {
                Err((field, problem)) => {
                    b.field = field;
                    b.problem = Some(problem.text());
                    None
                }
                Ok(p) => {
                    self.point_box = None;
                    self.place_typed(p)
                }
            },
        }
    }

    /// A key for the size fields of the shape in flight, None when it is not theirs.
    pub fn dims_key(&mut self, key: &str, ch: Option<&str>, back: bool, length_unit: f64) -> Option<Option<String>> {
        if !self.dims_in.as_ref().is_some_and(|d| d.pts.iter().copied().eq(self.clicks.iter().map(|c| c.p))) {
            self.dims_in = None;
        }
        let step = self.dims_in.as_mut()?.key(key, ch, back, length_unit);
        if let Some(n) = self.sides_field().filter(|f| f.text.is_some()).map(|f| f.value.unwrap_or(f.live)) {
            self.polygon_sides = n as u32;
        }
        let d = self.dims_in.as_mut()?;
        match step {
            super::dim_fields::Step::Pass => None,
            super::dim_fields::Step::Kept => {
                if key == "enter" {
                    self.notice = d.problem.clone();
                }
                Some(None)
            }
            super::dim_fields::Step::Commit => Some(self.dims_end().and_then(|p| self.place_typed(p))),
        }
    }

    /// The size box's tick: the typed size, else the shape as it is drawn. On a chain's last point it ends the chain.
    pub fn size_ok(&mut self, length_unit: f64) -> Option<String> {
        if let Some(done) = self.dims_key("enter", None, false, length_unit) {
            return done;
        }
        let (last, at) = (self.clicks.last()?.p, self.cursor.as_ref()?.p);
        if self.chain_going() && last.distance(at) < super::draw::SMALLEST {
            self.clicks.clear();
            self.dims_in = None;
            return None;
        }
        self.place_shown()
    }

    /// Whether the point in flight is the end of a line drawn before it.
    pub fn chain_going(&self) -> bool {
        self.tool == Tool::Line && self.clicks.first().is_some_and(|c| c.p.distance(self.chain_start) > 1e-3)
    }

    /// Takes the next point where the shape in flight is shown to end, with the snap it is shown on.
    pub fn place_shown(&mut self) -> Option<String> {
        if let Some(p) = self.dims_end() {
            return self.place_typed(p);
        }
        let at = self.cursor.clone()?;
        let p = at.p;
        let r = self.click_at(at, p, super::snap::PIXEL_TOL / self.pick_tol, false);
        self.track_dims();
        r
    }

    /// Places a typed point as a click there, with no snapping to what is near it.
    pub fn place_typed(&mut self, p: DVec2) -> Option<String> {
        let at = super::snap::Snap::free(p);
        self.cursor = Some(at.clone());
        self.exact = true;
        let r = self.click_at(at, p, 1.0, false);
        self.exact = false;
        self.track_dims();
        r
    }
}
