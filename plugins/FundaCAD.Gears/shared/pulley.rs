//! The maths of a toothed belt's pulley: every option checked, and the grooves as arcs and lines.
//! No kernel and no host calls, so the window's side can mount this file too.

use std::f64::consts::PI;

use crate::maths::{above_zero, not_below_zero, Bore, Edge, Read, Shaft, MIN_WALL, P2};

const MIN_TEETH: u32 = 10;
const MAX_TEETH: u32 = 200;
/// How much longer than the belt is wide the toothed part is, mm.
const BELT_PLAY: f64 = 1.0;
/// How thick a flange is at its rim, mm.
pub const FLANGE: f64 = 1.0;
/// The least of the outer circle that stays between two grooves, mm.
const LEAST_LAND: f64 = 0.01;

enum Flank {
    /// An arc of `radius` centered `past` the groove's middle, on the far side.
    Round { radius: f64, past: f64 },
    /// Straight, tangent to the floor, `mouth` apart where the two meet the outer circle.
    Straight { mouth: f64 },
}

/// One groove of a belt, its depth measured down from the outer circle.
struct Belt {
    pitch: f64,
    /// How far the belt's pitch line runs outside the teeth.
    pitch_line: f64,
    depth: f64,
    floor: f64,
    flank: Flank,
    lip: f64,
}

const GT2: Belt = Belt {
    pitch: 2.0,
    pitch_line: 0.254,
    depth: 0.7645,
    floor: 0.555,
    flank: Flank::Round { radius: 1.0, past: 0.4 },
    lip: 0.15,
};
const HTD3M: Belt =
    Belt { pitch: 3.0, pitch_line: 0.381, depth: 1.28, floor: 0.91, flank: Flank::Straight { mouth: 1.9 }, lip: 0.3 };
// A floor radius of 0.56 is a misprint some tables carry.
const HTD5M: Belt = Belt {
    pitch: 5.0,
    pitch_line: 0.5715,
    depth: 2.16,
    floor: 1.56,
    flank: Flank::Straight { mouth: 3.25 },
    lip: 0.48,
};

/// The right half of a groove whose middle is on +Y, from the outer circle down to its floor.
struct Groove {
    /// Where the lip leaves the outer circle, its middle, and where the flank starts.
    edge: P2,
    lip_mid: P2,
    lip_end: P2,
    /// The middle of a round flank.
    flank_mid: Option<P2>,
    floor_start: P2,
    floor_mid: P2,
}

fn on_arc(center: P2, radius: f64, toward: P2) -> P2 {
    let (x, y) = (toward.0 - center.0, toward.1 - center.1);
    let d = x.hypot(y);
    (center.0 + radius * x / d, center.1 + radius * y / d)
}

/// The middle of the shorter arc from `a` to `b`.
fn mid_arc(center: P2, radius: f64, a: P2, b: P2) -> P2 {
    on_arc(center, radius, ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0))
}

impl Belt {
    fn outer(&self, teeth: u32) -> f64 {
        f64::from(teeth) * self.pitch / (2.0 * PI) - self.pitch_line
    }

