//! Dimensions: what they hold on to, how they follow the model when it changes, and how they are drawn.

use crate::flat::{Curve, Flat, P};
use crate::layout::Placed;
use crate::model::{Along, Anchor, Dim, Drawing, Hold, Side, Standard, Unit, What};
use crate::page::{self, line, Layer, Mark, Pen};
use crate::paper::Rect;

pub const TEXT: f64 = 2.5;
const ARROW: f64 = 2.5;
const HALF_ARROW: f64 = 0.45;
/// How far a new dimension stands from the view.
const STAND_OFF: f64 = 10.0;

fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn plus(a: P, b: P, f: f64) -> P {
    [a[0] + b[0] * f, a[1] + b[1] * f]
}

fn mid(a: P, b: P) -> P {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn unit(a: P, b: P) -> Option<P> {
    let d = far(a, b);
    (d > 1e-9).then(|| [(b[0] - a[0]) / d, (b[1] - a[1]) / d])
}

/// A circle or an arc of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub at: P,
    pub r: f64,
    pub whole: bool,
}

/// What dimensions of a view can hold on to, in the model's millimetres.
#[derive(Clone, Debug, Default)]
pub struct Holds {
    /// From left to right.
    pub points: Vec<(Hold, P)>,
    pub rounds: Vec<Round>,
    pub lines: Vec<(P, P)>,
    span: f64,
}

pub fn holds(flat: &Flat, hidden: bool) -> Holds {
    let span = flat.size()[0].hypot(flat.size()[1]).max(1e-6);
    let mut h = Holds { span, ..Holds::default() };
    let mut centers = flat.centers.clone();
    centers.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let near = span * 1e-5;
    let whole = |at: P, r: f64| {
        let from = centers.partition_point(|c| c[0] < at[0] - near);
        let same = centers[from..].iter().take_while(|c| c[0] <= at[0] + near);
        same.into_iter().any(|c| (c[1] - at[1]).abs() <= near && (c[2] - r).abs() <= near)
    };
    let curves = flat.visible.iter().chain(flat.hidden.iter().filter(|_| hidden));
    for c in curves {
        match c {
            Curve::Poly(p) => {
                h.points.extend([p[0], p[p.len() - 1]].map(|p| (Hold::End, p)));
                if p.len() == 2 {
                    h.lines.push((p[0], p[1]));
                }
            }
            Curve::Arc { c: at, r, a0, sweep } => {
                let full = c.is_circle();
                h.points.push((Hold::Center, *at));
                h.rounds.push(Round { at: *at, r: *r, whole: full || whole(*at, *r) });
                if full {
                    h.points
                        .extend([[*r, 0.0], [0.0, *r], [-r, 0.0], [0.0, -r]].map(|d| (Hold::End, plus(*at, d, 1.0))));
                } else {
                    h.points.extend([*a0, a0 + sweep].map(|a| (Hold::End, Curve::on_arc(*at, *r, a))));
                }
            }
        }
    }
    h.points.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]).then(a.1[1].total_cmp(&b.1[1])));
    h.points.dedup();
    h
}

/// What a press found.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Point(Anchor),
    Round(Round),
    Line(P, P),
}

fn to_segment(p: P, a: P, b: P) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = dot(d, d);
    let t = if l > 0.0 { (dot([p[0] - a[0], p[1] - a[1]], d) / l).clamp(0.0, 1.0) } else { 0.0 };
    far(p, plus(a, d, t))
}

