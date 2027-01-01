//! The Render workspace's realtime light, after FundaCAD 1's lightRig.ts and contactShadow.ts: the chosen room's
//! light on the bodies, the key light's cast shadow and the shadow catcher floor under the model.

#[cfg(test)]
#[path = "studio_look_tests.rs"]
mod tests;

use glam::{Mat4, Vec2, Vec3};
use std::sync::OnceLock;

use super::trace::rooms::{self, Room};

/// lightRig.ts KEY_INTENSITY and FILL_INTENSITY at brightness 1, white as FundaCAD 1 has them in every room.
pub const KEY_INTENSITY: f32 = 2.0;
pub const FILL_INTENSITY: f32 = 0.6;
/// lightRig.ts FILL_DIRECTION before it is made a unit vector.
pub const FILL_DIRECTION: [f32; 3] = [-50.0, 40.0, 20.0];
/// scene.ts key.shadow.mapSize.
pub const KEY_MAP: u32 = 2048;
/// The contact bake's side; FundaCAD 1 bakes 512 and blurs it, the floor's wide taps stand in for the blur.
pub const CONTACT_MAP: u32 = 256;
/// contactShadow.ts EXTENT_SCALE, MIN_EXTENT, REACH and DARKNESS.
pub const EXTENT_SCALE: f32 = 1.6;
pub const MIN_EXTENT: f32 = 1.0;
pub const REACH: f32 = 0.3;
pub const DARKNESS: f32 = 0.65;
/// How far the floor's contact taps reach, in contact texels.
const CONTACT_BLUR_TEXELS: f32 = 8.0;

/// What the Realtime look adds to a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StudioLook {
    pub room: Room,
    /// An imported panorama lights in place of the room, on its own as FundaCAD 1's hdrAlone: no key and no fill.
    pub pano: Option<super::panorama::PanoLook>,
    /// The room's turn in degrees, a panorama carries its own.
    pub turn: f32,
    /// The environment shows behind the model.
    pub behind: bool,
    /// Toward the key light, all 0 for the environment alone without key and fill.
    pub key: [f32; 3],
    pub shadows: bool,
    pub floor: bool,
    /// Where the floor lies instead of under the model.
    pub placed: Option<Place>,
    /// renderPrefs.ts bloom, the slider's 0 to 1.
    pub bloom: f32,
    pub refraction: super::refract::Refraction,
    /// The Render workspace's occlusion, bounced light, reflections and settling frames, which the Model workspace
    /// leaves out so an edit stays quick.
    pub rich: bool,
}

impl StudioLook {
    /// Degrees the environment is turned.
    pub fn env_turn(&self) -> f32 {
        match self.pano.filter(|p| super::panorama::held(p.id).is_some()) {
            Some(p) => p.turn,
            None => self.turn,
        }
    }
}

/// contactShadow.ts CatcherPlane: a square under the model's footprint, on its lowest point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    pub centre: [f32; 2],
    pub z: f32,
    pub extent: f32,
    /// The model's height above the floor.
    pub height: f32,
}

impl Floor {
    /// contactShadow.ts: no further up than the model reaches, so a flat part's top face does not darken its own floor.
    pub fn reach(self) -> f32 {
        self.height.min(self.extent * REACH).max(1e-3)
    }

    /// How far around a floor point [`floor_sky_occlusion`] looks for bodies hiding its sky.
    pub fn sky_reach(self) -> f32 {
        self.height.clamp(self.extent * 0.05, self.extent * 0.5)
    }
}

/// The sky bake's directions and steps along each, shadow.wgsl SKY_DIRS and SKY_STEPS.
pub const SKY_DIRS: usize = 32;
pub const SKY_STEPS: usize = 24;
/// The side of the baked floor sky map.
pub const SKY_MAP: u32 = 128;

/// The share of a cosine weighted sky that bodies hide from the floor at `p`, the CPU twin of shadow.wgsl's
/// `sky_hidden`. `under` gives the lowest and highest body over a floor point, None where there is none. A body over
/// a ring of the floor hides the elevations between its bottom seen across the ring's far edge and its top seen
/// across the near edge, d² / (d² + h²) being the light above elevation atan(h / d).
pub fn floor_sky_occlusion(p: Vec2, reach: f32, under: impl Fn(Vec2) -> Option<(f32, f32)>) -> f32 {
    if reach <= 0.0 {
        return 0.0;
    }
    let steps = SKY_STEPS as f32;
    let hidden: f32 = (0..SKY_DIRS)
        .map(|i| {
            let a = (i as f32 + 0.5) * std::f32::consts::TAU / SKY_DIRS as f32;
            let dir = Vec2::new(a.cos(), a.sin());
            let mut spans: Vec<(f32, f32)> = (0..SKY_STEPS)
                .filter_map(|k| {
                    let t = (k as f32 + 0.5) / steps;
                    let (low, top) = under(p + dir * t * t * reach)?;
                    let near = (k as f32 / steps).powi(2) * reach;
                    let far = ((k + 1) as f32 / steps).powi(2) * reach;
                    let s = near * near / (near * near + top * top + 1e-12);
                    let e = far * far / (far * far + low * low + 1e-12);
                    (e > s).then_some((s, e))
                })
                .collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut end = 0.0f32;
            spans
                .into_iter()
                .map(|(s, e)| {
                    let open = (e - s.max(end)).max(0.0);
                    end = end.max(e);
                    open
                })
                .sum::<f32>()
        })
        .sum();
    hidden / SKY_DIRS as f32
}

