//! How FundaCAD 1 draws a sketch dimension (entityDims.ts, annotationFormat.ts): witness lines and arrowheads beside
//! the measured span, the label's text in the display unit, and the label's spot clear of the constraint badges.

use glam::DVec2;

use super::dims::{Dim, Look};
use crate::prefs::units::{display_round, Unit};

/// The dimension line's stand-off from what it measures and the arrowhead's length, constant on screen.
pub const STANDOFF_PX: f64 = 20.;
pub const ARROW_PX: f64 = 7.;
/// About a label's height: a placed linear dimension stays this far off what it measures.
const LABEL_CLEAR_PX: f64 = 18.;
/// Past about a third each, two arrowheads meet in the middle and leave no dimension line.
const ARROW_SHARE: f64 = 0.3;
const SLIDE_STEP_PX: f64 = 2.;
const SLIDE_MAX_PX: f64 = 80.;

/// fmtDim: a length in the display unit, an angle in degrees, a driven one in brackets and a formula after `fx: `.
pub fn fmt_dim(value: f64, angle: bool, driven: bool, fx: bool, unit: Unit) -> String {
    let s = if angle { format!("{}°", display_round(value) + 0.) } else { unit.fmt_length(value) };
    if driven {
        format!("({s})")
    } else if fx {
        format!("fx: {s}")
    } else {
        s
    }
}

/// The number a clicked label opens with, in the display unit as the label reads.
pub fn typing_text(value: f64, angle: bool, unit: Unit) -> String {
    format!("{}", display_round(if angle { value } else { unit.length(value) }) + 0.)
}

/// What a label's typed text sets, in mm or degrees. A bare length is in the display unit.
pub fn typed_value(text: &str, angle: bool, unit: Unit) -> Result<f64, String> {
    use crate::inspector::{parse_in, Kind};
    if angle {
        parse_in(Kind::Angle, text, 1.)
    } else {
        parse_in(Kind::Length, text, unit.to_mm(1.))
    }
}

/// A real formula earns `fx: `, a bare number held as text does not.
pub fn is_formula(expr: Option<&str>) -> bool {
    expr.is_some_and(|x| x.trim().parse::<f64>().map_or(true, |v| !v.is_finite()))
}

/// Constant on screen, shortened when the span itself is the smaller number.
pub fn arrow_size(span: f64, mm_per_px: f64) -> f64 {
    (ARROW_PX * mm_per_px).min(span.max(0.) * ARROW_SHARE)
}

/// An open arrowhead at `tip` pointing along `dir`.
pub fn arrow(tip: DVec2, dir: DVec2, size: f64) -> [(DVec2, DVec2); 2] {
    let back = tip - dir * size;
    let side = dir.perp() * size * 0.45;
    [(tip, back + side), (tip, back - side)]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    /// In sketch mm.
    pub lines: Vec<(DVec2, DVec2)>,
    pub label: DVec2,
}

/// The way a label moves to clear a badge, in sketch mm. A linear dimension's line moves with it.
pub fn slide(d: &Dim) -> DVec2 {
    match d.look {
        Look::Linear { normal } => normal,
        Look::Diameter => DVec2::Y,
        Look::Radius | Look::Spoke | Look::Angle { .. } => (d.to - d.from).normalize_or_zero(),
    }
}

/// The spot a placement is measured from: the span's middle, a round's centre, the middle of an angle's lines.
pub fn origin(d: &Dim) -> DVec2 {
    match d.look {
        Look::Linear { .. } | Look::Diameter => (d.from + d.to) / 2.,
        Look::Radius | Look::Spoke => d.from,
        Look::Angle { .. } => super::dims::anchor_of(d.look, d.from, d.to, 0.),
    }
}