impl Holds {
    /// The nearest point within `reach`, else the nearest curve.
    pub fn find(&self, p: P, reach: f64) -> Option<Found> {
        let nearest = |v: Vec<(f64, Found)>| {
            v.into_iter().filter(|(d, _)| *d <= reach).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, f)| f)
        };
        let point = |&(hold, at): &(Hold, P)| (far(p, at), Found::Point(Anchor { hold, at }));
        nearest(self.around(p, reach).map(point).collect()).or_else(|| {
            let rounds = self.rounds.iter().map(|r| ((far(p, r.at) - r.r).abs(), Found::Round(*r)));
            let lines = self.lines.iter().map(|(a, b)| (to_segment(p, *a, *b), Found::Line(*a, *b)));
            nearest(rounds.chain(lines).collect())
        })
    }

    fn around(&self, p: P, reach: f64) -> impl Iterator<Item = &(Hold, P)> {
        let from = self.points.partition_point(|q| q.1[0] < p[0] - reach);
        self.points[from..].iter().take_while(move |q| q.1[0] <= p[0] + reach).filter(move |q| far(p, q.1) <= reach)
    }

    /// Where `p` of a view that was `old` big may be now: grown with the view, where it was, or as far as before from
    /// its low edge, its high edge or its middle.
    fn moved(p: P, old: [f64; 4], now: [f64; 4]) -> Vec<P> {
        let axis = |k: usize| {
            let (o0, o1, n0, n1) = (old[k], old[k + 2], now[k], now[k + 2]);
            let part = if o1 - o0 > 1e-9 { (p[k] - o0) / (o1 - o0) } else { 0.5 };
            let middle = p[k] - (o0 + o1) / 2.0 + (n0 + n1) / 2.0;
            [n0 + part * (n1 - n0), p[k], n0 + p[k] - o0, n1 + p[k] - o1, middle]
        };
        let (xs, ys) = (axis(0), axis(1));
        let mut all: Vec<(usize, P)> =
            (0..5).flat_map(|i| (0..5).map(move |j| (i.max(j) * 10 + i + j, [xs[i], ys[j]]))).collect();
        all.sort_by_key(|(rank, _)| *rank);
        all.into_iter().map(|(_, p)| p).collect()
    }

    fn point(&self, a: &Anchor, old: [f64; 4], now: [f64; 4]) -> Option<Anchor> {
        let same = |p: P, reach: f64| {
            let near = self.around(p, reach).filter(|(h, _)| *h == a.hold);
            near.min_by(|x, y| far(p, x.1).total_cmp(&far(p, y.1))).map(|(hold, at)| Anchor { hold: *hold, at: *at })
        };
        let tries = Self::moved(a.at, old, now);
        tries.iter().find_map(|p| same(*p, self.span * 1e-4)).or_else(|| same(tries[0], self.span * 0.05))
    }

    fn round(&self, at: P, r: f64, whole: bool, old: [f64; 4], now: [f64; 4]) -> Option<Round> {
        let same = |p: P, reach: f64| {
            let near = self.rounds.iter().filter(|q| q.whole == whole && far(p, q.at) <= reach);
            near.min_by(|x, y| ((x.r - r).abs() + far(p, x.at)).total_cmp(&((y.r - r).abs() + far(p, y.at)))).copied()
        };
        let tries = Self::moved(at, old, now);
        tries.iter().find_map(|p| same(*p, self.span * 1e-4)).or_else(|| same(tries[0], self.span * 0.05))
    }

    /// The dimension on the view as it is now, None when what it measured is gone.
    pub fn follow(&self, d: &Dim, now: [f64; 4]) -> Option<Dim> {
        let what = match &d.what {
            What::Length { a, b, along } => {
                let (a, b) = (self.point(a, d.bounds, now)?, self.point(b, d.bounds, now)?);
                What::Length { a, b, along: *along }
            }
            What::Round { at, r, whole } => {
                let f = self.round(*at, *r, *whole, d.bounds, now)?;
                What::Round { at: f.at, r: f.r, whole: *whole }
            }
        };
        let d = Dim { what, bounds: now, ..d.clone() };
        (length(&d.what) > 1e-6).then_some(d)
    }
}

/// What it measures, in millimetres of the model.
pub fn length(w: &What) -> f64 {
    match w {
        What::Length { a, b, along } => match along {
            Along::X => (a.at[0] - b.at[0]).abs(),
            Along::Y => (a.at[1] - b.at[1]).abs(),
            Along::Free => far(a.at, b.at),
        },
        What::Round { r, whole, .. } => r * if *whole { 2.0 } else { 1.0 },
    }
}

/// A length in the drawing's unit as its standard writes it.
pub fn written(mm: f64, d: &Drawing) -> String {
    let v = if d.unit == Unit::In { mm / 25.4 } else { mm };
    let mut s = format!("{v:.*}", usize::from(d.precision.min(6)));
    if d.standard == Standard::Iso || d.unit == Unit::Mm {
        if s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
        }
    } else if let Some(rest) = s.strip_prefix("0.") {
        s = format!(".{rest}");
    }
    if d.comma {
        s = s.replace('.', ",");
    }
    s
}

pub fn label(w: &What, d: &Drawing) -> String {
    let n = written(length(w), d);
    match w {
        What::Length { .. } => n,
        What::Round { whole: true, .. } => format!("Ø{n}"),
        What::Round { .. } => format!("R{n}"),
    }
}