/// What the stored heights in the contact map are a share of, so they hold in any unit and any size.
pub fn height_scale(f: Floor) -> f32 {
    f.height.max(f.extent * 1e-3).max(1e-6)
}

/// contactShadow.ts catcherPlane for the model box `lo` to `hi`, None with no model.
pub fn floor_of(lo: Vec3, hi: Vec3) -> Option<Floor> {
    if !(lo.is_finite() && hi.is_finite()) || lo.cmpgt(hi).any() {
        return None;
    }
    let side = (hi.x - lo.x).max(hi.y - lo.y);
    Some(Floor {
        centre: [(lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5],
        z: lo.z,
        extent: (side * EXTENT_SCALE).max(MIN_EXTENT),
        height: (hi.z - lo.z).max(0.0),
    })
}

/// Where a floor the user placed lies, millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub centre: [f32; 2],
    pub z: f32,
    pub extent: f32,
}

/// The floor for the model box `lo` to `hi`, under it or where it was `placed`.
pub fn floor_at(lo: Vec3, hi: Vec3, placed: Option<Place>) -> Option<Floor> {
    let under = floor_of(lo, hi)?;
    Some(match placed {
        Some(p) => Floor { centre: p.centre, z: p.z, extent: p.extent, height: (hi.z - p.z).max(0.0) },
        None => under,
    })
}

/// The part of [`floor_at`] Realtime draws. Its shadow maps span the floor, so a placed one far larger than the model
/// would leave few texels for the shadow: it ends where the model is near no more.
pub fn floor_drawn(lo: Vec3, hi: Vec3, placed: Option<Place>) -> Option<Floor> {
    let f = floor_at(lo, hi, placed)?;
    let under = floor_of(lo, hi)?;
    let side = under.extent + 4.0 * f.height;
    if placed.is_none() || f.extent <= side {
        return Some(f);
    }
    let slack = (f.extent - side) * 0.5;
    let centre = [0, 1].map(|k| under.centre[k].clamp(f.centre[k] - slack, f.centre[k] + slack));
    Some(Floor { centre, extent: side, ..f })
}

fn corners(lo: Vec3, hi: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|i| {
        Vec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        )
    })
}

pub fn fit_points(lo: Vec3, hi: Vec3, floor: Option<Floor>) -> Vec<Vec3> {
    let mut points = corners(lo, hi).to_vec();
    if let Some(f) = floor {
        let h = f.extent * 0.5;
        let (lo, hi) =
            (Vec3::new(f.centre[0] - h, f.centre[1] - h, f.z), Vec3::new(f.centre[0] + h, f.centre[1] + h, f.z));
        points.extend_from_slice(&corners(lo, hi)[..4]);
    }
    points
}

/// The key light's orthographic view, fitted round the model box and the floor so neither is clipped and a small
/// part still gets a crisp shadow, as scene.ts frameKeyShadow. Also the world size of one shadow texel.
pub fn key_fit(lo: Vec3, hi: Vec3, floor: Option<Floor>, toward: Vec3) -> (Mat4, f32) {
    let (m, side, _) = ortho_fit(lo, hi, floor, toward);
    (m, side / KEY_MAP as f32)
}

/// [`key_fit`]'s view with the world side of the square it covers and the depth from its near plane to its far one.
pub fn ortho_fit(lo: Vec3, hi: Vec3, floor: Option<Floor>, toward: Vec3) -> (Mat4, f32, f32) {
    let dir = toward.try_normalize().unwrap_or(Vec3::Z);
    let points = fit_points(lo, hi, floor);
    let centre = (lo + hi) * 0.5;
    let radius = points.iter().map(|p| p.distance(centre)).fold(1e-3, f32::max);
    let up = if dir.z.abs() > 0.99 { Vec3::Y } else { Vec3::Z };
    let view = Mat4::look_at_rh(centre + dir * radius * 2.0, centre, up);
    let (mut min, mut max) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for p in &points {
        let v = view.transform_point3(*p);
        min = min.min(v);
        max = max.max(v);
    }
    let pad = radius * 0.02;
    let (near, far) = (-max.z - pad * 2.0, -min.z + pad * 2.0);
    let projection = Mat4::orthographic_rh(min.x - pad, max.x + pad, min.y - pad, max.y + pad, near, far);
    let side = (max.x - min.x).max(max.y - min.y) + pad * 2.0;
    (projection * view, side, far - near)
}

