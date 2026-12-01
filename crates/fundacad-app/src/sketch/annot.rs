//! How FundaCAD 1 draws a sketch dimension (entityDims.ts, annotationFormat.ts): witness lines and arrowheads beside
//! the measured span, the label's text in the display unit, and the label's spot clear of the constraint badges.

use glam::DVec2;

use super::dims::{Dim, Look};
use crate::prefs::units::{display_round, Unit};

/// The dimension line's stand-off from what it measures and the arrowhead's length, constant on screen.
pub const STANDOFF_PX: f64 = 20.;
pub const ARROW_PX: f64 = 7.;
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
        Look::Radius | Look::Angle => (d.to - d.from).normalize_or_zero(),
    }
}

/// The dimension's lines and its label, `extra` mm past the default spot along `slide`.
pub fn draw(d: &Dim, mm_per_px: f64, extra: f64) -> Drawn {
    let (a, b) = (d.from, d.to);
    let u = (b - a).normalize_or_zero();
    let mut lines = Vec::new();
    let label = match d.look {
        Look::Linear { normal } => {
            let off = STANDOFF_PX * mm_per_px + extra;
            let (da, db) = (a + normal * off, b + normal * off);
            let size = arrow_size(da.distance(db), mm_per_px);
            lines.extend([(a, da), (b, db), (da, db)]);
            lines.extend(arrow(da, -u, size));
            lines.extend(arrow(db, u, size));
            (da + db) / 2.
        }
        Look::Diameter => {
            let size = arrow_size(a.distance(b), mm_per_px);
            lines.push((a, b));
            lines.extend(arrow(a, -u, size));
            lines.extend(arrow(b, u, size));
            (a + b) / 2. + DVec2::Y * (STANDOFF_PX * mm_per_px + extra)
        }
        Look::Radius => {
            let r = a.distance(b);
            let dist = r * 0.6 + extra;
            lines.push((a, a + u * r.max(dist)));
            lines.extend(arrow(b, u, arrow_size(r, mm_per_px)));
            a + u * dist
        }
        Look::Angle => a + (b - a) * 0.3 + u * extra,
    };
    Drawn { lines, label }
}

/// A label pill's size in screen px: 11px tabular figures in 2px by 7px padding and a 1px border.
pub fn pill_size(text: &str) -> DVec2 {
    DVec2::new(text.chars().count() as f64 * 6.5 + 16., 19.)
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

    pub fn contains(&self, p: DVec2) -> bool {
        (p.x - self.c.x).abs() <= self.half.x && (p.y - self.c.y).abs() <= self.half.y
    }
}

/// How far in px `label` slides along the screen direction `dir` to clear every box in `taken`. Zero when it is clear
/// where it is, or when no spot within reach is.
pub fn clear_shift(label: Rect, dir: DVec2, taken: &[Rect]) -> f64 {
    let dir = dir.normalize_or_zero();
    if dir == DVec2::ZERO {
        return 0.;
    }
    let mut t = 0.;
    while t <= SLIDE_MAX_PX {
        let at = Rect { c: label.c + dir * t, ..label };
        if !taken.iter().any(|o| at.overlaps(o)) {
            return t;
        }
        t += SLIDE_STEP_PX;
    }
    0.
}
