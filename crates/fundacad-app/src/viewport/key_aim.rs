//! Render's Aim for the key light, FundaCAD 1's lightAimTool: a stalk on the model's middle whose sun is dragged
//! round it to swing the light, snapped to 5°, Shift 1°, Alt free. Enter or a click away keeps it, Esc puts it back.

#[cfg(test)]
#[path = "key_aim_tests.rs"]
mod tests;

use glam::{Quat, Vec2, Vec3};
use gpui::{point, px, rgb, Context, Hsla, KeyDownEvent, MouseMoveEvent, PathBuilder, Pixels, Point, Window};

use super::studio::key_direction;
use super::Viewport;

/// aimStalk.ts STALK_PX, the stalk's length on screen.
const STALK_PX: f32 = 88.0;
const BALL_R: f32 = 8.0;
/// How near a press has to land on the sun, in px.
const HIT: f32 = 16.0;
/// A warm white, the colour of the light being aimed rather than of a tool.
const SUN: u32 = 0xffd66b;
const STEP: f32 = 5.0;
const FINE: f32 = 1.0;

#[derive(Clone, Debug, Default)]
pub(super) struct KeyAim {
    before: (f32, f32),
    /// The angles the aim last wrote, so Esc leaves alone a key reset or edited elsewhere meanwhile.
    wrote: Option<(f32, f32)>,
    foot: Vec3,
    /// The angles and the unit point on the sphere at the press, while the sun is dragged.
    drag: Option<((f32, f32), Vec3)>,
    hover: bool,
    down: Option<Vec2>,
}

/// keyLight.ts keyAngles: azimuth round Z from +X and elevation above the ground, degrees, of the direction `d`.
pub fn key_angles(d: Vec3) -> (f32, f32) {
    let len = d.length().max(f32::MIN_POSITIVE);
    let z = (d.z / len).clamp(-1.0, 1.0);
    let azimuth = if d.x.hypot(d.y) < 1e-9 { 0.0 } else { d.y.atan2(d.x).to_degrees() };
    (azimuth + 0.0, z.asin().to_degrees() + 0.0)
}

/// `deg` rounded to `step`, unchanged at a step of 0.
pub fn snap(deg: f32, step: f32) -> f32 {
    if step > 0.0 {
        (deg / step).round() * step
    } else {
        deg
    }
}

/// Into (-180, 180], so a swing past half a turn reads the short way round.
pub fn fold(deg: f32) -> f32 {
    let d = deg.rem_euclid(360.0);
    if d > 180.0 {
        d - 360.0
    } else {
        d
    }
}

/// lightAimTool.ts aimedAngles: `start` turned by the move from `from` to `now` on the sphere, each angle snapped.
pub fn aimed(start: (f32, f32), from: Vec3, now: Vec3, step: f32) -> (f32, f32) {
    let d = Quat::from_rotation_arc(from, now) * Vec3::from_array(key_direction(start.0, start.1));
    let (az, el) = key_angles(d);
    (fold(snap(az, step)), snap(el, step).clamp(-90.0, 90.0))
}

/// aimStalk.ts aimPoint: where the ray from `o` along unit `d` meets the sphere on its near side, or the sphere's
/// outline under it when it misses, so a drag off the ball keeps following.
pub fn aim_point(o: Vec3, d: Vec3, centre: Vec3, r: f32) -> Vec3 {
    let oc = o - centre;
    let b = oc.dot(d);
    let disc = b * b - (oc.length_squared() - r * r);
    if disc >= 0.0 {
        let t = -b - disc.sqrt();
        if t >= 0.0 {
            return o + d * t;
        }
    }
    let near = o + d * (-b).max(0.0) - centre;
    if near.length_squared() < 1e-18 {
        return centre - d * r;
    }
    centre + near.normalize() * r
}

