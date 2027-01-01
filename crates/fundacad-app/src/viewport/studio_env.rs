//! The room's reflections for the Realtime view: an equirect map of `rooms::mirrored` with one mip per roughness step,
//! each prefiltered with GGX on the CPU, as three's PMREM does for FundaCAD 1. Z up, u = atan2(y, x) / 2pi + 0.5,
//! v = acos(z) / pi, matching studio.wgsl's env_uv.

#[cfg(test)]
#[path = "studio_env_tests.rs"]
mod tests;

use glam::Vec3;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use super::panorama::{self, PanoLook};
use super::trace::rooms::{self, Room};

pub const SIZE: (u32, u32) = (512, 256);
/// Mip i holds roughness i / (MIPS - 1); studio.wgsl's ENV_LOD is MIPS - 1.
pub const MIPS: u32 = 7;
/// Lobe taps at mip 1, four times as many each level down as the texels quarter, up to the cap.
const SAMPLES: u32 = 128;
const MAX_SAMPLES: u32 = 4096;

pub fn level_size(level: u32) -> (u32, u32) {
    ((SIZE.0 >> level).max(1), (SIZE.1 >> level).max(1))
}

pub fn direction(u: f32, v: f32) -> Vec3 {
    let (az, th) = ((u - 0.5) * 2.0 * PI, v * PI);
    Vec3::new(th.sin() * az.cos(), th.sin() * az.sin(), th.cos())
}

pub fn uv(d: Vec3) -> (f32, f32) {
    let u = d.y.atan2(d.x) / (2.0 * PI) + 0.5;
    (u - u.floor(), d.z.clamp(-1.0, 1.0).acos() / PI)
}

