//! The `sheet` node: a page measured in millimetres, its marks read from the plugin's tree and checked before the host
//! draws them in place of the model view.

#[cfg(test)]
mod guest_tests;
#[cfg(test)]
#[path = "sheet_tests.rs"]
mod tests;
#[cfg(test)]
mod window_tests;

pub mod glyphs;
pub mod host;
mod paint;

pub use paint::Outlines;

use serde_json::{Map, Value};

pub const MAX_MARKS: usize = 20_000;
/// The longest side of a page in millimetres.
pub const MAX_SIDE: f64 = 5000.0;
const MAX_NUMBERS: usize = 20_000;
const MAX_DASHES: usize = 8;
/// The shortest dash or gap in millimetres.
const MIN_DASH: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ink,
    Dim,
    Accent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Visible,
    Smooth,
    Hidden,
}

/// Lengths in millimetres of the page, y down from its top left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Pen {
    pub width: f32,
    pub dash: Vec<f32>,
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Line {
        points: Vec<[f32; 2]>,
        close: bool,
        pen: Pen,
    },
    /// Lines that each join two points.
    Segments {
        ends: Vec<[f32; 2]>,
        pen: Pen,
    },
    /// Centre, radius, start angle and sweep in degrees, clockwise as the page is seen.
    Arc {
        arc: [f32; 5],
        pen: Pen,
    },
    Fill {
        points: Vec<[f32; 2]>,
        tone: Tone,
    },
    /// `size` is the height of its capitals, `turn` degrees counterclockwise, `at` a point of its baseline.
    Text {
        text: String,
        at: [f32; 2],
        size: f32,
        turn: f32,
        anchor: Anchor,
        tone: Tone,
    },
    /// One view of a body.outline reply, the model's origin at `at`.
    Outline {
        request: u64,
        view: usize,
        part: Part,
        at: [f32; 2],
        scale: f32,
        pen: Pen,
    },
    /// A rectangle the pointer finds, `picked` while it shows its frame.
    Area {
        id: String,
        at: [f32; 2],
        size: [f32; 2],
        picked: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub width: f32,
    pub height: f32,
    pub marks: Vec<Mark>,
    /// Whether the plugin hears of the pointer's way over the page.
    pub track: bool,
}

struct Row<'a> {
    o: &'a Map<String, Value>,
    at: String,
}

