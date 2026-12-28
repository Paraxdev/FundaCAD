//! The panel and the page as the trees the host draws.

use serde_json::{json, Value};

use crate::compose::{scale_text, Words};
use crate::desk::{scale_value, Desk, Mode};
use crate::flat::P;
use crate::model::{Drawing, Projection, Side, Standard, Unit};
use crate::page::{Anchor, Layer, Mark, Part, Pen};
use crate::paper;

fn choice(id: &str, options: Vec<(Value, String)>, value: Value, style: &str) -> Value {
    let options: Vec<Value> = options.into_iter().map(|(v, l)| json!({"value": v, "label": l})).collect();
    json!({"type": "choice", "id": id, "field": id, "label": format!("field.{id}"), "options": options, "value": value, "style": style})
}

fn keyed(pairs: &[(&str, &str)]) -> Vec<(Value, String)> {
    pairs.iter().map(|(v, l)| (json!(v), (*l).to_owned())).collect()
}

fn toggle(id: &str, on: bool) -> Value {
    json!({"type": "toggle", "id": id, "field": id, "label": format!("field.{id}"), "value": on})
}

fn entry(id: &str, value: &str) -> Value {
    json!({"type": "text", "id": id, "field": id, "label": format!("title.{id}"), "value": value})
}

fn button(id: &str, style: &str) -> Value {
    json!({"type": "button", "id": id, "label": format!("action.{id}"), "style": style})
}

fn section(id: &str, collapsed: bool, children: Vec<Value>) -> Value {
    json!({"type": "section", "id": format!("s-{id}"), "title": format!("section.{id}"), "collapsed": collapsed, "children": children})
}

fn help(id: &str, text: &str, tone: &str) -> Value {
    json!({"type": "help", "id": id, "text": text, "tone": tone})
}

fn papers(d: &Drawing) -> Value {
    let all = paper::sizes(d.standard).iter().map(|s| (json!(s.0), s.0.to_owned())).collect();
    choice("paper", all, json!(d.paper), "segmented")
}

fn upright(d: &Drawing) -> Value {
    let o = keyed(&[("across", "value.across"), ("upright", "value.upright")]);
    choice("upright", o, json!(if d.upright { "upright" } else { "across" }), "segmented")
}

fn front(d: &Drawing) -> Value {
    let sides = [Side::Front, Side::Back, Side::Left, Side::Right, Side::Top, Side::Bottom];
    let o = sides.iter().map(|s| (json!(s.key()), format!("side.{}", s.key()))).collect();
    choice("front", o, json!(d.front.key()), "dropdown")
}

pub fn panel(desk: &Desk) -> Value {
    let children = match (&desk.new, desk.drawing()) {
        (Some(d), _) => form(d),
        (None, Some(d)) => settings(desk, d),
        (None, None) => Vec::new(),
    };
    json!({"type": "column", "id": "root", "label": "panel.title", "children": children})
}

fn form(d: &Drawing) -> Vec<Value> {
    let standard = keyed(&[("iso", "value.iso"), ("ansi", "value.ansi")]);
    let now = if d.standard == Standard::Ansi { "ansi" } else { "iso" };
    vec![
        choice("standard", standard, json!(now), "segmented"),
        papers(d),
        upright(d),
        front(d),
        json!({"type": "row", "id": "form-end", "children": [button("cancel", "secondary"), button("create", "primary")]}),
    ]
}

