//! What stands around a material's ball in [`studio_ball`], as a panorama seen from its middle: the checker floor and
//! the wall it sweeps up into in the lamps' light, the Studio room past them. The realtime picture mirrors this, or a
//! polished ball would be black below its middle until the path traced one lands.

#[cfg(test)]
#[path = "stage_surround_tests.rs"]
mod tests;

use std::f32::consts::{PI, TAU};

use fundacad_tracer::{lamps::area_radiance, Lamp};
use glam::{Vec2, Vec3};

use super::panorama::{Pano, LIGHT_WIDTH};
use super::studio_look;
use super::trace::rooms::{self, Room};
use super::trace::studio_ball::{self as ball, Subject};

/// Points along each side of a lamp its light is taken from.
const LAMP_STEPS: i32 = 4;
/// Cells along each side of a lamp that are looked at for the wall.
const CUT_STEPS: i32 = 32;
/// What a rough floor mirrors on top of its color.
const FLOOR_SHEEN: f32 = 0.03;

struct Hit {
    at: Vec3,
    normal: Vec3,
    color: [f32; 3],
}

/// The floor or the wall along `d` from `eye`, which stands over the floor before the bend.
fn sweep(eye: Vec3, d: Vec3) -> Option<Hit> {
    let half = ball::HALF_CELLS as f32 * ball::CELL;
    let inside = |p: Vec3| p.x.abs() <= half && p.y >= -half;
    if d.z < 0.0 {
        let at = eye - d * (eye.z / d.z);
        if at.y <= ball::BEND_Y {
            let cell = |v: f32| (v / ball::CELL).floor() as i32;
            let light = (cell(at.x) + cell(at.y)).rem_euclid(2) == 0;
            let color = rooms::linear(if light { ball::LIGHT_CELL } else { ball::DARK_CELL });
            return inside(at).then_some(Hit { at, normal: Vec3::Z, color });
        }
    }
    if d.y <= 0.0 {
        return None;
    }
    let dark = rooms::linear(ball::DARK_CELL);
    let axis = Vec3::new(0.0, ball::BEND_Y, ball::BEND_RADIUS);
    let (o, flat) = (Vec3 { x: 0.0, ..eye - axis }, Vec3 { x: 0.0, ..d });
    let (a, b, c) = (flat.dot(flat), o.dot(flat), o.dot(o) - ball::BEND_RADIUS.powi(2));
    let root = b * b - a * c;
    if root >= 0.0 {
        let at = eye + d * ((root.sqrt() - b) / a);
        if at.y >= ball::BEND_Y && at.z <= ball::BEND_RADIUS {
            let normal = Vec3 { x: 0.0, ..axis - at } / ball::BEND_RADIUS;
            return inside(at).then_some(Hit { at, normal, color: dark });
        }
    }
    let at = eye + d * ((ball::BEND_Y + ball::BEND_RADIUS - eye.y) / d.y);
    let wall = (ball::BEND_RADIUS..=ball::WALL_TOP).contains(&at.z) && inside(at);
    wall.then_some(Hit { at, normal: -Vec3::Y, color: dark })
}

/// Whether the ball, standing in for any subject, is between `p` and `q`.
fn hidden(p: Vec3, q: Vec3, middle: Vec3) -> bool {
    let way = q - p;
    let t = ((middle - p).dot(way) / way.length_squared()).clamp(0.0, 1.0);
    (p + way * t).distance_squared(middle) < middle.z * middle.z
}

