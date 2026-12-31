//! The whole sheet as marks: frame, zones, title block, views, centre lines and dimensions.

use std::collections::HashMap;

use crate::dims::{self, Drawn};
use crate::flat::{Flat, P};
use crate::layout::{layout, Layout, Seen};
use crate::model::{Dim, Drawing, Projection, Side, Standard, Unit};
use crate::page::{fitted, line, text, unfolded, Anchor, Layer, Mark, Part, Pen};
use crate::paper::{frame, page, title_block, zones, Rect};

/// How far centre lines reach past what they are the middle of.
const OVERRUN: f64 = 2.5;

pub struct Composed {
    pub size: P,
    pub layout: Layout,
    /// The frame, the title block, the views and their centre lines.
    pub marks: Vec<Mark>,
    pub dims: Vec<(u32, Drawn)>,
}

/// The text of a caption key in the plugin's language.
pub type Words<'a> = &'a dyn Fn(&str) -> String;

/// `live` are the dimensions as they follow the model now.
pub fn compose(d: &Drawing, seen: &Seen, live: &[Dim], sheet: [usize; 2], words: Words) -> Composed {
    let layout = layout(d, seen);
    let mut marks = border(d);
    marks.extend(title(d, &layout, sheet, words));
    let mut done = Vec::new();
    for p in &layout.views {
        let flat = &seen.flats[p.view];
        let mut part = |part, layer| marks.push(Mark::Outline { part, placed: *p, pen: Pen::of(layer) });
        if d.hidden && p.side != Side::Iso {
            part(Part::Hidden, Layer::Hidden);
        }
        if p.side == Side::Iso {
            part(Part::Smooth, Layer::Smooth);
        }
        part(Part::Visible, Layer::Visible);
        if p.side == Side::Iso {
            continue;
        }
        if d.centers {
            marks.extend(center_lines(p, flat));
        }
        done.extend(live.iter().filter(|m| m.view == p.side).map(|m| (m.id, dims::draw(m, p, flat, d))));
    }
    Composed { size: page(d), layout, marks, dims: done }
}

impl Composed {
    /// Everything on the sheet with the outlines laid out, for a file.
    pub fn flat_marks(&self, flats: &[Flat]) -> Vec<Mark> {
        let mut out = Vec::new();
        for m in self.marks.iter().chain(self.dims.iter().flat_map(|(_, d)| &d.marks)) {
            match m {
                Mark::Outline { part, placed, pen } => {
                    if let Some(f) = flats.get(placed.view) {
                        out.extend(unfolded(*part, placed, f, *pen));
                    }
                }
                m => out.push(m.clone()),
            }
        }
        out
    }
}

fn center_lines(p: &crate::layout::Placed, flat: &Flat) -> Vec<Mark> {
    let pen = Pen::of(Layer::Center);
    let near = (flat.size()[0].hypot(flat.size()[1])).max(1e-6) * 1e-4;
    let mut largest: Vec<[f64; 3]> = Vec::new();
    let mut cells: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
    for c in &flat.centers {
        let [x, y] = [c[0], c[1]].map(|v| (v / near).floor() as i64);
        let around = (-1..=1).flat_map(|i| (-1..=1).map(move |j| [x + i, y + j]));
        let same = |o: &usize| (largest[*o][0] - c[0]).hypot(largest[*o][1] - c[1]) < near;
        match around.filter_map(|k| cells.get(&k)).flatten().copied().find(|o| same(o)) {
            Some(o) => largest[o][2] = largest[o][2].max(c[2]),
            None => {
                cells.entry([x, y]).or_default().push(largest.len());
                largest.push(*c);
            }
        }
    }
    let mut out = Vec::new();
    for c in &largest {
        let at = p.to_page(flat, [c[0], c[1]]);
        let reach = c[2] * p.ratio() + OVERRUN;
        // From the middle outward, so that two dashes cross there.
        for d in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
            out.push(line(at, [at[0] + d[0] * reach, at[1] + d[1] * reach], pen));
        }
    }
    for a in &flat.axes {
        let (s, e) = (p.to_page(flat, [a[0], a[1]]), p.to_page(flat, [a[2], a[3]]));
        let l = (e[0] - s[0]).hypot(e[1] - s[1]);
        if l > 1e-6 {
            let u = [(e[0] - s[0]) / l * OVERRUN, (e[1] - s[1]) / l * OVERRUN];
            out.push(line([s[0] - u[0], s[1] - u[1]], [e[0] + u[0], e[1] + u[1]], pen));
        }
    }
    out
}

fn outline(r: Rect, width: f64) -> Mark {
    Mark::Line { points: r.corners().to_vec(), close: true, pen: Pen::wide(Layer::Frame, width) }
}

