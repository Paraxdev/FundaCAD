//! FundaCAD 1's sketch Text tool, sketchMode.ts openTextPanel and textCache.ts: the text entity the form builds, the
//! rectangle a plain click fills, and the key that caches an outline by content.

use glam::DVec2;
use serde_json::{json, Value};

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;

use super::{fresh_id, Editor, Tool};
use fundacad_sketch::Entity;

pub const ALIGNS: [&str; 3] = ["left", "center", "right"];

/// What the form holds, TextToolPanel.vue's TextValues.
#[derive(Debug, Clone, PartialEq)]
pub struct Values {
    pub text: String,
    pub height: f64,
    pub bold: bool,
    pub italic: bool,
    pub align: &'static str,
    pub angle: f64,
    /// 0 means no box.
    pub box_width: f64,
    pub font: Option<String>,
}

impl Default for Values {
    fn default() -> Self {
        Values {
            text: String::new(),
            height: 10.,
            bold: false,
            italic: false,
            align: "left",
            angle: 0.,
            box_width: 0.,
            font: None,
        }
    }
}

impl Values {
    pub fn style(&self) -> &'static str {
        match (self.bold, self.italic) {
            (false, false) => "regular",
            (true, false) => "bold",
            (false, true) => "italic",
            (true, true) => "bolditalic",
        }
    }
}

/// A wrap box, its centre and width along screen-right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextBox {
    pub x: f64,
    pub y: f64,
    pub width: f64,
}

/// Where the open form puts its text and what it starts from.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub id: String,
    pub anchor: DVec2,
    /// The box's width when the text sits in one, so it keeps its box when the form's width is cleared.
    pub boxed: Option<f64>,
    pub construction: bool,
    /// The plane angle of screen-right in degrees, baked into the stored angle so 0 in the form reads level.
    pub phi_deg: f64,
    /// The entity being edited, kept for what the form does not touch.
    pub editing: Option<Value>,
}

impl Placement {
    /// A new text at a click or in a box, with the form's starting values.
    pub fn new(id: String, at: DVec2, rect: Option<TextBox>, construction: bool, phi_deg: f64) -> (Placement, Values) {
        let anchor = rect.map_or(at, |b| DVec2::new(b.x, b.y));
        let values = match rect {
            Some(b) => Values { box_width: b.width, align: "center", ..Values::default() },
            None => Values::default(),
        };
        (Placement { id, anchor, boxed: rect.map(|b| b.width), construction, phi_deg, editing: None }, values)
    }

    /// Reopens a stored text, the form showing its values with the view's angle taken back out.
    pub fn edit(e: &Value, phi_deg: f64) -> Option<(Placement, Values)> {
        if e.get("type").and_then(Value::as_str) != Some("text") {
            return None;
        }
        let id = e.get("id")?.as_str()?.to_string();
        let style = e.get("style").and_then(Value::as_str).unwrap_or("regular");
        let align = e.get("align").and_then(Value::as_str).and_then(|a| ALIGNS.iter().find(|x| **x == a)).copied();
        let box_width = e.get("boxWidth").map(num);
        let values = Values {
            text: e.get("text").and_then(Value::as_str).unwrap_or("").to_string(),
            height: e.get("height").map_or(10., num),
            bold: style.contains("bold"),
            italic: style.contains("italic"),
            align: align.unwrap_or("left"),
            angle: e.get("angle").map_or(0., num) - phi_deg,
            box_width: box_width.unwrap_or(0.),
            font: e.get("font").and_then(Value::as_str).map(str::to_string),
        };
        let anchor = DVec2::new(e.get("x").map_or(0., num), e.get("y").map_or(0., num));
        let construction = e.get("construction").and_then(Value::as_bool).unwrap_or(false);
        let boxed = box_width;
        Some((Placement { id, anchor, boxed, construction, phi_deg, editing: Some(e.clone()) }, values))
    }

    /// The `text` entity the form's values make, openTextPanel's build.
    pub fn build(&self, v: &Values) -> Value {
        let mut e = json!({
            "type": "text",
            "id": self.id,
            "text": v.text,
            "x": self.anchor.x,
            "y": self.anchor.y,
            "height": v.height,
            "style": v.style(),
            "align": if self.boxed.is_some() { "center" } else { v.align },
            "angle": v.angle + self.phi_deg,
        });
        if let Some(f) = v.font.as_ref().filter(|f| !f.is_empty()) {
            e["font"] = json!(f);
        }
        if let Some(w) = Some(v.box_width).filter(|w| *w > 0.).or(self.boxed) {
            e["boxWidth"] = json!(w);
        }
        for k in ["pathRef", "positionOnPath"] {
            if let Some(x) = self.editing.as_ref().and_then(|o| o.get(k)) {
                e[k] = x.clone();
            }
        }
        if self.construction {
            e["construction"] = json!(true);
        }
        e
    }
}

/// A document number, a numeric string, else 0.
fn num(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).unwrap_or(0.)
}