/// The dimension's lines and its label, `extra` mm past its spot along `slide`. A stored placement sets the spot as
/// FundaCAD 1's entityDims.ts reads it: a linear dimension takes only its part across the span and stays
/// `LABEL_CLEAR_PX` off, a round's turns its line.
pub fn draw(d: &Dim, mm_per_px: f64, extra: f64) -> Drawn {
    let (a, b) = (d.from, d.to);
    let u = (b - a).normalize_or_zero();
    let place = d.place.filter(|p| p.length() > 1e-9);
    let mut lines = Vec::new();
    let label = match d.look {
        Look::Linear { normal } => {
            let (n, off) = match place {
                Some(p) => {
                    let s = p.dot(normal);
                    (if s < 0. { -normal } else { normal }, s.abs().max(LABEL_CLEAR_PX * mm_per_px))
                }
                None => (normal, STANDOFF_PX * mm_per_px + super::dims::rise(normal, a, b)),
            };
            let mid = (a + b) / 2.;
            let [da, db] = [a, b].map(|p| p + n * (off + extra - (p - mid).dot(n)));
            let u = (db - da).normalize_or_zero();
            let size = arrow_size(da.distance(db), mm_per_px);
            lines.extend([(a, da), (b, db), (da, db)]);
            lines.extend(arrow(da, -u, size));
            lines.extend(arrow(db, u, size));
            (da + db) / 2.
        }
        Look::Diameter => {
            let (c, r) = ((a + b) / 2., a.distance(b) / 2.);
            let (u, off) = match place {
                Some(p) => (p.normalize(), p),
                None => (DVec2::X, DVec2::Y * STANDOFF_PX * mm_per_px),
            };
            let size = arrow_size(2. * r, mm_per_px);
            let (tail, tip) = (c - u * r, c + u * r);
            let far = c + u * r.max(if place.is_some() { off.length() } else { 0. });
            lines.push((tail, far));
            lines.extend(arrow(tail, -u, size));
            lines.extend(arrow(tip, u, size));
            c + off + DVec2::Y * extra
        }
        Look::Radius => {
            let r = a.distance(b);
            let (u, dist) = match place {
                Some(p) => (p.normalize(), p.length()),
                None => (u, r * 0.6 + extra),
            };
            lines.push((a, a + u * r.max(dist)));
            lines.extend(arrow(a + u * r, u, arrow_size(r, mm_per_px)));
            a + u * dist
        }
        Look::Spoke => {
            let r = a.distance(b);
            let dist = match place {
                Some(p) => p.dot(u).max(LABEL_CLEAR_PX * mm_per_px),
                None => r * 0.6 + extra,
            };
            lines.push((a, a + u * r.max(dist)));
            a + u * dist
        }
        Look::Angle { s1, s2, rays } => {
            let label = origin(d) + place.unwrap_or(DVec2::ZERO) + u * extra;
            lines.extend(angle_arc(s1, s2, rays, label, mm_per_px));
            label
        }
    };
    Drawn { lines, label }
}

/// The placement a label shows now, stored or its default, the base a drag adds to.
pub fn shown_place(d: &Dim, mm_per_px: f64) -> DVec2 {
    draw(d, mm_per_px, 0.).label - origin(d)
}

const ARC_SEGS: f64 = 48.;

fn arc_polyline(c: DVec2, r: f64, from: f64, sweep: f64) -> Vec<(DVec2, DVec2)> {
    let n = ((ARC_SEGS * sweep.abs()) / std::f64::consts::TAU).ceil().max(2.) as usize;
    let at = |t: f64| c + DVec2::from_angle(t) * r;
    (0..n).map(|k| (at(from + sweep * k as f64 / n as f64), at(from + sweep * (k + 1) as f64 / n as f64))).collect()
}

fn signed(a: DVec2, b: DVec2) -> f64 {
    a.perp_dot(b).atan2(a.dot(b))
}

fn unit(s: [DVec2; 2]) -> DVec2 {
    (s[1] - s[0]).normalize_or_zero()
}