/// Bilinear, repeating in u and clamped in v, as studio.wgsl's sampler reads it.
fn sample(level: &[[f32; 4]], (w, h): (u32, u32), d: Vec3) -> [f32; 3] {
    let (u, v) = uv(d);
    let x = u * w as f32 - 0.5;
    let y = (v * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |cx: i64, cy: i64| {
        let cx = cx.rem_euclid(w as i64) as usize;
        let cy = cy.clamp(0, h as i64 - 1) as usize;
        level[cy * w as usize + cx]
    };
    let (x0, y0) = (x0 as i64, y0 as i64);
    let (a, b, c, e) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
    [0, 1, 2].map(|i| {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (e[i] - c[i]) * fx;
        top + (bottom - top) * fy
    })
}

fn hammersley(i: u32, n: u32) -> (f32, f32) {
    (i as f32 / n as f32, i.reverse_bits() as f32 * 2.328_306_4e-10)
}

/// GGX lobe directions around +Z with the normal, view and reflection made one, and their n.l weights.
fn lobe(alpha: f32, samples: u32) -> Vec<(Vec3, f32)> {
    (0..samples)
        .filter_map(|i| {
            let (a, b) = hammersley(i, samples);
            let phi = 2.0 * PI * a;
            let cos = ((1.0 - b) / (1.0 + (alpha * alpha - 1.0) * b)).sqrt();
            let sin = (1.0 - cos * cos).max(0.0).sqrt();
            let h = Vec3::new(sin * phi.cos(), sin * phi.sin(), cos);
            let l = 2.0 * cos * h - Vec3::Z;
            (l.z > 0.0).then_some((l, l.z))
        })
        .collect()
}

fn prefilter(src: &[[f32; 4]], src_size: (u32, u32), (w, h): (u32, u32), alpha: f32, samples: u32) -> Vec<[f32; 4]> {
    let lobe = lobe(alpha, samples);
    let total: f32 = lobe.iter().map(|(_, k)| k).sum();
    let mut out = Vec::with_capacity((w * h) as usize);
    for row in 0..h {
        for col in 0..w {
            let n = direction((col as f32 + 0.5) / w as f32, (row as f32 + 0.5) / h as f32);
            let t = if n.z.abs() < 0.999 { Vec3::Z.cross(n).normalize() } else { Vec3::X };
            let b = n.cross(t);
            let mut c = [0.0f32; 3];
            for (l, k) in &lobe {
                let s = sample(src, src_size, t * l.x + b * l.y + n * l.z);
                (0..3).for_each(|i| c[i] += s[i] * k);
            }
            out.push([c[0] / total, c[1] / total, c[2] / total, 1.0]);
        }
    }
    out
}

/// The 2x2 mean of a level, the next size down.
fn shrink(level: &[[f32; 4]], (w, h): (u32, u32)) -> Vec<[f32; 4]> {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let at = |x: u32, y: u32| level[(y.min(h - 1) * w + x.min(w - 1)) as usize];
    (0..nh)
        .flat_map(|y| (0..nw).map(move |x| (x, y)))
        .map(|(x, y)| {
            let q = [at(2 * x, 2 * y), at(2 * x + 1, 2 * y), at(2 * x, 2 * y + 1), at(2 * x + 1, 2 * y + 1)];
            [0, 1, 2, 3].map(|c| q.iter().map(|t| t[c]).sum::<f32>() / 4.0)
        })
        .collect()
}

fn bake(room: Room) -> Vec<Vec<[f32; 4]>> {
    bake_with(|d| rooms::mirrored(room, d.into()))
}

/// Mip 0 of `radiance` then the GGX blurred mips below it.
pub fn bake_with(radiance: impl Fn(Vec3) -> [f32; 3]) -> Vec<Vec<[f32; 4]>> {
    let (w, h) = SIZE;
    let mut levels = vec![(0..h)
        .flat_map(|row| (0..w).map(move |col| (col, row)))
        .map(|(col, row)| {
            let d = direction((col as f32 + 0.5) / w as f32, (row as f32 + 0.5) / h as f32);
            let [r, g, b] = radiance(d);
            [r, g, b, 1.0]
        })
        .collect::<Vec<_>>()];
    // Each level filters a plain box shrink of the room with its whole lobe, never from coarser than mip 2. Blurring
    // the level above and adding the lobe width it lacks, as Gaussians add, loses a third of a wide GGX tail.
    let mut plain = levels[0].clone();
    for i in 1..MIPS {
        let alpha = (i as f32 / (MIPS - 1) as f32).powi(2);
        let source = (i - 1).min(2);
        let samples = (SAMPLES << (2 * (i - 1))).min(MAX_SAMPLES);
        let next = prefilter(&plain, level_size(source), level_size(i), alpha, samples);
        if i - 1 < 2 {
            plain = shrink(&plain, level_size(i - 1));
        }
        levels.push(next);
    }
    levels
}

const ROOM_COUNT: usize = Room::ALL.len();
static ROOMS: [OnceLock<Vec<Vec<[f32; 4]>>>; ROOM_COUNT] = [const { OnceLock::new() }; ROOM_COUNT];
static UPLOADS: [OnceLock<Vec<Vec<u16>>>; ROOM_COUNT] = [const { OnceLock::new() }; ROOM_COUNT];
static STARTED: [AtomicBool; ROOM_COUNT] = [const { AtomicBool::new(false) }; ROOM_COUNT];
static FAILED: [AtomicBool; ROOM_COUNT] = [const { AtomicBool::new(false) }; ROOM_COUNT];

fn slot(room: Room) -> usize {
    Room::ALL.iter().position(|r| *r == room).unwrap_or(0)
}

/// Every mip of the room's map, baked once per room. Blocks while it bakes, so the render path uses [`ready`].
pub fn baked(room: Room) -> &'static [Vec<[f32; 4]>] {
    ROOMS[slot(room)].get_or_init(|| bake(room))
}

fn uploads(room: Room) -> &'static [Vec<u16>] {
    UPLOADS[slot(room)].get_or_init(|| baked(room).iter().map(|l| halves(l)).collect())
}