impl Row<'_> {
    fn only(&self, keys: &[&str]) -> Result<(), String> {
        match self.o.keys().find(|k| !keys.contains(&k.as_str())) {
            Some(k) => Err(format!("{} has an unknown key `{k}`", self.at)),
            None => Ok(()),
        }
    }

    fn number(&self, key: &str, fallback: Option<f64>) -> Result<f32, String> {
        let v = match self.o.get(key) {
            None => fallback,
            Some(v) => v.as_f64().filter(|n| n.is_finite() && n.abs() < 1e7),
        };
        v.map(|n| n as f32).ok_or_else(|| format!("{}.{key} is not a number", self.at))
    }

    fn above_zero(&self, key: &str, fallback: Option<f64>) -> Result<f32, String> {
        self.number(key, fallback)?
            .gt(&0.0)
            .then(|| self.number(key, fallback))
            .unwrap_or_else(|| Err(format!("{}.{key} is not above zero", self.at)))
    }

    fn numbers<const N: usize>(&self, key: &str) -> Result<[f32; N], String> {
        <[f32; N]>::try_from(self.list(key, N)?).map_err(|_| format!("{}.{key} does not hold {N} numbers", self.at))
    }

    fn list(&self, key: &str, most: usize) -> Result<Vec<f32>, String> {
        let bad = || format!("{}.{key} is not a list of at most {most} numbers", self.at);
        let a = self.o.get(key).and_then(Value::as_array).filter(|a| a.len() <= most).ok_or_else(bad)?;
        a.iter()
            .map(|v| v.as_f64().filter(|n| n.is_finite() && n.abs() < 1e7).map(|n| n as f32).ok_or_else(bad))
            .collect()
    }

    fn points(&self, key: &str, least: usize) -> Result<Vec<[f32; 2]>, String> {
        let flat = self.list(key, MAX_NUMBERS)?;
        if flat.len() % 2 != 0 || flat.len() / 2 < least {
            return Err(format!("{}.{key} does not hold {least} points or more", self.at));
        }
        Ok(flat.chunks_exact(2).map(|p| [p[0], p[1]]).collect())
    }

    fn flag(&self, key: &str) -> Result<bool, String> {
        match self.o.get(key) {
            None => Ok(false),
            Some(v) => v.as_bool().ok_or_else(|| format!("{}.{key} is not true or false", self.at)),
        }
    }

    fn one_of<T: Copy>(&self, key: &str, table: &[(&str, T)]) -> Result<T, String> {
        let Some(v) = self.o.get(key) else { return Ok(table[0].1) };
        let hit = table.iter().find(|(k, _)| v.as_str() == Some(k)).map(|(_, t)| *t);
        hit.ok_or_else(|| format!("{}.{key} {v} is not known", self.at))
    }

    fn tone(&self) -> Result<Tone, String> {
        self.one_of("tone", &[("ink", Tone::Ink), ("dim", Tone::Dim), ("accent", Tone::Accent)])
    }

    fn pen(&self) -> Result<Pen, String> {
        let dash = if self.o.contains_key("dash") { self.list("dash", MAX_DASHES)? } else { Vec::new() };
        if dash.iter().any(|d| *d < MIN_DASH) {
            return Err(format!("{}.dash holds a length below {MIN_DASH} mm", self.at));
        }
        Ok(Pen { width: self.above_zero("width", Some(0.25))?, dash, tone: self.tone()? })
    }

    fn text(&self, key: &str) -> Result<String, String> {
        let s = self.o.get(key).and_then(Value::as_str).filter(|s| s.len() <= super::ui_tree::MAX_TEXT);
        s.map(str::to_owned).ok_or_else(|| format!("{}.{key} is not a text", self.at))
    }

    fn whole(&self, key: &str) -> Result<u64, String> {
        self.o.get(key).and_then(Value::as_u64).ok_or_else(|| format!("{}.{key} is not a whole number", self.at))
    }
}

/// The kind of a mark is the key that names it: `line`, `segments`, `arc`, `fill`, `text`, `outline` or `area`.
fn mark(v: &Value, at: String) -> Result<Mark, String> {
    let o = v.as_object().ok_or_else(|| format!("{at} is not an object"))?;
    let r = Row { o, at };
    let has = |k: &str| o.contains_key(k);
    if has("line") {
        r.only(&["line", "close", "width", "dash", "tone"])?;
        return Ok(Mark::Line { points: r.points("line", 2)?, close: r.flag("close")?, pen: r.pen()? });
    }
    if has("segments") {
        r.only(&["segments", "width", "dash", "tone"])?;
        let ends = r.points("segments", 2)?;
        if ends.len() % 2 != 0 {
            return Err(format!("{}.segments holds a line with one end", r.at));
        }
        return Ok(Mark::Segments { ends, pen: r.pen()? });
    }
    if has("arc") {
        r.only(&["arc", "width", "dash", "tone"])?;
        return Ok(Mark::Arc { arc: r.numbers("arc")?, pen: r.pen()? });
    }
    if has("fill") {
        r.only(&["fill", "tone"])?;
        return Ok(Mark::Fill { points: r.points("fill", 3)?, tone: r.tone()? });
    }
    if has("text") {
        r.only(&["text", "at", "size", "turn", "anchor", "tone"])?;
        let anchors = [("start", Anchor::Start), ("middle", Anchor::Middle), ("end", Anchor::End)];
        return Ok(Mark::Text {
            text: r.text("text")?,
            at: r.numbers("at")?,
            size: r.above_zero("size", None)?,
            turn: r.number("turn", Some(0.0))?,
            anchor: r.one_of("anchor", &anchors)?,
            tone: r.tone()?,
        });
    }
    if has("outline") {
        r.only(&["outline", "view", "part", "at", "scale", "width", "dash", "tone"])?;
        let parts = [("visible", Part::Visible), ("smooth", Part::Smooth), ("hidden", Part::Hidden)];
        return Ok(Mark::Outline {
            request: r.whole("outline")?,
            view: r.whole("view")? as usize,
            part: r.one_of("part", &parts)?,
            at: r.numbers("at")?,
            scale: r.above_zero("scale", Some(1.0))?,
            pen: r.pen()?,
        });
    }
    if has("area") {
        r.only(&["area", "at", "size", "picked"])?;
        return Ok(Mark::Area {
            id: r.text("area")?,
            at: r.numbers("at")?,
            size: r.numbers("size")?,
            picked: r.flag("picked")?,
        });
    }
    Err(format!("{} is no mark a sheet knows", r.at))
}