/// `lamp` down to what of it stands before the wall, as a rect with the same middle, spread and light.
fn before_wall(lamp: Lamp) -> Lamp {
    let (middle, side) = (Vec3::from(lamp.position), Vec3::from(lamp.tangent));
    let up = Vec3::from(lamp.direction).cross(side);
    let step = |i: i32, size: f32| ((i as f32 + 0.5) / CUT_STEPS as f32 - 0.5) * size;
    let cells = (0..CUT_STEPS).flat_map(|i| (0..CUT_STEPS).map(move |j| (i, j)));
    let seen: Vec<Vec2> = cells
        .map(|(i, j)| Vec2::new(step(i, lamp.size[0]), step(j, lamp.size[1])))
        .filter(|p| (middle + side * p.x + up * p.y).y < ball::BEND_Y + ball::BEND_RADIUS)
        .collect();
    let all = (CUT_STEPS * CUT_STEPS) as usize;
    if seen.is_empty() || seen.len() == all {
        return lamp;
    }
    let n = seen.len() as f32;
    let at = seen.iter().sum::<Vec2>() / n;
    let spread = seen.iter().map(|p| (*p - at) * (*p - at)).sum::<Vec2>() / n;
    Lamp {
        position: (middle + side * at.x + up * at.y).into(),
        size: spread.to_array().map(|v| (12.0 * v).sqrt().max(0.1)),
        power: lamp.power * n / all as f32,
        ..lamp
    }
}

/// The studio's lamps as the ball sees them, the rim lamp stands through the wall.
pub fn lamps() -> [Lamp; 3] {
    ball::lamps().map(before_wall)
}

/// The light of `lamp` on a surface over pi, what a white one there sends on.
fn lit(lamp: &Lamp, at: Vec3, normal: Vec3, middle: Vec3) -> [f32; 3] {
    let (dir, side) = (Vec3::from(lamp.direction), Vec3::from(lamp.tangent));
    let [w, h] = lamp.size;
    let up = dir.cross(side);
    let step = |i: i32| (i as f32 + 0.5) / LAMP_STEPS as f32 - 0.5;
    let mut sum = 0.0;
    for i in 0..LAMP_STEPS {
        for j in 0..LAMP_STEPS {
            let q = Vec3::from(lamp.position) + side * (step(i) * w) + up * (step(j) * h);
            let l = (q - at).normalize();
            let cos = normal.dot(l).max(0.0) * (-dir.dot(l)).max(0.0);
            if cos > 0.0 && !hidden(at + normal * 0.01, q, middle) {
                sum += cos / q.distance_squared(at);
            }
        }
    }
    let area = w * h / (LAMP_STEPS * LAMP_STEPS) as f32;
    lamp.color.map(|c| c * area_radiance(lamp.power, w, h) * sum * area / PI)
}

/// The panorama, in the subject's own turn and in the room's units, which [`ball::ENV_INTENSITY`] then dims.
pub fn around(shown: Subject) -> Pano {
    let (width, height) = (LIGHT_WIDTH, LIGHT_WIDTH / 2);
    let middle = Vec3::Z * shown.height;
    let lamps = lamps();
    let room = studio_look::room_sh(Room::Studio);
    let seen = |d: Vec3| {
        let Some(hit) = sweep(middle, d) else { return rooms::radiance(Room::Studio, d.into()) };
        let to = middle - hit.at;
        let open = 1.0 - (middle.z * middle.z / to.length_squared() * hit.normal.dot(to.normalize())).clamp(0.0, 1.0);
        let sky = studio_look::eval_sh(room, hit.normal);
        let lamps = lamps.iter().map(|l| lit(l, hit.at, hit.normal, middle));
        let light = lamps.fold(sky.map(|s| s * open), |a, l| [0, 1, 2].map(|i| a[i] + l[i] / ball::ENV_INTENSITY));
        [0, 1, 2].map(|i| light[i].max(0.0) * (hit.color[i] + FLOOR_SHEEN))
    };
    let rgb = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| {
            // The other way round of panorama::uv, then out of the subject's turn.
            let around = shown.turn - ((x as f32 + 0.5) / width as f32 - 0.5) * TAU;
            let down = (y as f32 + 0.5) / height as f32 * PI;
            seen(Vec3::new(down.sin() * around.cos(), down.sin() * around.sin(), down.cos()))
        })
        .collect();
    Pano { width, height, rgb }
}