    /// `clearance` moves the outline outwards, the lip keeps its radius. None when no lip fits.
    fn groove(&self, teeth: u32, clearance: f64) -> Option<Groove> {
        let r = self.outer(teeth);
        let lip = self.lip;
        let floor = (0.0, r - self.depth + self.floor);
        let floor_radius = self.floor + clearance;
        // The lip's center is as far inside the outer circle as it is outside the flank.
        let ring = r - lip;
        let (center, lip_end, flank_mid, floor_start) = match self.flank {
            Flank::Round { radius, past } => {
                let c = (-past, floor.1 + ((radius - self.floor).powi(2) - past * past).sqrt());
                let big = radius + clearance;
                let d = c.0.hypot(c.1);
                let along = (d * d + ring * ring - (big + lip).powi(2)) / (2.0 * d);
                let aside = (ring * ring - along * along).sqrt();
                let u = (c.0 / d, c.1 / d);
                let center = (u.0 * along + u.1 * aside, u.1 * along - u.0 * aside);
                let end = on_arc(c, big, center);
                let k = big / (radius - self.floor);
                let start = (c.0 * (1.0 - k), c.1 + (floor.1 - c.1) * k);
                (center, end, Some(mid_arc(c, big, end, start)), start)
            }
            Flank::Straight { mouth } => {
                let m = (mouth / 2.0, (r * r - mouth * mouth / 4.0).sqrt() - floor.1);
                let n = m.1.atan2(m.0) - (self.floor / m.0.hypot(m.1)).acos();
                let n = (n.cos(), n.sin());
                let out = n.1 * floor.1 + floor_radius + lip;
                let up = (ring * ring - out * out).sqrt();
                let center = (n.0 * out - n.1 * up, n.1 * out + n.0 * up);
                let end = (center.0 - lip * n.0, center.1 - lip * n.1);
                (center, end, None, (floor_radius * n.0, floor.1 + floor_radius * n.1))
            }
        };
        let edge = on_arc((0.0, 0.0), r, center);
        let made = Groove {
            edge,
            lip_mid: mid_arc(center, lip, edge, lip_end),
            lip_end,
            flank_mid,
            floor_start,
            floor_mid: (0.0, floor.1 - floor_radius),
        };
        // Written so that a lip that fits nowhere, NaN by now, is no groove either.
        (made.edge.1.is_finite() && made.floor_mid.1 > 0.0).then_some(made)
    }

    /// The angle of the outer circle left on one side of the tooth, None when the grooves meet.
    fn half_land(&self, teeth: u32, clearance: f64) -> Option<(Groove, f64)> {
        let g = self.groove(teeth, clearance)?;
        let land = PI / f64::from(teeth) - g.edge.0.atan2(g.edge.1);
        (2.0 * land * self.outer(teeth) >= LEAST_LAND).then_some((g, land))
    }

    fn meets(&self, teeth: u32, clearance: f64) -> String {
        let (mut fits, mut not) = (0.0, clearance);
        for _ in 0..60 {
            let mid = (fits + not) / 2.0;
            if self.half_land(teeth, mid).is_some() {
                fits = mid;
            } else {
                not = mid;
            }
        }
        let most = (fits * 100.0 + 1e-6).floor() / 100.0;
        let more = (teeth..=MAX_TEETH)
            .find(|n| self.half_land(*n, clearance).is_some())
            .map_or(String::new(), |n| format!(", or use {n} teeth or more"));
        format!("the grooves meet, set the clearance to {most} or less{more}")
    }
}

pub struct Hub {
    pub radius: f64,
    pub height: f64,
}

pub struct Pulley {
    pub teeth: u32,
    pub pitch_radius: f64,
    /// Across the teeth.
    pub outer: f64,
    /// Down to the grooves' floors.
    pub root: f64,
    /// The toothed part's length.
    pub length: f64,
    pub bottom: bool,
    pub top: bool,
    /// How far a flange stands out past the teeth, 0 without one.
    pub flange: f64,
    pub hub: Option<Hub>,
    groove: Groove,
    half_land: f64,
}

/// A pulley step and its hole, refused when either cannot be built.
pub fn read(f: &impl Read) -> Result<(Pulley, Shaft), String> {
    let p = Pulley::read(f)?;
    let shaft = Shaft::read(f)?;
    shaft.fits(p.root, "the pulley")?;
    shaft.bore.as_ref().map_or(Ok(()), |b| p.hub_fits(b))?;
    Ok((p, shaft))
}

