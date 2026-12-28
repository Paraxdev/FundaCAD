//! Draws a page's marks at a zoom.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::*;

use super::glyphs::{self, Setter, CAPITAL};
use super::{Anchor, Curve, Flat, Mark, Pen, Sheet, Tone};

/// Paper stays white and its ink dark in every theme, as it prints.
const PAPER: u32 = 0xffffff;
const INK: u32 = 0x16181d;
const DIM: u32 = 0x8b9099;
/// The thinnest line that still shows on screen, in pixels.
const HAIRLINE: f32 = 0.75;
/// Text smaller than this is a gray bar's worth of pixels, so it is left out.
const LEGIBLE: f32 = 2.0;
/// How far a drawn chord may stand off its arc, in pixels.
const CHORD: f32 = 0.1;
/// Dashes drawn on one page. Lines past it are drawn whole, as each dash costs a shape.
const MOST_DASHES: f32 = 200_000.0;

pub type Outlines = BTreeMap<u64, Rc<Vec<Flat>>>;

/// Where the page stands in the window: pixels to a millimetre, and its top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub zoom: f32,
    pub origin: Point<Pixels>,
}

impl Place {
    pub fn on(&self, p: [f32; 2]) -> Point<Pixels> {
        point(self.origin.x + px(p[0] * self.zoom), self.origin.y + px(p[1] * self.zoom))
    }

    pub fn off(&self, p: Point<Pixels>) -> [f32; 2] {
        [(p.x - self.origin.x) / px(self.zoom), (p.y - self.origin.y) / px(self.zoom)]
    }
}

pub struct Colors {
    pub accent: Hsla,
    pub hover: Hsla,
}

fn hue(t: Tone, c: &Colors) -> Hsla {
    match t {
        Tone::Ink => rgb(INK).into(),
        Tone::Dim => rgb(DIM).into(),
        Tone::Accent => c.accent,
    }
}

/// Whether a line `long` millimetres is still drawn in dashes, which it then takes off `left`.
pub fn dashed(p: &Pen, long: f32, left: &mut f32) -> bool {
    let turn: f32 = p.dash.iter().sum();
    if turn <= 0.0 {
        return false;
    }
    let takes = long / turn * p.dash.len() as f32;
    let fits = takes <= *left;
    if fits {
        *left -= takes;
    }
    fits
}

fn length(points: &[[f32; 2]]) -> f32 {
    points.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
}

fn pen(p: &Pen, zoom: f32, long: f32, left: &mut f32) -> PathBuilder {
    let path = PathBuilder::stroke(px((p.width * zoom).max(HAIRLINE)));
    if !dashed(p, long, left) {
        return path;
    }
    path.dash_array(&p.dash.iter().map(|d| px((d * zoom).max(HAIRLINE))).collect::<Vec<_>>())
}

/// How many chords an arc of `r` pixels takes.
pub fn chords(r: f32, sweep: f32) -> usize {
    let step = 2.0 * (1.0 - CHORD / r.max(1.0)).clamp(-1.0, 1.0).acos();
    ((sweep.abs() / step.max(0.02)).ceil() as usize).clamp(2, 256)
}

