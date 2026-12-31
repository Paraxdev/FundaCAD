//! The open drawing: what the person does to it, and what that asks of the host.

use serde_json::{json, Value};

use crate::compose::{compose, scale_text, Composed, Words};
use crate::dims::{self, holds, Found, Holds};
use crate::flat::{self, P};
use crate::font::Font;
use crate::layout::{Placed, Seen};
use crate::model::{read, Anchor, Book, Dim, Drawing, Hold, Projection, Side, Standard, Unit, What, VERSION};
use crate::{dxf, paper, pdf, sides, svg};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Arrange,
    Measure,
}

/// What the host has to do next.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Outline(String),
    /// Keep the book in the document, one undo step named by the key.
    Store(&'static str),
    Export(Kind),
    Close,
    Tell(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pdf,
    Svg,
    Dxf,
}

impl Kind {
    pub fn ending(self) -> &'static str {
        match self {
            Kind::Pdf => "pdf",
            Kind::Svg => "svg",
            Kind::Dxf => "dxf",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Grab {
    View(Side, P),
    Dim(u32),
}

#[derive(Default)]
pub struct Desk {
    pub book: Book,
    pub at: usize,
    /// The form of a drawing yet to be made.
    pub new: Option<Drawing>,
    pub mode: Mode,
    pub picked: Option<u32>,
    /// The first end of a dimension being set, in its view.
    pub first: Option<(Side, Anchor)>,
    pub hover: Option<(Side, Anchor)>,
    pub lost: Vec<u32>,
    pub seen: Seen,
    /// The request the outline on screen came with.
    pub shown: Option<u64>,
    /// The request still out, and the sides it asks for.
    pub waiting: Option<(u64, Vec<Side>)>,
    pub trouble: Option<String>,
    holds: Vec<Holds>,
    live: Vec<Dim>,
    grab: Option<Grab>,
}

fn point(v: &Value, key: &str) -> Option<P> {
    let a = v.get(key)?.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
}

fn parsed(s: &str) -> Option<[u32; 2]> {
    let (a, b) = s.split_once(':')?;
    Some([a.parse().ok()?, b.parse().ok()?])
}

impl Desk {
    pub fn drawing(&self) -> Option<&Drawing> {
        self.book.sheets.get(self.at)
    }

    fn open_mut(&mut self) -> Option<&mut Drawing> {
        self.book.sheets.get_mut(self.at)
    }

    /// Starts on a document, which may be another one than the last time. False when it has no drawings.
    pub fn open(&mut self, data: Option<&str>) -> Result<bool, String> {
        self.new = None;
        self.forget();
        self.load(data)
    }

    /// Takes what the document holds, false when it has no drawings.
    pub fn load(&mut self, data: Option<&str>) -> Result<bool, String> {
        let book = read(data)?.unwrap_or_default();
        self.at = self.at.min(book.sheets.len().saturating_sub(1));
        self.book = book;
        self.settle();
        Ok(!self.book.sheets.is_empty())
    }

    pub fn stored(&self) -> Option<String> {
        if self.book.sheets.is_empty() {
            return None;
        }
        serde_json::to_string(&Book { version: VERSION, sheets: self.book.sheets.clone() }).ok()
    }

    /// Finds the ends of the dimensions on the model as it is now.
    fn settle(&mut self) {
        (self.live, self.lost) = (Vec::new(), Vec::new());
        let Some(d) = self.book.sheets.get(self.at) else { return };
        self.holds = self.seen.flats.iter().map(|f| holds(f, d.hidden)).collect();
        for m in &d.dims {
            let Some(i) = self.seen.index(m.view) else { continue };
            match self.holds[i].follow(m, self.seen.flats[i].bounds) {
                Some(m) => self.live.push(m),
                None => self.lost.push(m.id),
            }
        }
        self.picked = self.picked.filter(|p| self.live.iter().any(|d| d.id == *p));
    }

    /// Writes the dimensions back where they stand now, so the next change of the model is followed from here.
    fn keep(&mut self) {
        let live = std::mem::take(&mut self.live);
        if let Some(d) = self.book.sheets.get_mut(self.at) {
            for m in &mut d.dims {
                if let Some(now) = live.iter().find(|l| l.id == m.id) {
                    m.clone_from(now);
                }
            }
        }
        self.live = live;
    }

    pub fn request(&self) -> Option<Ask> {
        let d = self.drawing()?;
        let sides: Vec<Side> = d.views.iter().map(|v| v.side).collect();
        (!sides.is_empty()).then(|| Ask::Outline(sides::request(d.front, &sides, true).to_string()))
    }

    /// Notes the request the host gave an id.
    pub fn asked(&mut self, id: u64) {
        let sides = self.drawing().map(|d| d.views.iter().map(|v| v.side).collect()).unwrap_or_default();
        self.waiting = Some((id, sides));
    }

    /// The engine's answer. False when a newer request is out.
    pub fn answered(&mut self, id: u64, ok: bool, body: &str) -> bool {
        let Some((_, sides)) = self.waiting.take_if(|w| w.0 == id) else { return false };
        match if ok { flat::views(body) } else { Err(body.to_owned()) } {
            Ok(flats) => {
                self.trouble = None;
                self.seen = Seen { sides, flats };
                self.shown = Some(id);
            }
            Err(why) => self.trouble = Some(why),
        }
        self.settle();
        true
    }

    /// Whether the outline holds nothing to draw.
    pub fn empty(&self) -> bool {
        self.shown.is_some() && self.seen.flats.iter().all(|f| f.visible.is_empty())
    }

    pub fn composed(&self, words: Words) -> Option<Composed> {
        let d = self.drawing()?;
        Some(compose(d, &self.seen, &self.live, [self.at + 1, self.book.sheets.len()], words))
    }

    fn placed(&self) -> Vec<Placed> {
        self.drawing().map(|d| crate::layout::layout(d, &self.seen).views).unwrap_or_default()
    }

    fn view(&self, side: Side) -> Option<Placed> {
        self.placed().into_iter().find(|p| p.side == side)
    }

    fn add(&mut self, new: Vec<Dim>) -> Vec<Ask> {
        self.first = None;
        self.hover = None;
        let Some(last) = new.last().map(|d| d.id) else { return Vec::new() };
        self.keep();
        if let Some(d) = self.open_mut() {
            d.dims.extend(new.iter().cloned());
        }
        self.live.extend(new);
        self.picked = Some(last);
        vec![Ask::Store("step.dimension")]
    }

    fn next(&self) -> u32 {
        self.drawing().map_or(1, Drawing::next_dim)
    }

    pub fn measure(&mut self, side: Side, at: P, reach: f64) -> Vec<Ask> {
        let Some(placed) = self.view(side) else { return Vec::new() };
        if side == Side::Iso {
            return vec![Ask::Tell("hint.pictorial")];
        }
        let i = placed.view;
        let flat = &self.seen.flats[i];
        let p = placed.to_model(flat, at);
        let found = self.holds[i].find(p, reach / placed.ratio());
        let first = self.first.clone().filter(|(s, _)| *s == side).map(|(_, a)| a);
        let id = self.next();
        let new = match (found, first) {
            (Some(Found::Point(b)), Some(a)) => dims::new_length(id, a, b, &placed, flat),
            (Some(Found::Round(r)), Some(a)) => {
                dims::new_length(id, a, Anchor { hold: Hold::Center, at: r.at }, &placed, flat)
            }
            (Some(Found::Point(a)), None) => {
                self.first = Some((side, a));
                self.picked = None;
                return Vec::new();
            }
            (Some(Found::Round(r)), None) => Some(dims::new_round(id, r, &placed, flat)),
            (Some(Found::Line(a, b)), None) => {
                let end = |at| Anchor { hold: Hold::End, at };
                dims::new_length(id, end(a), end(b), &placed, flat)
            }
            (None | Some(Found::Line(..)), _) => None,
        };
        match new {
            Some(d) => {
                self.grab = Some(Grab::Dim(id));
                self.add(vec![d])
            }
            None => {
                self.first = None;
                self.picked = None;
                Vec::new()
            }
        }
    }

    pub fn overall(&mut self) -> Vec<Ask> {
        let Some(d) = self.drawing() else { return Vec::new() };
        let mut placed: Vec<Placed> = self.placed().into_iter().filter(|p| p.side != Side::Iso).collect();
        // The front view shows the width and the height, one more view the depth.
        placed.sort_by_key(|p| match p.side {
            Side::Front => 0,
            Side::Back => 1,
            Side::Left | Side::Right => 2,
            _ => 3,
        });
        let Some(main) = placed.first() else { return Vec::new() };
        let facing = matches!(main.side, Side::Front | Side::Back);
        let mut new = dims::overall(d, &self.holds[main.view], main, &self.seen.flats[main.view], false);
        if let Some(p) = placed.iter().skip(1).find(|p| facing && !matches!(p.side, Side::Front | Side::Back)) {
            let from = new.len() as u32;
            let depth = dims::overall(d, &self.holds[p.view], p, &self.seen.flats[p.view], true);
            new.extend(depth.into_iter().map(|d| Dim { id: d.id + from, ..d }));
        }
        if new.is_empty() {
            return vec![Ask::Tell("hint.overallThere")];
        }
        let asks = self.add(new);
        self.picked = None;
        asks
    }

    pub fn remove(&mut self, ids: &[u32]) -> Vec<Ask> {
        self.keep();
        let Some(d) = self.open_mut() else { return Vec::new() };
        d.dims.retain(|m| !ids.contains(&m.id));
        self.picked = None;
        self.settle();
        vec![Ask::Store("step.dimensionDelete")]
    }

    /// An event of the page. The second value says whether it has to be drawn again.
    pub fn sheet(&mut self, action: &str, v: &Value) -> (Vec<Ask>, bool) {
        let area = v.get("area").and_then(Value::as_str).unwrap_or_default();
        let on_view = area.strip_prefix("view-").and_then(Side::from_key);
        let on_dim = area.strip_prefix("dim-").and_then(|n| n.parse::<u32>().ok());
        let at = point(v, "at").unwrap_or_default();
        let reach = v.get("reach").and_then(Value::as_f64).unwrap_or(2.0);
        match action {
            "press" => {
                self.grab = None;
                // The first end is set, so a dimension in the way of the second is not what is meant.
                if let (Some(id), None) = (on_dim, &self.first) {
                    self.picked = Some(id);
                    self.grab = Some(Grab::Dim(id));
                    return (Vec::new(), true);
                }
                let under = || self.placed().iter().find(|p| p.rect.grown(reach).holds(&spot(at))).map(|p| p.side);
                match (self.mode, on_view.or_else(under)) {
                    (Mode::Measure, Some(side)) => return (self.measure(side, at, reach), true),
                    (Mode::Arrange, Some(side)) => {
                        let shift = self.drawing().and_then(|d| d.views.iter().find(|v| v.side == side));
                        self.grab = shift.map(|v| Grab::View(side, v.shift));
                    }
                    _ => self.first = None,
                }
                self.picked = None;
                (Vec::new(), true)
            }
            "drag" | "drop" => {
                let done = action == "drop";
                let asks = self.dragged(at, point(v, "by").unwrap_or_default(), done);
                if done {
                    self.grab = None;
                }
                (asks, true)
            }
            "move" => {
                let hover = if self.mode == Mode::Measure { self.under(at, reach) } else { None };
                let new = hover != self.hover;
                self.hover = hover;
                (Vec::new(), new)
            }
            "key" => match v.get("key").and_then(Value::as_str) {
                Some("delete") => match self.picked {
                    Some(id) => (self.remove(&[id]), true),
                    None => (Vec::new(), false),
                },
                _ if self.first.take().is_some() || self.picked.take().is_some() => (Vec::new(), true),
                _ if self.mode == Mode::Measure => {
                    self.mode = Mode::Arrange;
                    self.hover = None;
                    (Vec::new(), true)
                }
                _ => (vec![Ask::Close], true),
            },
            _ => (Vec::new(), false),
        }
    }

    /// The point a press here would take.
    fn under(&self, at: P, reach: f64) -> Option<(Side, Anchor)> {
        let placed = self.placed();
        let p = placed.iter().find(|p| p.side != Side::Iso && p.rect.grown(reach).holds(&spot(at)))?;
        let to = p.to_model(&self.seen.flats[p.view], at);
        match self.holds[p.view].find(to, reach / p.ratio())? {
            Found::Point(a) => Some((p.side, a)),
            _ => None,
        }
    }

    fn dragged(&mut self, at: P, by: P, done: bool) -> Vec<Ask> {
        match self.grab.clone() {
            Some(Grab::Dim(id)) => {
                let Some(i) = self.live.iter().position(|d| d.id == id) else { return Vec::new() };
                let Some(p) = self.view(self.live[i].view) else { return Vec::new() };
                dims::put(&mut self.live[i], at, &p, &self.seen.flats[p.view]);
                if done {
                    self.keep();
                    return vec![Ask::Store("step.dimensionMove")];
                }
            }
            Some(Grab::View(side, was)) => {
                // A view stays in line with the front view it belongs to.
                let by = match side {
                    Side::Front | Side::Iso => by,
                    Side::Top | Side::Bottom => [0.0, by[1]],
                    Side::Left | Side::Right | Side::Back => [by[0], 0.0],
                };
                let view = self.open_mut().and_then(|d| d.views.iter_mut().find(|v| v.side == side));
                if let Some(v) = view {
                    v.shift = [was[0] + by[0], was[1] + by[1]];
                }
                if done {
                    return vec![Ask::Store("step.viewMove")];
                }
            }
            None => {}
        }
        Vec::new()
    }

    /// A control of the panel.
    pub fn panel(&mut self, node: &str, action: &str, v: &Value) -> Vec<Ask> {
        if self.new.is_some() {
            return self.form(node, action, v);
        }
        if action == "press" {
            return match node {
                "overall" => self.overall(),
                "dimDelete" => self.picked.map(|id| self.remove(&[id])).unwrap_or_default(),
                "lostDelete" => {
                    let lost = self.lost.clone();
                    self.remove(&lost)
                }
                "arrangeReset" => {
                    if let Some(d) = self.open_mut() {
                        d.views.iter_mut().for_each(|v| v.shift = [0.0; 2]);
                    }
                    vec![Ask::Store("step.viewMove")]
                }
                "pdf" => vec![Ask::Export(Kind::Pdf)],
                "svg" => vec![Ask::Export(Kind::Svg)],
                "dxf" => vec![Ask::Export(Kind::Dxf)],
                "sheetNew" => {
                    let like = self.drawing().cloned().unwrap_or_default();
                    self.new = Some(Drawing { dims: Vec::new(), title: Default::default(), ..like });
                    Vec::new()
                }
                "sheetDelete" => {
                    if self.at < self.book.sheets.len() {
                        self.book.sheets.remove(self.at);
                    }
                    self.at = self.at.saturating_sub(1);
                    self.forget();
                    let mut asks = vec![Ask::Store("step.delete")];
                    asks.push(self.request().unwrap_or(Ask::Close));
                    asks
                }
                _ => Vec::new(),
            };
        }
        if action != "change" {
            return Vec::new();
        }
        if node == "mode" {
            self.mode = if v == "measure" { Mode::Measure } else { Mode::Arrange };
            (self.first, self.hover, self.picked) = (None, None, None);
            return Vec::new();
        }
        if node == "sheet" {
            let Some(i) = v.as_u64().map(|i| i as usize).filter(|i| *i < self.book.sheets.len()) else {
                return Vec::new();
            };
            self.at = i;
            self.forget();
            return self.request().into_iter().collect();
        }
        self.keep();
        let Some(d) = self.open_mut() else { return Vec::new() };
        let was = d.clone();
        change(d, node, v);
        if *d == was {
            return Vec::new();
        }
        let front = d.front != was.front;
        if front {
            d.dims.clear();
        }
        let more = d.views.iter().any(|v| !was.has(v.side));
        self.settle();
        let mut asks = vec![Ask::Store("step.change")];
        if front || more {
            asks.extend(self.request());
        }
        asks
    }

    /// Why no file can be written yet, a key: the page has to show the model as it is now.
    pub fn unready(&self) -> Option<&'static str> {
        if self.trouble.is_some() {
            return Some("hint.trouble");
        }
        (self.shown.is_none() || self.waiting.is_some()).then_some("hint.drawing")
    }

    /// Drops what belongs to the sheet shown before.
    pub fn forget(&mut self) {
        (self.first, self.hover, self.picked, self.grab, self.mode) = (None, None, None, None, Mode::Arrange);
        (self.seen, self.shown, self.waiting, self.trouble) = (Seen::default(), None, None, None);
        self.settle();
    }

    fn form(&mut self, node: &str, action: &str, v: &Value) -> Vec<Ask> {
        match (node, action) {
            ("create", "press") => {
                let Some(d) = self.new.take() else { return Vec::new() };
                self.book.sheets.push(d);
                self.at = self.book.sheets.len() - 1;
                self.forget();
                let mut asks = vec![Ask::Store("step.create")];
                asks.extend(self.request());
                asks
            }
            ("cancel", "press") => {
                self.new = None;
                if self.book.sheets.is_empty() {
                    vec![Ask::Close]
                } else {
                    Vec::new()
                }
            }
            ("standard", "change") => {
                let s = if v == "ansi" { Standard::Ansi } else { Standard::Iso };
                let front = self.new.as_ref().map_or(Side::Front, |d| d.front);
                self.new = Some(Drawing { front, ..Drawing::new(s) });
                Vec::new()
            }
            (_, "change") => {
                if let Some(d) = &mut self.new {
                    change(d, node, v);
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    pub fn export(&self, kind: Kind, font: &[u8], locale: &str, words: Words) -> Result<(String, Vec<u8>), String> {
        let d = self.drawing().ok_or("no drawing is open")?;
        let c = self.composed(words).ok_or("no drawing is open")?;
        let marks = c.flat_marks(&self.seen.flats);
        let name = if d.title.title.trim().is_empty() { words("file.name") } else { d.title.title.trim().to_owned() };
        let bytes = match kind {
            Kind::Pdf => pdf::write(c.size, &marks, &Font::read(font)?, &name, locale),
            Kind::Svg => svg::write(c.size, &marks, font, &name),
            Kind::Dxf => dxf::write(c.size, &marks),
        };
        Ok((format!("{}.{}", file_stem(&name), kind.ending()), bytes))
    }

    pub fn live(&self) -> &[Dim] {
        &self.live
    }

    /// Where the first end and the point under the pointer stand on the page.
    pub fn marked(&self) -> [Option<P>; 2] {
        let placed = self.placed();
        [&self.first, &self.hover].map(|m| {
            let (side, a) = m.as_ref()?;
            let p = placed.iter().find(|p| p.side == *side)?;
            Some(p.to_page(&self.seen.flats[p.view], a.at))
        })
    }
}

/// `title` as the host takes it for a file name: short, nothing a system reads as a path, a hidden file or a device.
fn file_stem(title: &str) -> String {
    const MOST: usize = 120;
    let mut s: String =
        title.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    s.truncate((0..=MOST).rev().find(|i| s.is_char_boundary(*i)).unwrap_or(0));
    let s = s.trim_end_matches(['.', ' ']);
    let first = s.split('.').next().unwrap_or_default().trim().to_ascii_lowercase();
    let numbered = first.strip_prefix("com").or(first.strip_prefix("lpt"));
    let device = matches!(first.as_str(), "" | "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        || numbered.is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    if device {
        format!("_{s}")
    } else {
        s.to_owned()
    }
}

fn spot(p: P) -> paper::Rect {
    paper::Rect([p[0], p[1], p[0], p[1]])
}

fn change(d: &mut Drawing, node: &str, v: &Value) {
    let s = v.as_str().unwrap_or_default();
    let on = v.as_bool().unwrap_or(false);
    match node {
        "paper" if paper::sizes(d.standard).iter().any(|p| p.0 == s) => d.paper = s.to_owned(),
        "upright" => d.upright = s == "upright",
        "projection" => {
            let p = if s == "third" { Projection::Third } else { Projection::First };
            if d.projection != p {
                d.projection = p;
                d.views.iter_mut().for_each(|v| v.shift = [0.0; 2]);
            }
        }
        "front" => d.front = Side::from_key(s).filter(|s| *s != Side::Iso).unwrap_or(d.front),
        "scale" => d.scale = parsed(s).filter(|s| s[0] > 0 && s[1] > 0),
        "unit" => {
            let unit = if s == "in" { Unit::In } else { Unit::Mm };
            if d.unit != unit {
                d.unit = unit;
                d.precision = if unit == Unit::In { 3 } else { 2 };
            }
        }
        "precision" => d.precision = v.as_u64().unwrap_or(2).min(4) as u8,
        "comma" => d.comma = s == "comma",
        "hidden" => d.hidden = on,
        "centers" => d.centers = on,
        "title" => d.title.title = s.to_owned(),
        "number" => d.title.number = s.to_owned(),
        "material" => d.title.material = s.to_owned(),
        "tolerance" => d.title.tolerance = s.to_owned(),
        "drawn" => d.title.drawn = s.to_owned(),
        "checked" => d.title.checked = s.to_owned(),
        "date" => d.title.date = s.to_owned(),
        "revision" => d.title.revision = s.to_owned(),
        _ => {
            if let Some(side) = node.strip_prefix("view-").and_then(Side::from_key) {
                // The last view stays, a sheet without one shows nothing to press.
                if d.has(side) != on && (on || d.views.len() > 1) {
                    d.toggle(side);
                }
            }
        }
    }
}

pub fn scale_value(d: &Drawing) -> Value {
    json!(d.scale.map_or("auto".to_owned(), scale_text))
}

/// Whether the dimension measures a round shape, for the panel's words.
pub fn is_round(d: &Dim) -> bool {
    matches!(d.what, What::Round { .. })
}