/// The room's mips as Rgba16Float texels once [`request`] has baked them, never blocks.
pub fn ready(room: Room) -> Option<&'static [Vec<u16>]> {
    UPLOADS[slot(room)].get().map(Vec::as_slice)
}

/// Bakes the room on its own thread the first time it is asked for, the bake takes up to a few seconds.
pub fn request(room: Room) {
    if ready(room).is_some() || STARTED[slot(room)].swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new().name("room bake".into()).spawn(move || {
        uploads(room);
    });
    // Baking here would freeze the UI, and trying again each frame would redraw for ever, so the room stays unbaked.
    if let Err(e) = spawned {
        log::warn!("room bake: no thread, {e}");
        FAILED[slot(room)].store(true, Ordering::Release);
    }
}

/// True once the room's bake could not start, so nothing waits for it.
pub fn failed(room: Room) -> bool {
    FAILED[slot(room)].load(Ordering::Acquire)
}

/// IEEE half floats for an Rgba16Float upload, rounded to nearest and clamped to the largest finite half.
pub fn half(x: f32) -> u16 {
    let sign = ((x.to_bits() >> 16) & 0x8000) as u16;
    let a = x.abs().min(65504.0);
    if a < 6.103_515_6e-5 {
        return sign | (a / 5.960_464_5e-8).round() as u16;
    }
    let b = a.to_bits();
    let exp = ((b >> 23) & 0xff) + 15 - 127;
    sign | ((exp << 10) + (((b & 0x7f_ffff) + 0x1000) >> 13)) as u16
}

pub fn halves(level: &[[f32; 4]]) -> Vec<u16> {
    level.iter().flat_map(|t| t.map(half)).collect()
}

type Levels = Arc<Vec<Vec<u16>>>;

/// The newest first, one for the view, one for an environment's tile and one for each of the two a material is shown in.
static PANO: Mutex<Vec<(PanoLook, Levels)>> = Mutex::new(Vec::new());
static PANO_BAKING: Mutex<Option<PanoLook>> = Mutex::new(None);

/// The imported panorama's mips for `look` once [`request_pano`] has baked them, never blocks.
pub fn pano_ready(look: PanoLook) -> Option<Levels> {
    let held = PANO.lock().unwrap_or_else(|e| e.into_inner());
    held.iter().find(|(l, _)| *l == look).map(|(_, m)| m.clone())
}

pub fn bake_pano(p: &panorama::Pano, look: PanoLook) -> Vec<Vec<u16>> {
    bake_with(|d| panorama::radiance(p, look, d)).iter().map(|l| halves(l)).collect()
}

/// Bakes the newest look asked for on its own thread, one at a time, so a slider drag bakes only where it settles.
pub fn request_pano(look: PanoLook) {
    if pano_ready(look).is_some() {
        return;
    }
    let mut baking = PANO_BAKING.lock().unwrap_or_else(|e| e.into_inner());
    let idle = baking.is_none();
    *baking = Some(look);
    drop(baking);
    if !idle {
        return;
    }
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            if std::thread::panicking() {
                *PANO_BAKING.lock().unwrap_or_else(|e| e.into_inner()) = None;
            }
        }
    }
    let run = || loop {
        let _clear = Clear;
        let Some(look) = *PANO_BAKING.lock().unwrap_or_else(|e| e.into_inner()) else { return };
        if let Some(held) = panorama::held(look.id) {
            let levels = Arc::new(bake_pano(&held.light, look));
            let mut baked = PANO.lock().unwrap_or_else(|e| e.into_inner());
            baked.truncate(3);
            baked.insert(0, (look, levels));
        }
        let mut baking = PANO_BAKING.lock().unwrap_or_else(|e| e.into_inner());
        if *baking == Some(look) {
            *baking = None;
            return;
        }
    };
    if std::thread::Builder::new().name("panorama bake".into()).spawn(run).is_err() {
        run();
    }
}