impl Pulley {
    fn read(f: &impl Read) -> Result<Pulley, String> {
        let belt = match f.choice("belt", &["GT2", "HTD3M", "HTD5M"])? {
            "HTD3M" => HTD3M,
            "HTD5M" => HTD5M,
            _ => GT2,
        };
        let teeth = f.num("teeth", 20.0)?;
        if (teeth - teeth.round()).abs() > 1e-9 || !teeth.is_finite() {
            return Err("the pulley must be a whole number of teeth".into());
        }
        if teeth.round() < f64::from(MIN_TEETH) || teeth.round() > f64::from(MAX_TEETH) {
            return Err(format!("the pulley must have {MIN_TEETH} to {MAX_TEETH} teeth"));
        }
        let teeth = teeth.round() as u32;
        let width = f.num("beltWidth", 6.0)?;
        above_zero("belt width", width)?;
        let clearance = f.num("clearance", 0.1)?;
        not_below_zero("clearance", clearance)?;
        let (bottom, top) = match f.choice("flange", &["both", "bottom", "top", "none"])? {
            "bottom" => (true, false),
            "top" => (false, true),
            "none" => (false, false),
            _ => (true, true),
        };
        let flange = if bottom || top { f.num("flangeHeight", 1.0)? } else { 0.0 };
        if bottom || top {
            above_zero("flange height", flange)?;
        }
        let height = f.num("hubHeight", 0.0)?;
        not_below_zero("hub height", height)?;
        let hub = if height > 0.0 {
            let diameter = f.num("hubDiameter", 12.0)?;
            above_zero("hub diameter", diameter)?;
            Some(Hub { radius: diameter / 2.0, height })
        } else {
            None
        };
        let (groove, half_land) = belt.half_land(teeth, clearance).ok_or_else(|| belt.meets(teeth, clearance))?;
        Ok(Pulley {
            teeth,
            pitch_radius: f64::from(teeth) * belt.pitch / (2.0 * PI),
            outer: belt.outer(teeth),
            root: groove.floor_mid.1,
            length: width + BELT_PLAY,
            bottom,
            top,
            flange,
            hub,
            groove,
            half_land,
        })
    }

    /// Where the teeth start, above the lower flange.
    pub fn teeth_from(&self) -> f64 {
        if self.bottom {
            FLANGE
        } else {
            0.0
        }
    }

    /// Where the hub starts. The upper flange widens at 45 degrees up to its rim.
    pub fn hub_from(&self) -> f64 {
        self.teeth_from() + self.length + if self.top { self.flange + FLANGE } else { 0.0 }
    }

    pub fn height(&self) -> f64 {
        self.hub_from() + self.hub.as_ref().map_or(0.0, |h| h.height)
    }

    /// Refuses a hole that leaves too little of the hub.
    fn hub_fits(&self, bore: &Bore) -> Result<(), String> {
        match &self.hub {
            Some(h) if h.radius - bore.radius < MIN_WALL - 1e-9 => {
                let least = (2.0 * (bore.radius + MIN_WALL) * 100.0 - 1e-6).ceil() / 100.0;
                Err(format!("the bore leaves the hub less than {MIN_WALL} mm, make the hub {least} mm wide or more"))
            }
            _ => Ok(()),
        }
    }

    /// The toothed section around the origin, counterclockwise, the first groove on +X.
    pub fn outline(&self) -> Vec<Edge> {
        let g = &self.groove;
        let step = 2.0 * PI / f64::from(self.teeth);
        let mut edges = Vec::new();
        for k in 0..self.teeth {
            let (sin, cos) = (step * f64::from(k)).sin_cos();
            let right = |p: P2| (p.1 * cos + p.0 * sin, p.1 * sin - p.0 * cos);
            let left = |p: P2| right((-p.0, p.1));
            let flank = |a: P2, b: P2, mid: Option<P2>| match mid {
                Some(m) => Edge::Arc(a, m, b),
                None => Edge::Line(a, b),
            };
            edges.push(Edge::Arc(right(g.edge), right(g.lip_mid), right(g.lip_end)));
            edges.push(flank(right(g.lip_end), right(g.floor_start), g.flank_mid.map(right)));
            edges.push(Edge::Arc(right(g.floor_start), right(g.floor_mid), left(g.floor_start)));
            edges.push(flank(left(g.floor_start), left(g.lip_end), g.flank_mid.map(left)));
            edges.push(Edge::Arc(left(g.lip_end), left(g.lip_mid), left(g.edge)));
            let mid = step * (f64::from(k) + 0.5);
            let on = |a: f64| (self.outer * a.cos(), self.outer * a.sin());
            edges.push(Edge::Arc(on(mid - self.half_land), on(mid), on(mid + self.half_land)));
        }
        edges
    }
}