fn border(d: &Drawing) -> Vec<Mark> {
    const STRIP: f64 = 5.0;
    const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    let f = frame(d);
    let iso = d.standard == Standard::Iso;
    let mut out = vec![outline(f, 0.7), outline(f.grown(STRIP), 0.18)];
    let thin = Pen::of(Layer::Frame);
    let n = zones(d);
    let size = page(d);
    for k in 0..2 {
        let (from, to) = (f.0[k], f.0[k + 2]);
        let step = (to - from) / n[k] as f64;
        for i in 0..n[k] {
            let at = from + step * i as f64;
            // The metric sheet counts from its top left corner, the inch sheet from its bottom right.
            let nr = if iso { i } else { n[k] - 1 - i };
            let name = if k == 0 { (nr + 1).to_string() } else { char::from(LETTERS[nr % LETTERS.len()]).to_string() };
            for (edge, way) in [(f.0[1 - k], -1.0), (f.0[3 - k], 1.0)] {
                let p =
                    |along: f64, out: f64| if k == 0 { [along, edge + way * out] } else { [edge + way * out, along] };
                if i > 0 {
                    out.push(line(p(at, 0.0), p(at, STRIP), thin));
                }
                let c = p(at + step / 2.0, STRIP / 2.0);
                out.push(Mark::Text {
                    text: name.clone(),
                    at: [c[0], c[1] + 1.25],
                    size: 2.5,
                    turn: 0.0,
                    anchor: Anchor::Middle,
                    layer: Layer::Frame,
                });
            }
        }
        // Centring marks at the middle of the trimmed sheet.
        let middle = size[k] / 2.0;
        for (edge, way) in [(f.0[1 - k], 1.0), (f.0[3 - k], -1.0)] {
            let p = |out: f64| if k == 0 { [middle, edge - way * out] } else { [edge - way * out, middle] };
            out.push(line(p(STRIP), p(-STRIP), Pen::wide(Layer::Frame, 0.7)));
        }
    }
    out
}

pub fn scale_text(s: [u32; 2]) -> String {
    format!("{}:{}", s[0], s[1])
}

fn title(d: &Drawing, layout: &Layout, sheet: [usize; 2], words: Words) -> Vec<Mark> {
    let block = title_block(d);
    let [l, t, r, b] = block.0;
    let thin = Pen::of(Layer::Frame);
    let (x1, x2) = (l + 50.0, r - 50.0);
    let half = (x2 + r) / 2.0;
    let mut out =
        vec![Mark::Line { points: vec![[r, t], [l, t], [l, b]], close: false, pen: Pen::wide(Layer::Frame, 0.5) }];
    for x in [x1, x2] {
        out.push(line([x, t], [x, b], thin));
    }
    for i in 1..4 {
        let y = t + 10.0 * f64::from(i);
        out.push(line([l, y], [x1, y], thin));
        out.push(line([x2, y], [r, y], thin));
        if i > 1 {
            out.push(line([x1, y], [x2, y], thin));
        }
    }
    out.push(line([half, t], [half, t + 20.0], thin));
    out.push(line([half, t + 30.0], [half, b], thin));

    let info = &d.title;
    let unit = if d.unit == Unit::In { "in" } else { "mm" };
    let mut cell = |key: &str, value: &str, x: f64, y: f64, w: f64, h: f64, size: f64| {
        if !key.is_empty() {
            let caption = words(key);
            let s = fitted(&caption, 1.5, w - 3.0);
            out.push(text(caption, [x + 1.5, y + 2.8], s, Anchor::Start));
        }
        if !value.is_empty() {
            let s = fitted(value, size, w - 3.0);
            out.push(text(value, [x + 1.5, y + h - 2.0], s, Anchor::Start));
        }
    };
    cell("title.drawn", &info.drawn, l, t, 50.0, 10.0, 2.5);
    cell("title.checked", &info.checked, l, t + 10.0, 50.0, 10.0, 2.5);
    cell("title.date", &info.date, l, t + 20.0, 50.0, 10.0, 2.5);
    cell("title.revision", &info.revision, l, t + 30.0, 50.0, 10.0, 2.5);
    cell("title.title", &info.title, x1, t, x2 - x1, 20.0, 5.0);
    cell("title.number", &info.number, x1, t + 20.0, x2 - x1, 10.0, 3.5);
    cell("title.material", &info.material, x1, t + 30.0, x2 - x1, 10.0, 2.5);
    cell("title.unit", unit, half, t, 25.0, 10.0, 2.5);
    cell("title.scale", &scale_text(layout.scale), x2, t + 10.0, 25.0, 10.0, 2.5);
    cell("title.size", &d.paper, half, t + 10.0, 25.0, 10.0, 2.5);
    cell("title.tolerance", &info.tolerance, x2, t + 20.0, 50.0, 10.0, 2.5);
    cell("title.sheet", &format!("{} / {}", sheet[0], sheet[1]), half, t + 30.0, 25.0, 10.0, 2.5);
    out.extend(projection([x2 + 12.5, t + 5.0], d.projection));

    // The pictorial view may stand at a smaller scale than the title block says.
    for p in layout.views.iter().filter(|p| p.scale != layout.scale) {
        let at = [p.at[0], p.rect.0[3] + 6.0];
        out.push(text(scale_text(p.scale), at, 2.5, Anchor::Middle));
    }
    out
}

/// The sign of the projection method: a cut cone from the side and from its small end.
fn projection(at: P, p: Projection) -> Vec<Mark> {
    let pen = Pen::wide(Layer::Frame, 0.25);
    let axis = Pen::wide(Layer::Center, 0.13);
    let way = if p == Projection::First { 1.0 } else { -1.0 };
    let (cone, rings) = (at[0] - 4.5 * way, at[0] + 4.5 * way);
    let y = at[1];
    let ring = |r| Mark::Arc { c: [rings, y], r, a0: 0.0, sweep: 360.0, pen };
    vec![
        Mark::Line {
            points: vec![[cone - 3.0, y - 1.5], [cone + 3.0, y - 3.0], [cone + 3.0, y + 3.0], [cone - 3.0, y + 1.5]],
            close: true,
            pen,
        },
        ring(1.5),
        ring(3.0),
        line([cone - 4.0, y], [cone + 4.0, y], axis),
        line([rings - 4.0, y], [rings + 4.0, y], axis),
        line([rings, y - 4.0], [rings, y + 4.0], axis),
    ]
}
