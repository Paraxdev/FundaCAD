//! The maths of a bearing printed in one go: every size checked, the rings' profiles and the rollers' places.
//! No kernel and no host calls, so the window's side can mount this file too.

use std::f64::consts::{PI, SQRT_2};

use crate::maths::{above_zero, not_below_zero, Read, MIN_WALL, P2};

const MIN_ROLLERS: u32 = 6;
/// Keeps the build to a few seconds.
const MAX_ROLLERS: u32 = 200;
const MIN_ROLLER_RADIUS: f64 = 1.0;
const MAX_LIP: f64 = 0.8;
/// The lip must be more than this many clearances. A ring pushed aside opens the far side by two of them, and
/// square to its slope the ring's own lip is sqrt(2) - 1 shorter than the roller's.
const HOLD: f64 = SQRT_2 + 1.0;

pub struct Bearing {
    pub height: f64,
    /// The hole's own radius, clearance and all.
    pub hole: f64,
    pub outer: f64,
    /// Where the rings' faces around the rollers stand.
    inner_race: f64,
    outer_race: f64,
    /// The circle the rollers' middles are on.
    pub circle: f64,
    pub roller: f64,
    /// How far a roller tapers in at each end, and over which height.
    pub lip: f64,
    /// The same of a ring, whose slope is `clearance` away from the roller's.
    ring_lip: f64,
    pub count: u32,
}

fn up(v: f64) -> f64 {
    (v * 100.0 - 1e-6).ceil() / 100.0
}

fn down(v: f64) -> f64 {
    (v * 100.0 + 1e-6).floor() / 100.0
}

impl Bearing {
    pub fn read(f: &impl Read) -> Result<Bearing, String> {
        let bore = f.num("bore", 8.0)?;
        above_zero("bore", bore)?;
        let outside = f.num("outer", 22.0)?;
        above_zero("outside diameter", outside)?;
        let height = f.num("height", 7.0)?;
        above_zero("height", height)?;
        let wall = f.num("wall", 1.6)?;
        above_zero("wall", wall)?;
        let clearance = f.num("clearance", 0.2)?;
        above_zero("clearance", clearance)?;
        let bore_clearance = f.num("boreClearance", 0.2)?;
        not_below_zero("bore clearance", bore_clearance)?;

        let least = MIN_WALL + bore_clearance / 2.0;
        if wall < least - 1e-9 {
            let least = up(least);
            return Err(format!(
                "the bore leaves the inner ring less than {MIN_WALL} mm, set the wall to {least} mm or more"
            ));
        }
        let inner_race = bore / 2.0 + wall;
        let across = |roller: f64| 2.0 * (inner_race + 2.0 * (roller + clearance) + wall);
        let roller = (outside - across(0.0)) / 4.0;
        if roller < MIN_ROLLER_RADIUS - 1e-9 {
            let least = up(across(MIN_ROLLER_RADIUS));
            return Err(format!("there is no room for the rollers, make the outside diameter {least} mm or more"));
        }
        let circle = inner_race + clearance + roller;
        let count = (PI / ((roller + clearance / 2.0) / circle).asin() + 1e-9).floor();
        if count < f64::from(MIN_ROLLERS) {
            // Six touch when their radius is the inner race's.
            let fix = if inner_race < MIN_ROLLER_RADIUS {
                format!("make the bore {} mm or more", up(2.0 * (MIN_ROLLER_RADIUS - wall)))
            } else {
                format!("make the outside diameter {} mm or less", down(across(inner_race)))
            };
            return Err(format!("only {count} rollers fit and a bearing needs {MIN_ROLLERS}, {fix}"));
        }
        if count > f64::from(MAX_ROLLERS) {
            let s = (PI / f64::from(MAX_ROLLERS + 1)).sin();
            let thick = ((inner_race + clearance) * s - clearance / 2.0) / (1.0 - s);
            let least = up(across(thick) + 0.005);
            return Err(format!(
                "a bearing can have at most {MAX_ROLLERS} rollers, make the outside diameter {least} mm or more"
            ));
        }
        let lip = MAX_LIP.min(roller / 2.0).min(height / 4.0);
        if lip <= HOLD * clearance + 1e-9 {
            return Err(too_loose(clearance, roller, height));
        }
        Ok(Bearing {
            height,
            hole: (bore + bore_clearance) / 2.0,
            outer: outside / 2.0,
            inner_race,
            outer_race: outside / 2.0 - wall,
            circle,
            roller,
            lip,
            ring_lip: lip - (SQRT_2 - 1.0) * clearance,
            count: count as u32,
        })
    }

    /// A ring's section as radius and height, its slopes lean over the rollers' tapered ends.
    fn ring(&self, back: f64, race: f64) -> [P2; 6] {
        let (h, l) = (self.height, self.ring_lip);
        let edge = if back > race { race - l } else { race + l };
        [(back, 0.0), (edge, 0.0), (race, l), (race, h - l), (edge, h), (back, h)]
    }

    pub fn outer_ring(&self) -> [P2; 6] {
        self.ring(self.outer, self.outer_race)
    }

    pub fn inner_ring(&self) -> [P2; 6] {
        self.ring(self.hole, self.inner_race)
    }

    /// Half a roller's section, around its own middle.
    pub fn roller_profile(&self) -> [P2; 6] {
        let (h, l, r) = (self.height, self.lip, self.roller);
        [(0.0, 0.0), (r - l, 0.0), (r, l), (r, h - l), (r - l, h), (0.0, h)]
    }

    /// Where the rollers stand, the first on +X.
    pub fn places(&self) -> impl Iterator<Item = P2> + '_ {
        (0..self.count).map(|k| {
            let (sin, cos) = (2.0 * PI * f64::from(k) / f64::from(self.count)).sin_cos();
            (self.circle * cos, self.circle * sin)
        })
    }
}

/// A lower clearance also makes the rollers thicker and their lip with them.
fn too_loose(clearance: f64, roller: f64, height: f64) -> String {
    let most = (MAX_LIP / HOLD).min((roller + clearance) / (2.0 * HOLD + 1.0));
    let most = down(most - 2e-8);
    let mut fixes = Vec::new();
    if clearance > most {
        fixes.push(format!("set the clearance to {most} mm or less"));
    }
    let tall = 4.0 * HOLD * clearance.min(most);
    if height <= tall + 1e-8 {
        fixes.push(format!("make the bearing {} mm tall or more", up(tall + 2e-6)));
    }
    format!("the rollers would fall out, {}", fixes.join(" and "))
}