/// The page points a dimension's ends stand on, or the middle of its circle twice.
fn ends(d: &Dim, placed: &Placed, flat: &Flat) -> (P, P) {
    match &d.what {
        What::Length { a, b, .. } => (placed.to_page(flat, a.at), placed.to_page(flat, b.at)),
        What::Round { at, .. } => {
            let c = placed.to_page(flat, *at);
            (c, c)
        }
    }
}

/// Where the dimension's text stands on the page.
pub fn spot(d: &Dim, placed: &Placed, flat: &Flat) -> P {
    let (a, b) = ends(d, placed, flat);
    let m = mid(a, b);
    [0, 1].map(|k| {
        let from = match d.side[k] {
            i8::MIN..=-1 => placed.rect.0[k],
            0 => m[k],
            1.. => placed.rect.0[k + 2],
        };
        from + d.off[k]
    })
}

/// Puts the dimension's text at `to`. Pulled past the corners of what it measures, its direction follows.
pub fn put(d: &mut Dim, to: P, placed: &Placed, flat: &Flat) {
    let (a, b) = ends(d, placed, flat);
    let m = mid(a, b);
    for k in 0..2 {
        let (low, high) = (placed.rect.0[k], placed.rect.0[k + 2]);
        (d.side[k], d.off[k]) = if to[k] < low {
            (-1, to[k] - low)
        } else if to[k] > high {
            (1, to[k] - high)
        } else {
            (0, to[k] - m[k])
        };
    }
    if let What::Length { along, .. } = &mut d.what {
        *along = way(a, b, to);
    }
}

fn way(a: P, b: P, to: P) -> Along {
    const LEVEL: f64 = 1e-3;
    if (a[1] - b[1]).abs() < LEVEL {
        return Along::X;
    }
    if (a[0] - b[0]).abs() < LEVEL {
        return Along::Y;
    }
    let within = |k: usize| to[k] >= a[k].min(b[k]) && to[k] <= a[k].max(b[k]);
    match (within(0), within(1)) {
        (true, false) => Along::X,
        (false, true) => Along::Y,
        _ => Along::Free,
    }
}

/// A dimension of what was found, its text outside the view on the side nearest to it.
pub fn new_length(id: u32, a: Anchor, b: Anchor, placed: &Placed, flat: &Flat) -> Option<Dim> {
    let what = What::Length { a, b, along: Along::Free };
    let mut d = Dim { id, view: placed.side, what, off: [0.0; 2], side: [0; 2], bounds: flat.bounds };
    let (p, q) = ends(&d, placed, flat);
    unit(p, q)?;
    let m = mid(p, q);
    let [l, t, r, b] = placed.rect.0;
    let (w, h) = ((p[0] - q[0]).abs(), (p[1] - q[1]).abs());
    let level = [m[0], if m[1] - t < b - m[1] { t - STAND_OFF } else { b + STAND_OFF }];
    let plumb = [if m[0] - l < r - m[0] { l - STAND_OFF } else { r + STAND_OFF }, m[1]];
    put(&mut d, if w >= h { level } else { plumb }, placed, flat);
    Some(d)
}

pub fn new_round(id: u32, round: Round, placed: &Placed, flat: &Flat) -> Dim {
    let Round { at, r, whole } = round;
    let what = What::Round { at, r, whole };
    let mut d = Dim { id, view: placed.side, what, off: [0.0; 2], side: [0; 2], bounds: flat.bounds };
    let c = placed.to_page(flat, at);
    let m = placed.rect.middle();
    let reach = r * placed.ratio() * std::f64::consts::FRAC_1_SQRT_2 + 8.0;
    let to = [c[0] + if c[0] < m[0] { -reach } else { reach }, c[1] + if c[1] <= m[1] { -reach } else { reach }];
    put(&mut d, to, placed, flat);
    d
}