pub fn parse(o: &Map<String, Value>, at: &str) -> Result<Sheet, String> {
    let r = Row { o, at: at.to_owned() };
    let side = |k: &str| match r.above_zero(k, None)? {
        s if f64::from(s) <= MAX_SIDE => Ok(s),
        _ => Err(format!("{at}.{k} is longer than {MAX_SIDE} mm")),
    };
    let (width, height) = (side("width")?, side("height")?);
    let marks = match o.get("marks") {
        None => &vec![],
        Some(Value::Array(a)) if a.len() <= MAX_MARKS => a,
        Some(_) => return Err(format!("{at}.marks is not a list of at most {MAX_MARKS}")),
    };
    let marks = marks.iter().enumerate().map(|(i, m)| mark(m, format!("{at}.marks[{i}]"))).collect::<Result<_, _>>()?;
    Ok(Sheet { width, height, marks, track: r.flag("track")? })
}

impl Sheet {
    /// The topmost area under a point of the page.
    pub fn area_at(&self, p: [f32; 2]) -> Option<&str> {
        self.marks.iter().rev().find_map(|m| match m {
            Mark::Area { id, at, size, .. } => {
                let inside = |k: usize| p[k] >= at[k] && p[k] <= at[k] + size[k];
                (inside(0) && inside(1)).then_some(id.as_str())
            }
            _ => None,
        })
    }
}

/// A curve of an outline, in the model's millimetres with y up.
#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Poly(Vec<[f32; 2]>),
    /// Centre, radius, start angle and sweep in radians, counterclockwise.
    Arc([f32; 5]),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flat {
    pub visible: Vec<Curve>,
    pub smooth: Vec<Curve>,
    pub hidden: Vec<Curve>,
}

impl Flat {
    pub fn part(&self, p: Part) -> &[Curve] {
        match p {
            Part::Visible => &self.visible,
            Part::Smooth => &self.smooth,
            Part::Hidden => &self.hidden,
        }
    }
}

fn curve(v: &Value) -> Option<Curve> {
    let a = v.as_array()?;
    let n: Vec<f32> = a.iter().skip(1).filter_map(Value::as_f64).map(|n| n as f32).collect();
    match (a.first()?.as_str()?, n.as_slice()) {
        ("line" | "poly", n) if n.len() >= 4 => Some(Curve::Poly(n.chunks_exact(2).map(|p| [p[0], p[1]]).collect())),
        ("circle", [x, y, r]) => Some(Curve::Arc([*x, *y, *r, 0.0, std::f32::consts::TAU])),
        ("arc", [x, y, r, a0, sweep]) => Some(Curve::Arc([*x, *y, *r, *a0, *sweep])),
        _ => None,
    }
}

/// The views of the engine's bodyOutline answer.
pub fn flats(reply: &Map<String, Value>) -> Vec<Flat> {
    let views = reply.get("views").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let part = |v: &Value, k: &str| {
        v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(curve).collect()).unwrap_or_default()
    };
    views
        .iter()
        .map(|v| Flat { visible: part(v, "visible"), smooth: part(v, "smooth"), hidden: part(v, "hidden") })
        .collect()
}