/// The contact bake's view: from the floor looking up, as far as the reach.
pub fn contact_fit(f: Floor) -> Mat4 {
    let h = f.extent * 0.5;
    let lift = f.extent * 1e-3;
    let eye = Vec3::new(f.centre[0], f.centre[1], f.z - lift);
    let view = Mat4::look_at_rh(eye, eye + Vec3::Z, Vec3::Y);
    Mat4::orthographic_rh(-h, h, -h, h, 0.0, f.height.max(f.reach()) + lift) * view
}

/// The nine real spherical harmonic basis functions at a unit direction.
pub fn sh_basis(d: Vec3) -> [f32; 9] {
    let (x, y, z) = (d.x, d.y, d.z);
    [
        0.282_095,
        0.488_603 * y,
        0.488_603 * z,
        0.488_603 * x,
        1.092_548 * x * y,
        1.092_548 * y * z,
        0.315_392 * (3.0 * z * z - 1.0),
        1.092_548 * x * z,
        0.546_274 * (x * x - y * y),
    ]
}

/// The mean radiance over the hemisphere round a normal, cosine weighted, as nine coefficients: three's diffuse
/// image light, irradiance times the Lambert 1/pi, for a radiance given along each world direction.
pub fn irradiance_sh(radiance: impl Fn(Vec3) -> [f32; 3]) -> [[f32; 3]; 9] {
    const COLS: usize = 64;
    const ROWS: usize = 32;
    let mut sh = [[0.0f32; 3]; 9];
    let (dt, dp) = (std::f32::consts::PI / ROWS as f32, std::f32::consts::TAU / COLS as f32);
    for r in 0..ROWS {
        let theta = (r as f32 + 0.5) * dt;
        let weight = theta.sin() * dt * dp;
        for c in 0..COLS {
            let phi = (c as f32 + 0.5) * dp;
            let d = Vec3::new(theta.sin() * phi.cos(), theta.sin() * phi.sin(), theta.cos());
            let l = radiance(d);
            for (k, y) in sh_basis(d).into_iter().enumerate() {
                for i in 0..3 {
                    sh[k][i] += l[i] * y * weight;
                }
            }
        }
    }
    // The cosine lobe's bands, pi, 2pi/3 and pi/4, over pi.
    let band = [1.0, 2.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0, 0.25, 0.25, 0.25, 0.25, 0.25];
    for (k, b) in band.into_iter().enumerate() {
        sh[k] = sh[k].map(|v| v * b);
    }
    sh
}

pub fn eval_sh(sh: &[[f32; 3]; 9], d: Vec3) -> [f32; 3] {
    let y = sh_basis(d);
    [0, 1, 2].map(|i| (0..9).map(|k| sh[k][i] * y[k]).sum())
}

/// The light of `sh` turned as [`super::panorama::uv`] turns a picture: azimuth a gets what a + `turn` had.
pub fn turned_sh(sh: [[f32; 3]; 9], turn: f32) -> [[f32; 3]; 9] {
    let mut out = sh;
    // Each pair's sine and cosine terms in the azimuth, and how many times they go round.
    for (sine, cosine, m) in [(1, 3, 1.0), (5, 7, 1.0), (4, 8, 2.0f32)] {
        let (s, c) = (m * turn.to_radians()).sin_cos();
        for i in 0..3 {
            out[cosine][i] = sh[cosine][i] * c + sh[sine][i] * s;
            out[sine][i] = sh[sine][i] * c - sh[cosine][i] * s;
        }
    }
    out
}

/// A room's diffuse light, the same radiance the tracer reflects, worked out once per room.
pub fn room_sh(room: Room) -> &'static [[f32; 3]; 9] {
    static ROOMS: OnceLock<Vec<[[f32; 3]; 9]>> = OnceLock::new();
    let all =
        ROOMS.get_or_init(|| Room::ALL.iter().map(|r| irradiance_sh(|d| rooms::radiance(*r, d.into()))).collect());
    let at = Room::ALL.iter().position(|r| *r == room).unwrap_or(0);
    &all[at]
}