/// The width and the height of the view over all.
pub fn overall(d: &Drawing, h: &Holds, placed: &Placed, flat: &Flat, depth_only: bool) -> Vec<Dim> {
    let mut out: Vec<Dim> = Vec::new();
    let [l, t, r, b] = placed.rect.0;
    for k in 0..2 {
        if depth_only && k != usize::from(matches!(placed.side, Side::Top | Side::Bottom)) {
            continue;
        }
        let at_edge = |edge: f64| {
            let on = h.points.iter().filter(|(hold, p)| *hold == Hold::End && (p[k] - edge).abs() < h.span * 1e-4);
            // The lowest of them leaves the shortest extension lines, the text standing below and at the left.
            on.min_by(|x, y| x.1[1 - k].total_cmp(&y.1[1 - k])).map(|(hold, at)| Anchor { hold: *hold, at: *at })
        };
        let (Some(low), Some(high)) = (at_edge(flat.bounds[k]), at_edge(flat.bounds[k + 2])) else { continue };
        let what = What::Length { a: low, b: high, along: if k == 0 { Along::X } else { Along::Y } };
        let id = d.next_dim() + out.len() as u32;
        let new = Dim { id, view: placed.side, what, off: [0.0; 2], side: [0; 2], bounds: flat.bounds };
        if length(&new.what) < 1e-6 {
            continue;
        }
        let along = match &new.what {
            What::Length { along, .. } => *along,
            What::Round { .. } => continue,
        };
        let taken = d.dims.iter().any(|o| {
            let same = matches!(&o.what, What::Length { along: a, .. } if *a == along);
            o.view == placed.side && same && (length(&o.what) - length(&new.what)).abs() < 1e-6
        });
        if taken {
            continue;
        }
        let mut new = new;
        let m = [(l + r) / 2.0, (t + b) / 2.0];
        put(&mut new, if k == 0 { [m[0], b + STAND_OFF] } else { [l - STAND_OFF, m[1]] }, placed, flat);
        if let What::Length { along: a, .. } = &mut new.what {
            *a = along;
        }
        out.push(new);
    }
    out
}

/// A dimension laid out on the page, and the box its text is grabbed by.
pub struct Drawn {
    pub marks: Vec<Mark>,
    pub text: Rect,
}

fn arrow(tip: P, d: P) -> Mark {
    let n = [-d[1], d[0]];
    let back = plus(tip, d, -ARROW);
    Mark::Fill { points: vec![tip, plus(back, n, HALF_ARROW), plus(back, n, -HALF_ARROW)], layer: Layer::Dimension }
}

/// The turn that keeps lettering readable from the bottom or the right of the sheet, in degrees counterclockwise.
fn readable(d: P) -> f64 {
    let a = (-d[1]).atan2(d[0]).to_degrees();
    if a > 90.0 + 1e-6 {
        a - 180.0
    } else if a <= -90.0 + 1e-6 {
        a + 180.0
    } else {
        a
    }
}

fn lettering(s: &str, at: P, turn: f64) -> Mark {
    let anchor = page::Anchor::Middle;
    Mark::Text { text: s.to_owned(), at, size: TEXT, turn, anchor, layer: Layer::Dimension }
}

fn turned_box(c: P, w: f64, h: f64, turn: f64) -> Rect {
    let (s, k) = turn.to_radians().sin_cos();
    Rect::about(c, w * k.abs() + h * s.abs(), w * s.abs() + h * k.abs())
}

pub fn draw(d: &Dim, placed: &Placed, flat: &Flat, all: &Drawing) -> Drawn {
    let s = label(&d.what, all);
    let to = spot(d, placed, flat);
    match &d.what {
        What::Length { along, .. } => {
            let (a, b) = ends(d, placed, flat);
            linear(a, b, *along, to, &s, all.standard)
        }
        What::Round { r, .. } => {
            let (c, _) = ends(d, placed, flat);
            leader(c, r * placed.ratio(), to, &s, all.standard)
        }
    }
}

