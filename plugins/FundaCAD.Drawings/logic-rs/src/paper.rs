//! Sheet sizes, their frames and zones, and the scales a drawing takes.

use crate::flat::P;
use crate::model::{Drawing, Standard};

/// Name, long side and short side in millimetres.
const ISO: [(&str, f64, f64); 5] =
    [("A4", 297.0, 210.0), ("A3", 420.0, 297.0), ("A2", 594.0, 420.0), ("A1", 841.0, 594.0), ("A0", 1189.0, 841.0)];
const ANSI: [(&str, f64, f64); 5] =
    [("A", 279.4, 215.9), ("B", 431.8, 279.4), ("C", 558.8, 431.8), ("D", 863.6, 558.8), ("E", 1117.6, 863.6)];

const ISO_SCALES: [[u32; 2]; 18] = [
    [50, 1],
    [20, 1],
    [10, 1],
    [5, 1],
    [2, 1],
    [1, 1],
    [1, 2],
    [1, 5],
    [1, 10],
    [1, 20],
    [1, 50],
    [1, 100],
    [1, 200],
    [1, 500],
    [1, 1000],
    [1, 2000],
    [1, 5000],
    [1, 10000],
];
const ANSI_SCALES: [[u32; 2]; 14] = [
    [16, 1],
    [10, 1],
    [8, 1],
    [4, 1],
    [2, 1],
    [1, 1],
    [1, 2],
    [1, 4],
    [1, 8],
    [1, 16],
    [1, 32],
    [1, 64],
    [1, 128],
    [1, 256],
];

pub fn sizes(s: Standard) -> &'static [(&'static str, f64, f64)] {
    match s {
        Standard::Iso => &ISO,
        Standard::Ansi => &ANSI,
    }
}

/// The scales of the standard, largest first.
pub fn scales(s: Standard) -> &'static [[u32; 2]] {
    match s {
        Standard::Iso => &ISO_SCALES,
        Standard::Ansi => &ANSI_SCALES,
    }
}

pub fn ratio(s: [u32; 2]) -> f64 {
    f64::from(s[0].max(1)) / f64::from(s[1].max(1))
}

/// Left, top, right and bottom, y down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect(pub [f64; 4]);

impl Rect {
    pub fn w(&self) -> f64 {
        self.0[2] - self.0[0]
    }

    pub fn h(&self) -> f64 {
        self.0[3] - self.0[1]
    }

    pub fn about(c: P, w: f64, h: f64) -> Rect {
        Rect([c[0] - w / 2.0, c[1] - h / 2.0, c[0] + w / 2.0, c[1] + h / 2.0])
    }

    pub fn middle(&self) -> P {
        [(self.0[0] + self.0[2]) / 2.0, (self.0[1] + self.0[3]) / 2.0]
    }

    pub fn grown(&self, by: f64) -> Rect {
        let [l, t, r, b] = self.0;
        Rect([l - by, t - by, r + by, b + by])
    }

    pub fn meets(&self, o: &Rect) -> bool {
        self.0[0] < o.0[2] && o.0[0] < self.0[2] && self.0[1] < o.0[3] && o.0[1] < self.0[3]
    }

    pub fn holds(&self, o: &Rect) -> bool {
        const E: f64 = 1e-6;
        self.0[0] <= o.0[0] + E && self.0[1] <= o.0[1] + E && self.0[2] >= o.0[2] - E && self.0[3] >= o.0[3] - E
    }

    pub fn corners(&self) -> [P; 4] {
        let [l, t, r, b] = self.0;
        [[l, t], [r, t], [r, b], [l, b]]
    }
}

/// Width and height of the page as it lies.
pub fn page(d: &Drawing) -> P {
    let all = sizes(d.standard);
    let (_, long, short) = all.iter().find(|s| s.0 == d.paper).copied().unwrap_or(all[1]);
    if d.upright {
        [short, long]
    } else {
        [long, short]
    }
}

/// The border the drawing stays within. A sheet by ISO 5457 keeps a filing margin at its left.
pub fn frame(d: &Drawing) -> Rect {
    let [w, h] = page(d);
    match d.standard {
        Standard::Iso => Rect([20.0, 10.0, w - 10.0, h - 10.0]),
        Standard::Ansi => Rect([12.7, 12.7, w - 12.7, h - 12.7]),
    }
}

/// How many fields the reference system has across and down.
pub fn zones(d: &Drawing) -> [usize; 2] {
    let pitch = if d.standard == Standard::Iso { 50.0 } else { 107.95 };
    page(d).map(|side| 2 * ((side / pitch / 2.0).round() as usize).max(1))
}

pub const TITLE_W: f64 = 180.0;
pub const TITLE_H: f64 = 40.0;

pub fn title_block(d: &Drawing) -> Rect {
    let [l, _, r, b] = frame(d).0;
    Rect([r - TITLE_W.min(r - l), b - TITLE_H, r, b])
}