/// The smallest rectangle holding `p`, its width taken along the view's screen-right at plane angle `phi`.
pub fn rect_containing(entities: &[Entity], p: DVec2, phi: f64) -> Option<TextBox> {
    let mut best: Option<(f64, TextBox)> = None;
    for e in entities {
        let Entity::Rectangle { x, y, width, height, .. } = e else { continue };
        if (p.x - x).abs() > width / 2. || (p.y - y).abs() > height / 2. {
            continue;
        }
        let area = width * height;
        if best.is_none_or(|(a, _)| area < a) {
            let w = width * phi.cos().abs() + height * phi.sin().abs();
            best = Some((area, TextBox { x: *x, y: *y, width: w }));
        }
    }
    best.map(|(_, b)| b)
}

/// A drag from `s` to `end` as a box, None when it is no more than 1 mm along or across the view.
pub fn drag_box(s: DVec2, end: DVec2, phi: f64) -> Option<TextBox> {
    let d = end - s;
    let (sin, cos) = phi.sin_cos();
    let w = (d.x * cos + d.y * sin).abs();
    let h = (-d.x * sin + d.y * cos).abs();
    (w > 1. && h > 1.).then(|| {
        let c = (s + end) / 2.;
        TextBox { x: c.x, y: c.y, width: w }
    })
}

/// textCache.ts keyOf: what shapes the outline, its place left out as the outline is asked for at the origin.
pub fn cache_key(e: &Value) -> String {
    let s = |k: &str, d: &str| e.get(k).and_then(Value::as_str).unwrap_or(d).to_string();
    let n = |k: &str| e.get(k).map_or_else(String::new, |v| num(v).to_string());
    json!([
        s("text", ""),
        s("font", ""),
        n("height"),
        s("style", "regular"),
        s("align", "left"),
        n("angle"),
        s("pathRef", ""),
        n("positionOnPath"),
        n("boxWidth"),
    ])
    .to_string()
}

/// The entity as the outline request sends it, at the origin.
pub fn at_origin(e: &Value) -> Value {
    let mut e = e.clone();
    e["x"] = json!(0.);
    e["y"] = json!(0.);
    e
}

/// `tessellateText`'s faces as closed polylines, outers and holes alike.
pub fn outlines(reply: &Value) -> Vec<Vec<DVec2>> {
    let poly = |p: &Value| -> Vec<DVec2> {
        p.as_array()
            .into_iter()
            .flatten()
            .filter_map(|q| Some(DVec2::new(q.get(0)?.as_f64()?, q.get(1)?.as_f64()?)))
            .collect()
    };
    let mut out = Vec::new();
    for f in reply.get("faces").and_then(Value::as_array).into_iter().flatten() {
        out.push(poly(&f["outer"]));
        out.extend(f.get("holes").and_then(Value::as_array).into_iter().flatten().map(poly));
    }
    out.retain(|p| p.len() > 1);
    out
}

/// The anchor of a stored text.
pub fn anchor(e: &Value) -> DVec2 {
    DVec2::new(e.get("x").map_or(0., num), e.get("y").map_or(0., num))
}

/// The font dropdown's choices, the default font as None first, then `fonts`, then the text's own font when the
/// engine no longer lists it, so an edit still shows what the text uses.
pub fn font_menu(now: Option<&str>, fonts: &[String]) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = std::iter::once(None).chain(fonts.iter().cloned().map(Some)).collect();
    if let Some(n) = now.filter(|n| !fonts.iter().any(|f| f == n)) {
        out.push(Some(n.to_string()));
    }
    out
}

/// The typed fields in Tab order: the text, Size, Angle and Box width.
pub const FIELDS: usize = 4;

/// Writes field `n`'s typed `s` into `v`, Err when it does not read as that field's number. An empty number field
/// falls back to its default as FC1's toTextValues does.
pub fn set_field(v: &mut Values, n: usize, s: &str) -> Result<(), ()> {
    if n == 0 {
        v.text = s.to_string();
        return Ok(());
    }
    use crate::prefs::units::{parse_length, Unit};
    let t = s.trim();
    // As FC1's fieldNumber, a written unit is read and a bare number is mm or degrees whatever the display unit.
    let read = |t: &str| match n {
        2 => {
            let a = t.strip_suffix('°').or_else(|| t.strip_suffix("deg")).unwrap_or(t).trim_end();
            a.ends_with(|c: char| c.is_ascii_digit() || c == '.').then(|| parse_length(a, Unit::Mm)).flatten()
        }
        _ => parse_length(t, Unit::Mm),
    };
    let x = match t.is_empty() {
        true => None,
        false => Some(read(t).ok_or(())?),
    };
    match (n, x) {
        (1, None) => v.height = Values::default().height,
        (1, Some(x)) if x > 0. => v.height = x,
        (2, x) => v.angle = x.unwrap_or(0.),
        (3, None) => v.box_width = 0.,
        (3, Some(x)) if x >= 0. => v.box_width = x,
        _ => return Err(()),
    }
    Ok(())
}