fn arc(path: &mut PathBuilder, r_px: f32, [cx, cy, r, a0, sweep]: [f32; 5], on: impl Fn([f32; 2]) -> Point<Pixels>) {
    let n = chords(r_px, sweep);
    for i in 0..=n {
        let a = a0 + sweep * i as f32 / n as f32;
        let p = on([cx + r * a.cos(), cy + r * a.sin()]);
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
}

fn lines(path: &mut PathBuilder, points: impl Iterator<Item = Point<Pixels>>) {
    for (i, p) in points.enumerate() {
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
}

fn put(path: PathBuilder, color: Hsla, window: &mut Window) {
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn text(m: (&str, [f32; 2], f32, f32, Anchor), color: Hsla, place: Place, window: &mut Window, cx: &mut App) {
    let (s, at, size, turn, anchor) = m;
    if size * place.zoom < LEGIBLE {
        return;
    }
    let back = |w: f32| match anchor {
        Anchor::Start => 0.0,
        Anchor::Middle => w / 2.0,
        Anchor::End => w,
    };
    let em = size * place.zoom / CAPITAL;
    let Some(set) = glyphs::glyphs(s) else {
        let run = TextRun {
            len: s.len(),
            font: font(crate::theme::MONO_FONT),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(s.to_owned().into(), px(em), &[run], None);
        let p = place.on(at);
        let top = point(p.x - px(back(line.width / px(1.0))), p.y - line.ascent);
        let _ = line.paint(top, line.ascent + line.descent, TextAlign::Left, None, window, cx);
        return;
    };
    let units = f32::from(glyphs::face().units_per_em());
    let mut path = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions { fill_rule: FillRule::NonZero }));
    let start = -back(glyphs::width(s, size)) * place.zoom / (em / units);
    let mut setter =
        Setter { path: &mut path, at: place.on(at), scale: em / units, turn: turn.to_radians().sin_cos(), pen: start };
    setter.set(&set);
    put(path, color, window);
}

fn outline(
    curves: &[Curve],
    at: [f32; 2],
    scale: f32,
    p: &Pen,
    c: &Colors,
    left: &mut f32,
    place: Place,
    w: &mut Window,
) {
    let on = |q: [f32; 2]| place.on([at[0] + q[0] * scale, at[1] - q[1] * scale]);
    let long = |curve: &Curve| match curve {
        Curve::Poly(points) => length(points),
        Curve::Arc([.., r, _, sweep]) => r * sweep.abs(),
    };
    let long = if p.dash.is_empty() { 0.0 } else { curves.iter().map(long).sum::<f32>() * scale };
    let mut path = pen(p, place.zoom, long, left);
    let mut any = false;
    for curve in curves {
        any = true;
        match curve {
            Curve::Poly(points) => lines(&mut path, points.iter().map(|q| on(*q))),
            Curve::Arc(a) => arc(&mut path, a[2] * scale * place.zoom, *a, on),
        }
    }
    if any {
        put(path, hue(p.tone, c), w);
    }
}

pub fn page(
    s: &Sheet,
    outlines: &Outlines,
    over: Option<&str>,
    place: Place,
    c: &Colors,
    w: &mut Window,
    cx: &mut App,
) {
    let paper = Bounds::new(place.origin, size(px(s.width * place.zoom), px(s.height * place.zoom)));
    w.paint_quad(fill(paper, rgb(PAPER)));
    let mut left = MOST_DASHES;
    w.with_content_mask(Some(ContentMask { bounds: paper }), |w| {
        for m in &s.marks {
            match m {
                Mark::Line { points, close, pen: p } => {
                    let mut path = pen(p, place.zoom, length(points), &mut left);
                    lines(&mut path, points.iter().map(|q| place.on(*q)));
                    if *close {
                        path.close();
                    }
                    put(path, hue(p.tone, c), w);
                }
                Mark::Segments { ends, pen: p } => {
                    let long = ends.chunks_exact(2).map(length).sum();
                    let mut path = pen(p, place.zoom, long, &mut left);
                    for pair in ends.chunks_exact(2) {
                        lines(&mut path, pair.iter().map(|q| place.on(*q)));
                    }
                    put(path, hue(p.tone, c), w);
                }
                Mark::Arc { arc: [cx0, cy0, r, a0, sweep], pen: p } => {
                    let mut path = pen(p, place.zoom, r * sweep.to_radians().abs(), &mut left);
                    let a = [*cx0, *cy0, *r, a0.to_radians(), sweep.to_radians()];
                    arc(&mut path, r * place.zoom, a, |q| place.on(q));
                    put(path, hue(p.tone, c), w);
                }
                Mark::Fill { points, tone } => {
                    let mut path = PathBuilder::fill();
                    lines(&mut path, points.iter().map(|q| place.on(*q)));
                    path.close();
                    put(path, hue(*tone, c), w);
                }
                Mark::Text { text: s, at, size, turn, anchor, tone } => {
                    text((s, *at, *size, *turn, *anchor), hue(*tone, c), place, w, cx)
                }
                Mark::Outline { request, view, part, at, scale, pen: p } => {
                    if let Some(flat) = outlines.get(request).and_then(|v| v.get(*view)) {
                        outline(flat.part(*part), *at, *scale, p, c, &mut left, place, w);
                    }
                }
                Mark::Area { id, at, size: [aw, ah], picked } => {
                    let hovered = over == Some(id.as_str());
                    if *picked || hovered {
                        let b = Bounds::new(place.on(*at), size(px(aw * place.zoom), px(ah * place.zoom)));
                        let color = if *picked { c.accent } else { c.hover };
                        w.paint_quad(quad(b, px(2.0), transparent_black(), px(1.0), color, BorderStyle::default()));
                    }
                }
            }
        }
    });
}
