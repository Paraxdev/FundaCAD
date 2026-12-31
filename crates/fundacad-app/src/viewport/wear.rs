//! The Material tab's Wear section: a finish worn off along the outer edges and dirt left in the inner corners. It
//! is kept in flat keys of the material's entry and drawn as instructions after the material's own node program.

use serde_json::{json, Map, Value};

use super::look;
use super::material::{self, Doc};
use super::shader_program::{vectors::AT, Program, CONST, EDGE, NEAR, NOISE, OVER, OVER_FINISH, SEGMENT};

#[cfg(test)]
#[path = "wear_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slide {
    Amount,
    Width,
    Breakup,
    Metal,
    Roughness,
    Dirt,
}

impl Slide {
    pub const ALL: [Slide; 6] =
        [Slide::Amount, Slide::Width, Slide::Breakup, Slide::Metal, Slide::Roughness, Slide::Dirt];

    /// The document key.
    pub fn key(self) -> &'static str {
        match self {
            Slide::Amount => "wearAmount",
            Slide::Width => "wearWidth",
            Slide::Breakup => "wearBreakup",
            Slide::Metal => "wearMetalness",
            Slide::Roughness => "wearRoughness",
            Slide::Dirt => "dirtAmount",
        }
    }

    pub fn default(self) -> f32 {
        match self {
            Slide::Amount | Slide::Dirt => 0.0,
            Slide::Width => 1.0,
            Slide::Metal => 0.6,
            Slide::Breakup => 0.5,
            Slide::Roughness => 0.35,
        }
    }

    /// The width in mm.
    pub fn range(self) -> (f32, f32) {
        if self == Slide::Width {
            (0.1, 10.0)
        } else {
            (0.0, 1.0)
        }
    }

    pub fn of(self, w: &Wear) -> f32 {
        w.slides[self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// What the worn edge shows.
    Under,
    Dirt,
}

impl Tone {
    pub fn key(self) -> &'static str {
        match self {
            Tone::Under => "wearColor",
            Tone::Dirt => "dirtColor",
        }
    }

    pub fn default(self) -> u32 {
        match self {
            Tone::Under => 0xb4b8bc,
            Tone::Dirt => 0x2e261d,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wear {
    slides: [f32; 6],
    pub under: u32,
    pub dirt: u32,
}

impl Wear {
    pub fn of(m: &Map<String, Value>) -> Wear {
        let tone = |t: Tone| m.get(t.key()).and_then(material::as_hex).unwrap_or(t.default());
        Wear {
            slides: Slide::ALL.map(|s| material::ranged(m, s.key(), s.default(), s.range())),
            under: tone(Tone::Under),
            dirt: tone(Tone::Dirt),
        }
    }

    pub fn worn(&self) -> bool {
        Slide::Amount.of(self) > 0.0
    }

    pub fn dirty(&self) -> bool {
        Slide::Dirt.of(self) > 0.0
    }

    /// `p` with the wear drawn over what it gives the surface, `p` itself without any. The program's registers are
    /// all free once its last instruction ran.
    pub fn over(&self, p: Program) -> Program {
        if !(self.worn() || self.dirty()) {
            return p;
        }
        let [amount, width, breakup, metal, rough, dirt] = self.slides;
        let mut rows = p.0.to_vec();
        let moved = rows.iter().skip(1).step_by(2).any(|h| h[0] == AT);
        let mut op = |h: [f32; 4], k: [f32; 4]| {
            rows.extend([h, k]);
            rows[0][0] += 1.0;
        };
        let (noise, chips, mask) = (0.0, 1.0, 2.0);
        op([NEAR, 0.0, 0.0, 0.0], [0.0; 4]);
        if breakup > 0.0 {
            if moved {
                op([AT, 0.0, 0.0, 0.0], [0.0; 4]);
            }
            op([NOISE, noise, 0.0, 0.0], [(1.2 * width).max(0.2), 3.0, 0.6, 0.0]);
            op([CONST, chips, 0.0, 0.0], [0.0; 4]);
            let start = 0.6 - 0.4 * amount.max(dirt);
            op([SEGMENT, chips, noise, start], [1.0, 1.0, 1.0, start + 0.3]);
        } else {
            op([CONST, chips, 0.0, 0.0], [1.0; 4]);
        }
        if self.worn() {
            let [r, g, b, _] = look::linear(self.under, 1.0);
            let shown = (4.0 * amount).min(1.0);
            // Less wear is narrower, and a round still counts by the full width.
            let less = (1.0 - amount) * (1.0 - breakup);
            op([EDGE, mask, chips, less], [width, 0.35, 0.0, breakup]);
            op([OVER, 0.0, mask, 0.0], [r, g, b, shown]);
            op([OVER_FINISH, 0.0, mask, 0.0], [rough, metal, 0.0, shown]);
        }
        if self.dirty() {
            let [r, g, b, _] = look::linear(self.dirt, 1.0);
            op([EDGE, mask, chips, 0.0], [width * (1.0 + dirt), 1.0, 1.0, 0.5 * breakup]);
            op([OVER, 0.0, mask, 0.0], [r, g, b, dirt]);
        }
        Program(rows.into(), p.1, p.2)
    }
}

/// Writes one slider, a value at its default leaving the entry.
pub fn set(doc: &mut Doc, material: &str, slide: Slide, v: f32) -> Result<(), String> {
    let (lo, hi) = slide.range();
    let v = (f64::from(v.clamp(lo, hi)) * 100.0).round() / 100.0;
    material::set_key(doc, material, slide.key(), ((v as f32) != slide.default()).then(|| material::number(v)))
}

pub fn set_tone(doc: &mut Doc, material: &str, tone: Tone, rgb: u32) -> Result<(), String> {
    let v = (rgb != tone.default()).then(|| json!(format!("#{:06x}", rgb & 0xff_ffff)));
    material::set_key(doc, material, tone.key(), v)
}