/// The outline of each text at the origin, by `cache_key`.
pub type Outlines = std::collections::HashMap<String, Vec<Vec<DVec2>>>;

impl Editor {
    fn text_loops(&self, x: &Value) -> Option<Vec<Vec<DVec2>>> {
        let o = anchor(x);
        let loops = self.texts.get(&cache_key(x))?;
        Some(loops.iter().map(|l| l.iter().map(|q| *q + o).collect()).collect())
    }

    /// The last drawn text whose block, turned as the text is, holds `p` or misses it by at most `tol`.
    pub fn text_at(&self, p: DVec2, tol: f64) -> Option<&Value> {
        self.entities.iter().rev().filter(|x| x["type"] == "text").find(|x| {
            let level = DVec2::from_angle(-num(&x["angle"]).to_radians());
            let pts: Vec<DVec2> = self.text_loops(x).into_iter().flatten().flatten().map(|q| level.rotate(q)).collect();
            let Some(first) = pts.first().copied() else { return false };
            let (lo, hi) = pts.iter().fold((first, first), |(lo, hi), q| (lo.min(*q), hi.max(*q)));
            let p = level.rotate(p);
            p.cmpge(lo - tol).all() && p.cmple(hi + tol).all()
        })
    }

    /// Each text as one line through its closed letter outlines.
    pub(super) fn text_outlines(&self) -> Vec<(String, Vec<DVec2>)> {
        let one = |x: &Value| {
            let pts = self.text_loops(x)?.into_iter().flat_map(|l| l.clone().into_iter().chain(l.first().copied()));
            Some((x["id"].as_str()?.to_string(), pts.collect::<Vec<_>>()))
        };
        self.entities.iter().filter(|x| x["type"] == "text").filter_map(one).filter(|(_, p)| !p.is_empty()).collect()
    }

    /// The letter outlines of the texts in `previews`. The engine has not laid out a turned or scaled one yet, so its
    /// stored outline is turned and scaled along.
    pub fn text_previews(&self) -> Vec<Vec<DVec2>> {
        let mut out = Vec::new();
        for (id, pv) in self.previews().into_iter().filter(|(_, pv)| pv["type"] == "text") {
            let Some(was) = self.shape(&id) else { continue };
            let Some(loops) = self.entities.iter().find(|x| x["id"] == id).and_then(|x| self.text_loops(x)) else {
                continue;
            };
            let height = |x: &Value| x.get("height").map_or(Values::default().height, num);
            let turn = DVec2::from_angle((num(&pv["angle"]) - num(&was["angle"])).to_radians());
            let (from, to, f) = (anchor(&was), anchor(&pv), height(&pv) / height(&was));
            out.extend(loops.iter().map(|l| l.iter().map(|q| to + turn.rotate(*q - from) * f).collect()));
        }
        out
    }

    /// The shape a modify tool takes at `p`. Mirror takes whole shapes, so texts too.
    pub(super) fn modify_hit(&self, p: DVec2, tol: f64) -> Option<String> {
        let text = self.tool == Tool::Mirror && self.mirror.as_ref().is_some_and(|m| !m.picking_line);
        self.nearest(p, tol).or_else(|| self.text_at(p, tol).filter(|_| text)?["id"].as_str().map(str::to_string))
    }

    pub fn text_id(&self) -> String {
        fresh_id("text", &self.taken())
    }

    /// Adds the text, or swaps it in for the one with its id. None for empty text, as FC1's Add stays disabled.
    pub fn text_commit(&mut self, entity: Value) -> Option<String> {
        if entity.get("text").and_then(Value::as_str).is_none_or(|t| t.trim().is_empty()) {
            return None;
        }
        let id = entity.get("id").cloned();
        match self.entities.iter_mut().find(|e| e.get("id") == id.as_ref()) {
            Some(old) => *old = entity,
            None => self.entities.push(entity),
        }
        self.resolve(true);
        Some(crate::i18n::t("tool.text"))
    }
}

/// Failed engine asks, each key held back twice as long after every failure in a row.
#[derive(Debug, Default)]
pub struct Backoff {
    failed: std::collections::HashMap<String, (u32, std::time::Instant)>,
}

impl Backoff {
    const FIRST: std::time::Duration = std::time::Duration::from_millis(500);
    const MOST: std::time::Duration = std::time::Duration::from_secs(30);

    pub fn ready(&self, key: &str, now: std::time::Instant) -> bool {
        self.failed.get(key).is_none_or(|(_, at)| now >= *at)
    }

    /// Records a failure, returns how long until the key may be asked again.
    pub fn fail(&mut self, key: &str, now: std::time::Instant) -> std::time::Duration {
        let n = self.failed.get(key).map_or(0, |(n, _)| *n);
        let wait = (Self::FIRST * 2u32.saturating_pow(n.min(16))).min(Self::MOST);
        self.failed.insert(key.to_string(), (n + 1, now + wait));
        wait
    }

    pub fn ok(&mut self, key: &str) {
        self.failed.remove(key);
    }
}