/// Where the two infinite lines cross, None when they are parallel.
pub fn crossing(s1: [DVec2; 2], s2: [DVec2; 2]) -> Option<DVec2> {
    let (d1, d2) = (s1[1] - s1[0], s2[1] - s2[0]);
    let den = d1.perp_dot(d2);
    if !(den.abs() > 1e-12 * d1.length() * d2.length()) {
        return None;
    }
    Some(s1[0] + d1 * ((s2[0] - s1[0]).perp_dot(d2) / den))
}

/// The ray the sweep starts on, as a unit vector out of the crossing, and the counterclockwise sweep in radians.
/// Without `rays` it is the sweep of the signed angle from l1 to l2, as wedgeRays.
pub fn wedge_rays(s1: [DVec2; 2], s2: [DVec2; 2], rays: Option<[i8; 2]>) -> (DVec2, f64) {
    let (u1, u2) = (unit(s1), unit(s2));
    if let Some([r1, r2]) = rays {
        let (a, b) = (u1 * r1 as f64, u2 * r2 as f64);
        return (a, signed(a, b).rem_euclid(std::f64::consts::TAU));
    }
    let a = signed(u1, u2);
    if a >= 0. {
        (u1, a)
    } else {
        (u2, -a)
    }
}

/// angleArc: the arc between the two rays at the label's distance from the crossing, arrowheads at both ends, and
/// extension lines where the arc ends beyond either segment.
pub fn angle_arc(
    s1: [DVec2; 2],
    s2: [DVec2; 2],
    rays: Option<[i8; 2]>,
    label: DVec2,
    mm_per_px: f64,
) -> Vec<(DVec2, DVec2)> {
    let Some(x) = crossing(s1, s2) else { return Vec::new() };
    let (from, sweep) = wedge_rays(s1, s2, rays);
    let r = label.distance(x).max(STANDOFF_PX * mm_per_px);
    let a0 = from.y.atan2(from.x);
    let mut lines = arc_polyline(x, r, a0, sweep);
    let size = arrow_size(r * sweep, mm_per_px);
    let (t0, t1) = (DVec2::from_angle(a0), DVec2::from_angle(a0 + sweep));
    lines.extend(arrow(x + t0 * r, -t0.perp(), size));
    lines.extend(arrow(x + t1 * r, t1.perp(), size));
    for u in [t0, t1] {
        let cross = |s: [DVec2; 2]| u.perp_dot(unit(s)).abs();
        let s = if cross(s1) <= cross(s2) { s1 } else { s2 };
        let (p, q) = ((s[0] - x).dot(u), (s[1] - x).dot(u));
        let t = r.max(p.min(q)).min(p.max(q));
        if (t - r).abs() > 1e-9 {
            lines.push((x + u * t, x + u * r));
        }
    }
    lines
}

/// A label pill's size in screen px, for medium 12 px figures drawn `scale` as large.
pub fn pill_size(text: &str, scale: f64) -> DVec2 {
    DVec2::new(text.chars().count() as f64 * 7. + 14., 22.) * scale
}

/// A screen box by its centre and half size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub c: DVec2,
    pub half: DVec2,
}

impl Rect {
    pub fn overlaps(&self, o: &Rect) -> bool {
        (self.c.x - o.c.x).abs() < self.half.x + o.half.x && (self.c.y - o.c.y).abs() < self.half.y + o.half.y
    }

    /// The area it shares with `o`.
    fn shared(&self, o: &Rect) -> f64 {
        let over = (self.half + o.half - (self.c - o.c).abs()).max(DVec2::ZERO).min(2. * self.half.min(o.half));
        over.x * over.y
    }

    pub fn contains(&self, p: DVec2) -> bool {
        (p.x - self.c.x).abs() <= self.half.x && (p.y - self.c.y).abs() <= self.half.y
    }
}

/// The room a label keeps from the view's edges and the floating cards, in px.
pub const LABEL_GAP: f64 = 6.;
/// A leader shorter than this, in px, is left out.
const LEADER_MIN_PX: f64 = 6.;