fn linear(a: P, b: P, along: Along, to: P, s: &str, standard: Standard) -> Drawn {
    let pen = Pen::of(Layer::Dimension);
    let mut dir = match along {
        Along::X => [1.0, 0.0],
        Along::Y => [0.0, -1.0],
        Along::Free => unit(a, b).unwrap_or([1.0, 0.0]),
    };
    if dir[0] < -1e-9 || (dir[0].abs() <= 1e-9 && dir[1] > 0.0) {
        dir = [-dir[0], -dir[1]];
    }
    let n = [-dir[1], dir[0]];
    let level = dot(to, n);
    let on = |p: P| plus(p, n, level - dot(p, n));
    let (a, b) = if dot(a, dir) <= dot(b, dir) { (a, b) } else { (b, a) };
    let (p, q) = (on(a), on(b));
    let mut marks = Vec::new();
    let (gap, over) = if standard == Standard::Iso { (1.0, 2.0) } else { (1.5, 3.0) };
    for (from, foot) in [(a, p), (b, q)] {
        if let Some(u) = unit(from, foot).filter(|_| far(from, foot) > gap) {
            marks.push(line(plus(from, u, gap), plus(foot, u, over), pen));
        }
    }

    let len = far(p, q);
    let w = page::width(s, TEXT);
    let turn = if standard == Standard::Iso { readable(dir) } else { 0.0 };
    // The room the text takes along the line.
    let (sin, cos) = (dir[1].abs(), dir[0].abs());
    let run = if standard == Standard::Iso { w } else { (w * cos + TEXT * sin).min(w / cos.max(1e-6)) } + 1.0;
    let half = len / 2.0;
    let mut slid = dot(to, dir) - dot(mid(p, q), dir);
    let inside = slid.abs() <= half && run + 2.0 * ARROW <= len;
    if inside {
        let most = half - ARROW - run / 2.0;
        slid = if slid.abs() < (len / 8.0).max(1.0) { 0.0 } else { slid.clamp(-most, most) };
    } else {
        let least = half + 2.0 * ARROW + run / 2.0;
        slid = if slid < -half { slid.min(-least) } else { slid.max(least) };
    }
    let on_line = plus(mid(p, q), dir, slid);
    let snug = len < 3.0 * ARROW;
    let (start, end) = if snug || !inside { (2.0 * ARROW, 2.0 * ARROW) } else { (0.0, 0.0) };
    let (mut from, mut till) = (-half - start, half + end);
    if !inside {
        let reach = slid + run / 2.0 * slid.signum();
        (from, till) = (from.min(reach), till.max(reach));
    }
    let m = mid(p, q);
    if standard == Standard::Iso {
        marks.push(line(plus(m, dir, from), plus(m, dir, till), pen));
    } else {
        for (x, y) in [(from, slid - run / 2.0), (slid + run / 2.0, till)] {
            if y - x > 0.05 {
                marks.push(line(plus(m, dir, x), plus(m, dir, y), pen));
            }
        }
    }
    let outside = snug || !inside;
    let (at_p, at_q) = if outside { (dir, [-dir[0], -dir[1]]) } else { ([-dir[0], -dir[1]], dir) };
    marks.push(arrow(p, at_p));
    marks.push(arrow(q, at_q));

    let (base, center) = if standard == Standard::Iso {
        let up = turn.to_radians().sin_cos();
        let up = [-up.0, -up.1];
        (plus(on_line, up, 0.8), plus(on_line, up, 0.8 + TEXT / 2.0))
    } else {
        ([on_line[0], on_line[1] + TEXT / 2.0], on_line)
    };
    marks.push(lettering(s, base, turn));
    Drawn { marks, text: turned_box(center, w + 2.0, TEXT + 2.0, turn) }
}

fn leader(c: P, r: f64, to: P, s: &str, standard: Standard) -> Drawn {
    let pen = Pen::of(Layer::Dimension);
    let u = unit(c, to).unwrap_or([std::f64::consts::FRAC_1_SQRT_2, -std::f64::consts::FRAC_1_SQRT_2]);
    let tip = plus(c, u, r);
    let outside = far(c, to) >= r;
    // An arrow with no room behind it grows a stub.
    let knee =
        if far(tip, to) < ARROW + 1.0 { plus(tip, u, if outside { ARROW + 1.0 } else { -ARROW - 1.0 }) } else { to };
    let way = if u[0] < 0.0 { -1.0 } else { 1.0 };
    let way = if outside { way } else { -way };
    let w = page::width(s, TEXT);
    let mut marks = vec![arrow(tip, if outside { [-u[0], -u[1]] } else { u })];
    let (base, center) = if standard == Standard::Iso {
        let shelf = [knee[0] + way * (w + 1.0), knee[1]];
        marks.push(Mark::Line { points: vec![tip, knee, shelf], close: false, pen });
        let x = knee[0] + way * (w + 1.0) / 2.0;
        ([x, knee[1] - 0.8], [x, knee[1] - 0.8 - TEXT / 2.0])
    } else {
        let shelf = [knee[0] + way * 3.0, knee[1]];
        marks.push(Mark::Line { points: vec![tip, knee, shelf], close: false, pen });
        let x = shelf[0] + way * (1.0 + w / 2.0);
        ([x, knee[1] + TEXT / 2.0], [x, knee[1]])
    };
    marks.push(lettering(s, base, 0.0));
    Drawn { marks, text: Rect::about(center, w + 2.0, TEXT + 2.0) }
}