fn settings(desk: &Desk, d: &Drawing) -> Vec<Value> {
    let mut out = Vec::new();
    if desk.book.sheets.len() > 1 {
        let name = |(i, s): (usize, &Drawing)| {
            let t = s.title.title.trim();
            (json!(i), if t.is_empty() { (i + 1).to_string() } else { format!("{} {t}", i + 1) })
        };
        out.push(choice("sheet", desk.book.sheets.iter().enumerate().map(name).collect(), json!(desk.at), "dropdown"));
    }
    let measuring = desk.mode == Mode::Measure;
    let modes = keyed(&[("arrange", "value.arrange"), ("measure", "value.measure")]);
    out.push(choice("mode", modes, json!(if measuring { "measure" } else { "arrange" }), "segmented"));
    if let Some(why) = &desk.trouble {
        out.push(help("trouble", "hint.trouble", "error"));
        out.push(help("why", why, "dim"));
    } else if desk.shown.is_none() {
        out.push(help("wait", "hint.drawing", "dim"));
    } else if desk.empty() {
        out.push(help("empty", "hint.empty", "warn"));
    } else {
        let hint = match (measuring, &desk.first) {
            (false, _) => "hint.arrange",
            (true, None) => "hint.measure",
            (true, Some(_)) => "hint.second",
        };
        out.push(help("hint", hint, "dim"));
    }
    let mut tools = vec![button("overall", "secondary")];
    if desk.picked.is_some() {
        tools.push(button("dimDelete", "danger"));
    }
    out.push(json!({"type": "row", "id": "tools", "children": tools}));
    if !desk.lost.is_empty() {
        let args = json!({"count": desk.lost.len().to_string()});
        out.push(json!({"type": "help", "id": "lost", "text": "hint.lost", "tone": "warn", "labelArgs": args}));
        out.push(button("lostDelete", "secondary"));
    }

    let mut views: Vec<Value> = Side::ALL
        .iter()
        .map(|s| {
            let id = format!("view-{}", s.key());
            json!({"type": "toggle", "id": id, "field": id, "label": format!("side.{}", s.key()), "value": d.has(*s)})
        })
        .collect();
    let projection = keyed(&[("first", "value.first"), ("third", "value.third")]);
    let now = if d.projection == Projection::Third { "third" } else { "first" };
    views.extend([
        toggle("hidden", d.hidden),
        toggle("centers", d.centers),
        choice("projection", projection, json!(now), "segmented"),
        front(d),
    ]);
    if d.views.iter().any(|v| v.shift != [0.0; 2]) {
        views.push(button("arrangeReset", "secondary"));
    }
    out.push(section("views", false, views));

    let fits = desk.shown.is_none() || crate::layout::layout(d, &desk.seen).fits;
    let mut scales = vec![(json!("auto"), "value.auto".to_owned())];
    scales.extend(paper::scales(d.standard).iter().map(|s| (json!(scale_text(*s)), scale_text(*s))));
    let mut sheet = vec![papers(d), upright(d), choice("scale", scales, scale_value(d), "dropdown")];
    if !fits {
        sheet.push(help("fits", "hint.tooLarge", "warn"));
    }
    let unit = json!(if d.unit == Unit::In { "in" } else { "mm" });
    sheet.push(choice("unit", keyed(&[("mm", "mm"), ("in", "in")]), unit, "segmented"));
    let digits = (0..=4).map(|i| (json!(i), i.to_string())).collect();
    sheet.push(choice("precision", digits, json!(d.precision), "segmented"));
    let comma = json!(if d.comma { "comma" } else { "point" });
    sheet.push(choice("comma", keyed(&[("point", "0.5"), ("comma", "0,5")]), comma, "segmented"));
    out.push(section("sheet", true, sheet));

    let t = &d.title;
    let entries = vec![
        entry("title", &t.title),
        entry("number", &t.number),
        entry("material", &t.material),
        entry("tolerance", &t.tolerance),
        entry("drawn", &t.drawn),
        entry("checked", &t.checked),
        entry("date", &t.date),
        entry("revision", &t.revision),
    ];
    out.push(section("title", true, entries));
    out.push(json!({"type": "row", "id": "files", "children": [button("pdf", "primary"), button("svg", "secondary"), button("dxf", "secondary")]}));
    out.push(json!({"type": "row", "id": "sheets", "children": [button("sheetNew", "secondary"), button("sheetDelete", "danger")]}));
    out
}

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn flat(p: &[P]) -> Vec<f64> {
    p.iter().flatten().map(|v| r3(*v)).collect()
}

