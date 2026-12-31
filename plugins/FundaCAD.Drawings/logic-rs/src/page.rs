//! What a sheet is drawn with, in millimetres with y down from its top left corner. The screen, the PDF, the SVG and
//! the DXF are written from the same list.

use crate::flat::{Curve, Flat, P};
use crate::layout::Placed;

pub const CAPITAL: f64 = 0.73;
pub const ADVANCE: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Visible,
    Smooth,
    Hidden,
    Center,
    Dimension,
    Frame,
    Text,
}

impl Layer {
    pub const ALL: [Layer; 7] =
        [Layer::Visible, Layer::Smooth, Layer::Hidden, Layer::Center, Layer::Dimension, Layer::Frame, Layer::Text];

    pub fn name(self) -> &'static str {
        match self {
            Layer::Visible => "VISIBLE",
            Layer::Smooth => "TANGENT",
            Layer::Hidden => "HIDDEN",
            Layer::Center => "CENTER",
            Layer::Dimension => "DIMENSION",
            Layer::Frame => "FRAME",
            Layer::Text => "TEXT",
        }
    }

    pub fn dash(self) -> &'static [f64] {
        match self {
            Layer::Hidden => &[3.0, 1.5],
            Layer::Center => &[8.0, 1.5, 0.5, 1.5],
            _ => &[],
        }
    }

    pub fn width(self) -> f64 {
        match self {
            Layer::Visible => 0.35,
            _ => 0.18,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub layer: Layer,
    pub width: f64,
}

impl Pen {
    pub fn of(layer: Layer) -> Pen {
        Pen { layer, width: layer.width() }
    }

    pub fn wide(layer: Layer, width: f64) -> Pen {
        Pen { layer, width }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Visible,
    Smooth,
    Hidden,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Line {
        points: Vec<P>,
        close: bool,
        pen: Pen,
    },
    /// Start angle and sweep in degrees, clockwise as the page is seen.
    Arc {
        c: P,
        r: f64,
        a0: f64,
        sweep: f64,
        pen: Pen,
    },
    Fill {
        points: Vec<P>,
        layer: Layer,
    },
    /// `size` is the height of its capitals, `turn` degrees counterclockwise, `at` a point of its baseline.
    Text {
        text: String,
        at: P,
        size: f64,
        turn: f64,
        anchor: Anchor,
        layer: Layer,
    },
    Outline {
        part: Part,
        placed: Placed,
        pen: Pen,
    },
}

pub fn line(a: P, b: P, pen: Pen) -> Mark {
    Mark::Line { points: vec![a, b], close: false, pen }
}

pub fn text(s: impl Into<String>, at: P, size: f64, anchor: Anchor) -> Mark {
    Mark::Text { text: s.into(), at, size, turn: 0.0, anchor, layer: Layer::Text }
}

/// Chinese, Japanese and Korean characters stand a whole em wide.
pub fn wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x20000..=0x3FFFD)
}

/// The width of `s` with capitals `size` high.
pub fn width(s: &str, size: f64) -> f64 {
    s.chars().map(|c| if wide(c) { 1.0 } else { ADVANCE }).sum::<f64>() * size / CAPITAL
}

/// `s` with capitals at most `size` high, smaller when `room` is too narrow for it.
pub fn fitted(s: &str, size: f64, room: f64) -> f64 {
    let w = width(s, size);
    if w > room {
        size * room / w
    } else {
        size
    }
}

/// The curves of an outline mark, laid on the page.
pub fn unfolded(part: Part, placed: &Placed, flat: &Flat, pen: Pen) -> Vec<Mark> {
    let curves = match part {
        Part::Visible => &flat.visible,
        Part::Smooth => &flat.smooth,
        Part::Hidden => &flat.hidden,
    };
    curves
        .iter()
        .map(|c| match c {
            Curve::Poly(p) => {
                Mark::Line { points: p.iter().map(|p| placed.to_page(flat, *p)).collect(), close: false, pen }
            }
            Curve::Arc { c, r, a0, sweep } => Mark::Arc {
                c: placed.to_page(flat, *c),
                r: r * placed.ratio(),
                a0: -a0.to_degrees(),
                sweep: -sweep.to_degrees(),
                pen,
            },
        })
        .collect()
}