fn vec2(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

pub(super) fn stroke(window: &mut Window, pts: &[Vec2], width: f32, color: Hsla) {
    let mut b = PathBuilder::stroke(px(width));
    b.move_to(point(px(pts[0].x), px(pts[0].y)));
    for v in &pts[1..] {
        b.line_to(point(px(v.x), px(v.y)));
    }
    if let Ok(p) = b.build() {
        window.paint_path(p, color);
    }
}

impl Viewport {
    pub fn key_aiming(&self) -> bool {
        self.key_aim.is_some()
    }

    pub fn start_key_aim(&mut self, cx: &mut Context<Self>) {
        if self.key_aim.is_some() {
            return;
        }
        let s = self.win.display.studio;
        self.key_aim = Some(KeyAim { before: (s.key_azimuth, s.key_elevation), ..Default::default() });
        cx.notify();
    }

    pub fn finish_key_aim(&mut self, cx: &mut Context<Self>) {
        if self.key_aim.take().is_some() {
            cx.notify();
        }
    }

    pub fn cancel_key_aim(&mut self, cx: &mut Context<Self>) {
        if let Some(aim) = self.key_aim.take() {
            let s = self.win.display.studio;
            if aim.wrote == Some((s.key_azimuth, s.key_elevation)) {
                self.set_key(aim.before, cx);
            }
            cx.notify();
        }
    }

    fn set_key(&mut self, (azimuth, elevation): (f32, f32), cx: &mut Context<Self>) {
        let mut d = self.win.display.clone();
        (d.studio.key_azimuth, d.studio.key_elevation) = (azimuth, elevation);
        self.set_display(d, cx);
    }

    /// The stalk's foot, its length in world units, and the sun's screen point.
    fn stalk(&self) -> Option<(Vec3, f32, Vec2)> {
        let aim = self.key_aim.as_ref()?;
        let foot = if aim.drag.is_some() { aim.foot } else { self.model_centre().0 };
        let r = STALK_PX * self.win.camera.per_pixel(self.win.bounds.size.height.as_f32());
        let s = self.win.display.studio;
        let dir = Vec3::from_array(key_direction(s.key_azimuth, s.key_elevation));
        Some((foot, r, vec2(self.to_screen(foot + dir * r)?)))
    }

    pub(super) fn key_aim_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some((foot, r, sun)) = self.stalk() else { return false };
        let at = vec2(position);
        let on = sun.distance(at) <= HIT;
        let s = self.win.display.studio;
        let (o, d) = self.ray_at(position);
        let Some(aim) = self.key_aim.as_mut() else { return false };
        aim.down = Some(at);
        if !on {
            return false;
        }
        aim.foot = foot;
        aim.drag = Some(((s.key_azimuth, s.key_elevation), (aim_point(o, d, foot, r) - foot).normalize_or_zero()));
        cx.notify();
        true
    }

    pub(super) fn key_aim_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(aim) = &self.key_aim else { return false };
        let Some((start, from)) = aim.drag else {
            let hover = self.stalk().is_some_and(|(_, _, sun)| sun.distance(vec2(e.position)) <= HIT);
            if let Some(aim) = self.key_aim.as_mut().filter(|a| a.hover != hover) {
                aim.hover = hover;
                cx.notify();
            }
            return false;
        };
        let foot = aim.foot;
        let Some((_, r, _)) = self.stalk() else { return false };
        let (o, d) = self.ray_at(e.position);
        let now = (aim_point(o, d, foot, r) - foot).normalize_or_zero();
        let step = if e.modifiers.alt {
            0.0
        } else if e.modifiers.shift {
            FINE
        } else {
            STEP
        };
        let angles = aimed(start, from, now, step);
        self.set_key(angles, cx);
        if let Some(aim) = self.key_aim.as_mut() {
            aim.wrote = Some(angles);
        }
        true
    }

    /// Ends a drag of the sun, or keeps the aim on a click away from it.
    pub(super) fn key_aim_release(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(aim) = self.key_aim.as_mut() else { return false };
        let down = aim.down.take();
        if aim.drag.take().is_some() {
            cx.notify();
            return true;
        }
        if down.is_some_and(|d| d.distance(vec2(position)) <= 3.0) {
            self.finish_key_aim(cx);
        }
        false
    }

    pub(super) fn key_aim_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if self.key_aim.is_none() || self.tool.is_some() || self.sketch.is_some() || self.typing() {
            return false;
        }
        match e.keystroke.key.as_str() {
            "escape" => self.cancel_key_aim(cx),
            "enter" => self.finish_key_aim(cx),
            _ => return false,
        }
        true
    }

    pub(super) fn key_aim_prompt(&self) -> Option<String> {
        self.key_aim.as_ref().map(|_| crate::i18n::t("tool.lightAim.prompt"))
    }

    pub(super) fn paint_key_aim(&self, window: &mut Window) {
        let Some(aim) = &self.key_aim else { return };
        let Some((foot, _, sun)) = self.stalk() else { return };
        let Some(base) = self.to_screen(foot).map(vec2) else { return };
        let lit = aim.hover || aim.drag.is_some();
        let color = Hsla::from(rgb(SUN)).opacity(if lit { 1.0 } else { 0.85 });
        let along = (sun - base).normalize_or(Vec2::Y);
        stroke(window, &[base, sun - along * BALL_R], 2.0, color);
        let r = if lit { BALL_R * 1.2 } else { BALL_R };
        let ring: Vec<Vec2> =
            (0..=24).map(|i| sun + Vec2::from_angle(i as f32 / 24.0 * std::f32::consts::TAU) * r).collect();
        stroke(window, &ring, 2.0, color);
        for i in 0..8 {
            let d = Vec2::from_angle(i as f32 / 8.0 * std::f32::consts::TAU);
            stroke(window, &[sun + d * (r + 3.0), sun + d * (r + 7.0)], 1.6, color);
        }
    }
}