fn mark(m: &Mark, shown: Option<u64>, tone: Option<&str>) -> Option<Value> {
    let of = |l: Layer| tone.unwrap_or(if l == Layer::Smooth { "dim" } else { "ink" });
    let mut v = match m {
        Mark::Line { points, close, .. } => json!({"line": flat(points), "close": close}),
        Mark::Arc { c, r, a0, sweep, .. } => json!({"arc": [r3(c[0]), r3(c[1]), r3(*r), r3(*a0), r3(*sweep)]}),
        Mark::Fill { points, layer } => json!({"fill": flat(points), "tone": of(*layer)}),
        Mark::Text { text, at, size, turn, anchor, layer } => {
            let anchor = match anchor {
                Anchor::Start => "start",
                Anchor::Middle => "middle",
                Anchor::End => "end",
            };
            json!({"text": text, "at": flat(&[*at]), "size": r3(*size), "turn": r3(*turn), "anchor": anchor, "tone": of(*layer)})
        }
        Mark::Outline { part, placed, .. } => {
            let part = match part {
                Part::Visible => "visible",
                Part::Smooth => "smooth",
                Part::Hidden => "hidden",
            };
            json!({"outline": shown?, "view": placed.view, "part": part, "scale": placed.ratio()})
        }
    };
    if let Mark::Line { pen, .. } | Mark::Arc { pen, .. } | Mark::Outline { pen, .. } = m {
        v["width"] = json!(pen.width);
        v["tone"] = json!(of(pen.layer));
        if !pen.layer.dash().is_empty() {
            v["dash"] = json!(pen.layer.dash());
        }
    }
    Some(v)
}

/// The host takes 20,000 numbers in one mark.
const MOST_SEGMENTS: usize = 5000;

/// The pen of a line that stands alone between two points.
fn segment(m: &Mark) -> Option<Pen> {
    match m {
        Mark::Line { points, close: false, pen } if points.len() == 2 => Some(*pen),
        _ => None,
    }
}

/// Lines of one pen as one mark, as a plate full of holes has thousands of centre lines.
fn segments(lines: &[Mark]) -> Value {
    let mut v = mark(&lines[0], None, None).unwrap_or_default();
    let ends = lines.iter().flat_map(|m| match m {
        Mark::Line { points, .. } => flat(points),
        _ => Vec::new(),
    });
    v["segments"] = ends.collect();
    if let Some(o) = v.as_object_mut() {
        o.remove("line");
        o.remove("close");
    }
    v
}

/// The page, empty text when no drawing is open.
pub fn sheet(desk: &Desk, words: Words) -> Option<Value> {
    let c = desk.composed(words)?;
    let mut marks: Vec<Value> = Vec::new();
    let mut left = c.marks.as_slice();
    while let Some(m) = left.first() {
        let n =
            left.iter().take(MOST_SEGMENTS).take_while(|o| segment(o).is_some() && segment(o) == segment(m)).count();
        if n > 1 {
            marks.push(segments(&left[..n]));
            left = &left[n..];
            continue;
        }
        left = &left[1..];
        let Some(mut v) = mark(m, desk.shown, None) else { continue };
        if let Mark::Outline { placed, .. } = m {
            let origin = placed.to_page(&desk.seen.flats[placed.view], [0.0; 2]);
            v["at"] = json!(origin);
        }
        marks.push(v);
    }
    let area = |id: String, r: &paper::Rect, picked: bool| {
        let [l, t, ..] = r.0;
        json!({"area": id, "at": [r3(l), r3(t)], "size": [r3(r.w()), r3(r.h())], "picked": picked})
    };
    for p in &c.layout.views {
        marks.push(area(format!("view-{}", p.side.key()), &p.rect.grown(3.0), false));
    }
    for (id, d) in &c.dims {
        let picked = desk.picked == Some(*id);
        marks.extend(d.marks.iter().filter_map(|m| mark(m, None, picked.then_some("accent"))));
        marks.push(area(format!("dim-{id}"), &d.text, picked));
    }
    let [first, hover] = desk.marked();
    if let (Some(a), Some(b)) = (first, hover) {
        marks.push(json!({"line": flat(&[a, b]), "width": 0.25, "tone": "accent", "dash": [1.5, 1.0]}));
    }
    for (p, r) in [(first, 1.0), (hover, 1.4)] {
        if let Some(p) = p {
            marks.push(json!({"arc": [r3(p[0]), r3(p[1]), r, 0, 360], "width": 0.35, "tone": "accent"}));
        }
    }
    Some(
        json!({"type": "sheet", "id": "page", "label": "panel.title", "width": c.size[0], "height": c.size[1], "marks": marks, "track": desk.mode == Mode::Measure}),
    )
}