/// The mean luminance a room sends from all directions.
pub fn room_mean(room: Room) -> f32 {
    let [r, g, b] = room_sh(room)[0].map(|v| v * sh_basis(Vec3::Z)[0]);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// The panorama's diffuse light, worked out again only when its look changes. None while it is not decoded.
pub fn pano_sh(look: super::panorama::PanoLook) -> Option<[[f32; 3]; 9]> {
    let look = look.unturned();
    // One for the view, one for an environment's tile and one for each of the two a material is shown in.
    static LAST: std::sync::Mutex<Vec<(super::panorama::PanoLook, [[f32; 3]; 9])>> = std::sync::Mutex::new(Vec::new());
    let of = |last: &[(super::panorama::PanoLook, _)]| last.iter().find(|(l, _)| *l == look).map(|(_, sh)| *sh);
    if let Some(sh) = of(&LAST.lock().unwrap_or_else(|e| e.into_inner())) {
        return Some(sh);
    }
    let held = super::panorama::held(look.id)?;
    let sh = irradiance_sh(|d| super::panorama::radiance(&held.light, look, d));
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    last.truncate(3);
    last.insert(0, (look, sh));
    Some(sh)
}

/// studio.wgsl's Studio uniform.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct StudioUniforms {
    pub key_view_proj: [[f32; 4]; 4],
    pub contact_view_proj: [[f32; 4]; 4],
    pub sh: [[f32; 4]; 9],
    /// xyz toward the key, w its intensity.
    pub key: [f32; 4],
    pub fill: [f32; 4],
    /// The floor's middle, height and half side.
    pub floor: [f32; 4],
    /// x 2 with cast shadows, 1 with the key map for the catcher alone, y a shadow texel's world size, z the contact taps' reach in uv, w the floor's reach.
    pub params: [f32; 4],
    /// x contactShadow.ts DARKNESS, z the bloom's threshold, w how far round a floor point the sky bake looks.
    pub catcher: [f32; 4],
    /// The background in linear light, what a holdout body shows, w half the lens's height at unit distance.
    pub back: [f32; 4],
    /// x the number of lamps, [`super::studio_lamps::pack`]; y is 1 once the room's env map is uploaded,
    /// z its turn in revolutions and w 1 when an imported panorama shows behind the model, 2 when the room does.
    pub lamp_count: [f32; 4],
    pub lamps: super::studio_lamps::Packed,
}

/// Everything the studio pipelines read, for the model box `lo` to `hi`.
pub fn uniforms(look: StudioLook, bounds: Option<(Vec3, Vec3)>) -> StudioUniforms {
    let alone = look.pano.and_then(pano_sh);
    let sh = turned_sh(alone.unwrap_or(*room_sh(look.room)), look.env_turn()).map(|[r, g, b]| [r, g, b, 0.0]);
    let rig = if alone.is_some() || look.key == [0.0; 3] { 0.0 } else { 1.0 };
    let fill = Vec3::from(FILL_DIRECTION).normalize();
    let key = Vec3::from(look.key).try_normalize().unwrap_or(Vec3::Z);
    let floor = bounds.and_then(|(lo, hi)| floor_drawn(lo, hi, look.placed));
    let (key_view_proj, texel) = bounds.map_or((Mat4::IDENTITY, 0.0), |(lo, hi)| key_fit(lo, hi, floor, key));
    let contact = floor.map_or(Mat4::IDENTITY, contact_fit);
    let f = floor.unwrap_or(Floor { centre: [0.0; 2], z: 0.0, extent: 0.0, height: 0.0 });
    let behind = match (look.behind, look.pano) {
        (false, _) => 0.0,
        (true, Some(_)) => 1.0,
        // The flat room is the hemisphere itself, already baked.
        (true, None) if look.room == Room::None => 1.0,
        (true, None) => 2.0,
    };
    StudioUniforms {
        key_view_proj: key_view_proj.to_cols_array_2d(),
        contact_view_proj: contact.to_cols_array_2d(),
        sh,
        key: key.extend(KEY_INTENSITY * rig).into(),
        fill: fill.extend(FILL_INTENSITY * rig).into(),
        floor: [f.centre[0], f.centre[1], f.z, f.extent * 0.5],
        params: [
            if look.shadows {
                2.0
            } else if look.floor {
                1.0
            } else {
                0.0
            },
            texel,
            CONTACT_BLUR_TEXELS / CONTACT_MAP as f32,
            f.reach(),
        ],
        catcher: [DARKNESS, 0.0, 0.0, if floor.is_some() { f.sky_reach() } else { 0.0 }],
        back: [0.0; 4],
        lamp_count: [0.0, 0.0, look.env_turn() / 360.0, behind],
        lamps: [[0.0; 4]; super::studio_lamps::MAX * 3],
    }
}
