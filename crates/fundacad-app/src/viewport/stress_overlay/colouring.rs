//! The Stress colours' look, FundaCAD 1's ui/stressLook.ts and the ramps of ui/stress.ts, kept across documents and
//! sessions.

#[cfg(test)]
#[path = "colouring_tests.rs"]
mod tests;

use crate::settings;

const RAMP_KEY: &str = "stress.colourMap";
const BANDS_KEY: &str = "stress.bands";
/// Every second edge lands on the 25, 50 and 75 percent marks.
pub const BANDS: usize = 8;

const fn rgb(hex: u32) -> [f32; 3] {
    [(hex >> 16 & 0xff) as f32 / 255., (hex >> 8 & 0xff) as f32 / 255., (hex & 0xff) as f32 / 255.]
}

// Viridis. Rainbow falls in lightness and merges green with orange for colour blind viewers, it stays as a choice.
const PERCEPTUAL: [[f32; 3]; 9] = [
    rgb(0x440154),
    rgb(0x472d7b),
    rgb(0x3b528b),
    rgb(0x2c728e),
    rgb(0x21918c),
    rgb(0x28ae80),
    rgb(0x5ec962),
    rgb(0xaddc30),
    rgb(0xfde725),
];
const RAINBOW: [[f32; 3]; 5] = [rgb(0x0000ff), rgb(0x00ffff), rgb(0x00ff00), rgb(0xffff00), rgb(0xff0000)];
const GREYSCALE: [[f32; 3]; 2] = [rgb(0x262626), rgb(0xf2f2f2)];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ramp {
    #[default]
    Perceptual,
    Rainbow,
    Greyscale,
}

impl Ramp {
    pub const ALL: [Ramp; 3] = [Ramp::Perceptual, Ramp::Rainbow, Ramp::Greyscale];

    pub fn id(self) -> &'static str {
        match self {
            Ramp::Perceptual => "perceptual",
            Ramp::Rainbow => "rainbow",
            Ramp::Greyscale => "greyscale",
        }
    }

    pub fn parse(id: &str) -> Option<Ramp> {
        Ramp::ALL.into_iter().find(|r| r.id() == id)
    }

    /// The label's i18n key.
    pub fn key(self) -> &'static str {
        match self {
            Ramp::Perceptual => "stress.legend.perceptual",
            Ramp::Rainbow => "stress.legend.rainbow",
            Ramp::Greyscale => "stress.legend.greyscale",
        }
    }

    /// In sRGB, evenly spaced from low to high.
    fn stops(self) -> &'static [[f32; 3]] {
        match self {
            Ramp::Perceptual => &PERCEPTUAL,
            Ramp::Rainbow => &RAINBOW,
            Ramp::Greyscale => &GREYSCALE,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Colouring {
    pub ramp: Ramp,
    pub bands: bool,
}

impl Colouring {
    pub fn saved() -> Self {
        let ramp = settings::read::<String>(RAMP_KEY).and_then(|id| Ramp::parse(&id)).unwrap_or_default();
        Self { ramp, bands: settings::read(BANDS_KEY).unwrap_or(false) }
    }

    pub fn save(self) {
        settings::write(RAMP_KEY, &self.ramp.id());
        settings::write(BANDS_KEY, &self.bands);
    }

    /// sRGB 0..1 for a value 0..1 along the scale, clamped, NaN reading as 0. Banded, its band's middle colour.
    pub fn at(self, t: f64) -> [f32; 3] {
        let mut c = if t.is_finite() { t.clamp(0., 1.) } else { 0. };
        if self.bands {
            let n = BANDS as f64;
            c = ((c * n).floor().min(n - 1.) + 0.5) / n;
        }
        let stops = self.ramp.stops();
        let x = c as f32 * (stops.len() - 1) as f32;
        let i = (x.floor() as usize).min(stops.len() - 2);
        let f = x - i as f32;
        let (a, b) = (stops[i], stops[i + 1]);
        [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * f)
    }

    /// One sRGB triple per value over [min, max]. A flat field is all the low colour rather than a division by zero.
    pub fn colours(self, values: &[f64], min: f64, max: f64) -> Vec<[f32; 3]> {
        let span = max - min;
        values.iter().map(|&v| self.at(if span > 0. { (v - min) / span } else { 0. })).collect()
    }

    /// The legend bar's equal width pieces, low to high, each a gradient between its two ends.
    pub fn legend(self) -> Vec<[[f32; 3]; 2]> {
        if self.bands {
            return (0..BANDS).map(|i| [self.at((i as f64 + 0.5) / BANDS as f64); 2]).collect();
        }
        let stops = self.ramp.stops();
        stops.windows(2).map(|w| [w[0], w[1]]).collect()
    }
}