/// The floating cards beside the view, each as its top left and bottom right corner in window px.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cards {
    pub left: Vec<(DVec2, DVec2)>,
    pub right: Vec<(DVec2, DVec2)>,
}

/// clampLabel: where a label centred at `c` is drawn, inside the box `lo` to `hi` and clear of the `cards` in its row,
/// with `gap` to spare. When the room is narrower than the label, the left and top edges win.
pub fn clamp_label(c: DVec2, half: DVec2, lo: DVec2, hi: DVec2, cards: &Cards, gap: f64) -> DVec2 {
    let y = c.y.min(hi.y - half.y - gap).max(lo.y + half.y + gap);
    let in_row = |(a, b): &&(DVec2, DVec2)| b.x > a.x && b.y > a.y && b.y > y - half.y && a.y < y + half.y;
    let left = cards.left.iter().filter(in_row).fold(lo.x + gap, |l, (_, b)| l.max(b.x + gap));
    let right = cards.right.iter().filter(in_row).fold(hi.x - gap, |r, (a, _)| r.min(a.x - gap));
    DVec2::new(c.x.min(right - half.x).max(left + half.x), y)
}

/// layoutLabels' JOIN: a label held less than this far, in px, from its spot is not on an edge.
const JOIN_PX: f64 = 1.;

/// Where a label held at `held` on an edge goes, short of `spot` where its dimension put it: clear of `taken` along
/// the edge, else in a further line inward, as layoutLabels wraps them. In a corner the top or bottom edge wins.
pub fn line_up(held: DVec2, half: DVec2, spot: DVec2, taken: &[Rect], gap: f64) -> DVec2 {
    let out = spot - held;
    let (along, inward) = if out.y.abs() > JOIN_PX {
        (DVec2::X, DVec2::new(0., -out.y.signum()))
    } else if out.x.abs() > JOIN_PX {
        (DVec2::Y, DVec2::new(-out.x.signum(), 0.))
    } else {
        return held;
    };
    let step = 2. * half.dot(inward.abs()) + gap;
    let toward = if out.dot(along) < 0. { -along } else { along };
    let free = |c: DVec2| !taken.iter().any(|o| Rect { c, half }.overlaps(o));
    for line in 0..4 {
        let base = held + inward * step * line as f64;
        let mut t = 0.;
        while t <= SLIDE_MAX_PX {
            for c in [base + toward * t, base - toward * t] {
                if free(c) {
                    return c;
                }
            }
            t += SLIDE_STEP_PX;
        }
    }
    held
}

/// labelLeader: the line from a moved label at `c` back to its spot `p`, starting on the label's border facing `p`.
/// None when the label is on or near its spot.
pub fn leader(c: DVec2, half: DVec2, p: DVec2) -> Option<(DVec2, DVec2)> {
    let d = p - c;
    let t = (if d.x != 0. { half.x / d.x.abs() } else { f64::INFINITY }).min(if d.y != 0. {
        half.y / d.y.abs()
    } else {
        f64::INFINITY
    });
    if !(t < 1.) {
        return None;
    }
    let start = c + d * t;
    (start.distance(p) >= LEADER_MIN_PX).then_some((start, p))
}

/// How far in px `label` slides along the screen direction `dir` to clear every box in `taken`. Zero when it is clear
/// where it is. When no spot within reach is clear, the nearest where the least is covered.
pub fn clear_shift(label: Rect, dir: DVec2, taken: &[Rect]) -> f64 {
    let dir = dir.normalize_or_zero();
    if dir == DVec2::ZERO {
        return 0.;
    }
    let (mut t, mut best) = (0., (f64::INFINITY, 0.));
    while t <= SLIDE_MAX_PX {
        let at = Rect { c: label.c + dir * t, ..label };
        let covered: f64 = taken.iter().map(|o| at.shared(o)).sum();
        if covered < best.0 {
            best = (covered, t);
        }
        if covered <= 0. {
            break;
        }
        t += SLIDE_STEP_PX;
    }
    best.1
}
