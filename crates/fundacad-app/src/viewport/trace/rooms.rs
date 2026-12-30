//! The environments a traced model reflects, FundaCAD 1's environments.ts rooms seen from the origin, with the
//! viewport's hemisphere light folded in as FundaCAD 1's traceEnvironment does.

use fundacad_tracer::env::{self, Environment, Up};
use std::f32::consts::PI;

pub const WIDTH: u32 = 512;
pub const HEIGHT: u32 = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Room {
    #[default]
    Studio,
    Softbox,
    Warm,
    Dusk,
    Bright,
    /// Flat in the UI: the hemisphere alone.
    None,
}

impl Room {
    pub const ALL: [Room; 6] = [Room::Studio, Room::Softbox, Room::Warm, Room::Dusk, Room::Bright, Room::None];

    pub fn id(self) -> &'static str {
        match self {
            Room::Studio => "studio",
            Room::Softbox => "softbox",
            Room::Warm => "warm",
            Room::Dusk => "dusk",
            Room::Bright => "bright",
            Room::None => "none",
        }
    }

    /// The i18n key of its name; the hemisphere alone is called Flat.
    pub fn label_key(self) -> &'static str {
        match self {
            Room::None => "prefs.env.flat",
            r => match r.id() {
                "studio" => "prefs.env.studio",
                "softbox" => "prefs.env.softbox",
                "warm" => "prefs.env.warm",
                "dusk" => "prefs.env.dusk",
                _ => "prefs.env.bright",
            },
        }
    }
}

pub const HEMI_SKY: u32 = 0xbfd4ff;
pub const HEMI_GROUND: u32 = 0x202428;
pub const HEMI_INTENSITY: f32 = 0.6;
/// FundaCAD 1's HEMI_UP, three's default light position, kept so both apps light alike.
pub const HEMI_UP: [f32; 3] = [0.0, 1.0, 0.0];

pub fn linear(hex: u32) -> [f32; 3] {
    let c = |s: u32| {
        let v = ((hex >> s) & 0xff) as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    [c(16), c(8), c(0)]
}

struct Panel {
    pos: [f32; 3],
    size: [f32; 3],
    color: u32,
    intensity: f32,
}

const ROOM: f32 = 10.0;

fn spec(room: Room) -> Option<(u32, f32, &'static [Panel])> {
    const fn p(pos: [f32; 3], size: [f32; 3], color: u32, intensity: f32) -> Panel {
        Panel { pos, size, color, intensity }
    }
    const SOFTBOX: [Panel; 3] = [
        p([-4.0, -3.0, 8.0], [10.0, 10.0, 0.2], 0xffffff, 9.0),
        p([6.0, 2.0, 1.0], [0.2, 8.0, 8.0], 0xdfe7f2, 1.1),
        p([0.0, 0.0, -8.0], [14.0, 14.0, 0.2], 0xffffff, 0.5),
    ];
    const WARM: [Panel; 3] = [
        p([4.0, -4.0, 7.0], [8.0, 8.0, 0.2], 0xffd9a0, 7.0),
        p([-6.0, 3.0, 2.0], [0.2, 9.0, 9.0], 0x9dbcff, 1.8),
        p([0.0, 0.0, -8.0], [14.0, 14.0, 0.2], 0xffe6c4, 0.4),
    ];
    const DUSK: [Panel; 2] =
        [p([0.0, 8.0, 3.0], [12.0, 0.2, 6.0], 0xd8e8ff, 14.0), p([-3.0, -6.0, 5.0], [5.0, 0.2, 5.0], 0xffc890, 1.2)];
    const BRIGHT: [Panel; 2] =
        [p([0.0, 0.0, 8.0], [14.0, 14.0, 0.2], 0xffffff, 3.4), p([-5.0, -5.0, 3.0], [6.0, 6.0, 0.2], 0xffffff, 1.2)];
    match room {
        Room::Softbox => Some((0x0b0d10, 0.35, &SOFTBOX)),
        Room::Warm => Some((0x14120f, 0.5, &WARM)),
        Room::Dusk => Some((0x05060a, 0.25, &DUSK)),
        Room::Bright => Some((0xf2f4f7, 1.15, &BRIGHT)),
        Room::Studio | Room::None => None,
    }
}

/// The entry distance of a ray from the origin into a box, None when it misses.
fn hit_box(dir: [f32; 3], centre: [f32; 3], half: [f32; 3]) -> Option<f32> {
    let (mut t0, mut t1) = (0.0f32, f32::INFINITY);
    for k in 0..3 {
        let (lo, hi) = (centre[k] - half[k], centre[k] + half[k]);
        if dir[k].abs() < 1e-9 {
            if 0.0 < lo || 0.0 > hi {
                return None;
            }
            continue;
        }
        let (a, b) = (lo / dir[k], hi / dir[k]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    (t0 <= t1 && t1 > 0.0).then_some(t0)
}

fn scale(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| v * k)
}

/// A built room's radiance along `dir`, Z up: the nearest emissive panel, else the walls.
fn built(dir: [f32; 3], wall: u32, wall_intensity: f32, panels: &[Panel]) -> [f32; 3] {
    let mut best = (f32::INFINITY, scale(linear(wall), wall_intensity));
    for p in panels {
        let half = p.size.map(|s| s * 0.5);
        if let Some(t) = hit_box(dir, p.pos, half).filter(|t| *t < best.0 && *t < ROOM * 3.0) {
            best = (t, scale(linear(p.color), p.intensity));
        }
    }
    best.1
}

/// Note: an approximation of three's RoomEnvironment, which FundaCAD 1 rendered with WebGL: its emissive light boxes
/// and the white room lit by its point light, Y up as three has it, without the six grey boxes' occlusion.
fn studio(dir: [f32; 3]) -> [f32; 3] {
    const LIGHTS: [([f32; 3], [f32; 3], f32); 6] = [
        ([-16.116, 14.37, 8.208], [0.1, 2.428, 2.739], 50.0),
        ([-16.109, 18.021, -8.207], [0.1, 2.425, 2.751], 50.0),
        ([14.904, 12.198, -1.832], [0.15, 4.265, 6.331], 17.0),
        ([-0.462, 8.89, 14.52], [4.38, 5.441, 0.088], 43.0),
        ([3.235, 11.486, -12.541], [2.5, 2.0, 0.1], 20.0),
        ([0.0, 20.0, 0.0], [1.0, 0.1, 1.0], 100.0),
    ];
    let mut best = f32::INFINITY;
    let mut out = None;
    for (pos, size, k) in LIGHTS {
        if let Some(t) = hit_box(dir, pos, size.map(|s| s * 0.5)).filter(|t| *t < best) {
            best = t;
            out = Some([k; 3]);
        }
    }
    if let Some(c) = out {
        return c;
    }
    let centre = [-0.757, 13.219, 0.717];
    let half = [31.713 * 0.5, 28.305 * 0.5, 28.591 * 0.5];
    // From inside the room the exit distance is the wall hit.
    let mut t = f32::INFINITY;
    let mut normal = [0.0; 3];
    for k in 0..3 {
        if dir[k].abs() < 1e-9 {
            continue;
        }
        let wall = if dir[k] > 0.0 { centre[k] + half[k] } else { centre[k] - half[k] };
        let tk = wall / dir[k];
        if tk > 0.0 && tk < t {
            t = tk;
            normal = [0.0; 3];
            normal[k] = -dir[k].signum();
        }
    }
    if !t.is_finite() {
        return [0.0; 3];
    }
    let p = dir.map(|v| v * t);
    let light = [0.418, 16.199, 0.3];
    let l = [light[0] - p[0], light[1] - p[1], light[2] - p[2]];
    let d = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt().max(1e-3);
    let cos = ((normal[0] * l[0] + normal[1] * l[1] + normal[2] * l[2]) / d).max(0.0);
    let cutoff = (1.0 - (d / 28.0).powi(4)).clamp(0.0, 1.0).powi(2);
    [900.0 * cos * cutoff / (d * d) / PI; 3]
}

/// The hemisphere light as radiance: irradiance I times colour is radiance I times colour over pi on its half.
pub fn hemi_at(dir: [f32; 3]) -> [f32; 3] {
    let k = HEMI_INTENSITY / PI;
    let up = dir[0] * HEMI_UP[0] + dir[1] * HEMI_UP[1] + dir[2] * HEMI_UP[2];
    let w = up * 0.5 + 0.5;
    let (sky, ground) = (linear(HEMI_SKY), linear(HEMI_GROUND));
    [0, 1, 2].map(|i| (ground[i] + (sky[i] - ground[i]) * w) * k)
}

/// What Realtime's surfaces mirror: the hemisphere only lights them, as FundaCAD 1's does, or every colour wears a pale
/// sheen. The Flat room is nothing but the hemisphere, so it keeps it.
pub fn mirrored(room: Room, dir: [f32; 3]) -> [f32; 3] {
    match room {
        Room::None => hemi_at(dir),
        _ => panels(room, dir),
    }
}

/// The room's radiance along a world direction, the hemisphere included.
pub fn radiance(room: Room, dir: [f32; 3]) -> [f32; 3] {
    let (base, h) = (panels(room, dir), hemi_at(dir));
    [base[0] + h[0], base[1] + h[1], base[2] + h[2]]
}

fn panels(room: Room, dir: [f32; 3]) -> [f32; 3] {
    match room {
        Room::None => [0.0; 3],
        Room::Studio => studio(dir),
        _ => {
            let (wall, k, panels) = spec(room).expect("a built room");
            built(dir, wall, k, panels)
        }
    }
}

pub fn environment(room: Room) -> Environment {
    let key = format!("{}|hemi", room.id());
    Environment::from_rgb(&key, WIDTH, HEIGHT, Up::Z, |col, row| {
        let dir = env::direction(Up::Z, (col as f32 + 0.5) / WIDTH as f32, (row as f32 + 0.5) / HEIGHT as f32);
        radiance(room, dir)
    })
}
