use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, TAU};

use glam::{Mat4, Quat, Vec2, Vec3};

#[cfg(test)]
#[path = "camera_tests.rs"]
mod tests;

/// The direction FundaCAD 1's HOME_EYE (80, -120, 90) looks from.
pub const HOME_YAW: f32 = -0.982_793_7;
pub const HOME_PITCH: f32 = 0.557_907_04;
/// How far HOME_EYE stands from the origin, where an empty document's view starts.
pub const HOME_DISTANCE: f32 = 170.0;
/// FundaCAD 1's elevRange, straight down to straight up.
pub(super) const PITCH_LIMIT: f32 = FRAC_PI_2;
/// FundaCAD 1's field of view preference, vertical degrees.
pub const FOV_MIN: f32 = 15.0;
pub const FOV_MAX: f32 = 70.0;
pub const FOV_DEFAULT: f32 = 45.0;
/// A full turn per viewport height, FundaCAD 1's ORBIT_PER_HEIGHT.
const ORBIT_PER_HEIGHT: f32 = TAU;
/// A lower view turns no faster than one this tall, on a phone held sideways a thumb would spin the model.
const ORBIT_LOWEST: f32 = 600.0;
/// The share of the view's width and height left clear on each side of a fitted box.
pub const FIT_MARGIN: f32 = 0.12;

// Per thread like display's projection, so tests running side by side keep their own.
thread_local! {
    static FOV_DEG: Cell<f32> = const { Cell::new(FOV_DEFAULT) };
}

/// A stored field of view held to the range, the default when it is not a number.
pub fn as_fov(v: Option<f64>) -> f32 {
    v.filter(|v| v.is_finite()).map_or(FOV_DEFAULT, |v| (v as f32).clamp(FOV_MIN, FOV_MAX))
}

pub fn set_fov(deg: f32) {
    FOV_DEG.set(as_fov(Some(f64::from(deg))));
}

const FOV_KEY: &str = "fov";

pub fn stored_fov() -> f32 {
    as_fov(crate::settings::read(FOV_KEY))
}

pub fn apply_stored_fov() {
    set_fov(stored_fov());
}

pub fn store_fov(deg: f32) {
    set_fov(deg);
    crate::settings::write(FOV_KEY, &FOV_DEG.get());
}

/// The vertical field of view in degrees, as it was set. Back from `fov_y` some come out a bit off.
pub fn fov_deg() -> f32 {
    FOV_DEG.get()
}

/// The vertical field of view, radians.
pub fn fov_y() -> f32 {
    fov_deg().to_radians()
}

pub(super) fn half_tan() -> f32 {
    (fov_y() * 0.5).tan()
}

/// The orientation of a camera at `yaw` and `pitch`: X to the eye's side of the target, no roll.
fn turn(yaw: f32, pitch: f32) -> Quat {
    Quat::from_rotation_z(yaw) * Quat::from_rotation_y(-pitch)
}

/// An orbit camera around `target`, Z up like the engine.
#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { target: Vec3::ZERO, yaw: HOME_YAW, pitch: HOME_PITCH, distance: HOME_DISTANCE }
    }
}

impl Camera {
    pub fn eye(&self) -> Vec3 {
        let dir = Vec3::new(self.pitch.cos() * self.yaw.cos(), self.pitch.cos() * self.yaw.sin(), self.pitch.sin());
        self.target + dir * self.distance
    }

    /// Up is the turntable's, so straight down or up keeps the yaw rather than folding onto world Z.
    pub fn view(&self) -> Mat4 {
        Mat4::look_at_rh(self.eye(), self.target, self.up())
    }

    pub fn up(&self) -> Vec3 {
        turn(self.yaw, self.pitch) * Vec3::Z
    }

    /// Near and far fitted to the content, as FundaCAD 1's rig.
    pub fn projection(&self, aspect: f32) -> Mat4 {
        if self.ortho_now() {
            return self.ortho(aspect);
        }
        let (near, far) = super::clip::planes(self, aspect, false);
        Mat4::perspective_rh(fov_y(), aspect, near, far)
    }

    /// Orthographic, sized so the orbit target keeps the scale perspective gives it, and deep enough both ways
    /// that the content behind the eye is not cut off.
    pub fn ortho(&self, aspect: f32) -> Mat4 {
        let half_h = self.distance * half_tan();
        let half_w = half_h * aspect;
        let (near, far) = super::clip::planes(self, aspect, true);
        Mat4::orthographic_rh(-half_w, half_w, -half_h, half_h, near, far)
    }

    /// The world ray through `ndc` (-1..1, y up) and its unit direction: perspective starts it on the near plane,
    /// orthographic behind the eye before all that is drawn, see clip::ortho_ray_back. Built from the view's
    /// axes rather than by inverting the projection, which f32 cannot do with a far plane 1e8 near planes out.
    pub fn ray(&self, ndc: Vec2, aspect: f32) -> (Vec3, Vec3) {
        self.ray_through(ndc, aspect, false)
    }

    /// anchor.ts castRay: from the eye in perspective, clip::ortho_back behind it in orthographic, so a face nearer
    /// than the near plane still takes hold of a zoom, orbit or pan.
    pub fn nav_ray(&self, ndc: Vec2, aspect: f32) -> (Vec3, Vec3) {
        self.ray_through(ndc, aspect, true)
    }

    fn ray_through(&self, ndc: Vec2, aspect: f32, from_eye: bool) -> (Vec3, Vec3) {
        let view = self.view();
        let (right, up, fwd) = (view.row(0).truncate(), view.row(1).truncate(), -view.row(2).truncate());
        let t = half_tan();
        let eye = self.eye();
        if self.ortho_now() {
            let half_h = self.distance * t;
            let side = right * (ndc.x * half_h * aspect) + up * (ndc.y * half_h);
            let back = if from_eye { super::clip::ortho_back(self) } else { super::clip::ortho_ray_back(self, aspect) };
            return (eye + side - fwd * back, fwd);
        }
        let dir = (fwd + right * (ndc.x * t * aspect) + up * (ndc.y * t)).normalize();
        if from_eye {
            return (eye, dir);
        }
        let (near, _) = super::clip::planes(self, aspect, false);
        (eye + dir * (near / dir.dot(fwd)), dir)
    }

    #[cfg(test)]
    /// Orbit about the target by a drag of `delta` logical pixels in a view `height` pixels tall.
    pub fn orbit(&mut self, delta: Vec2, height: f32) {
        let pivot = self.target;
        self.orbit_about(pivot, delta, height);
    }

    /// Where the target of `self` is when its view is turned to `yaw` and `pitch` about `pivot`.
    pub fn target_turned(&self, pivot: Vec3, yaw: f32, pitch: f32) -> Vec3 {
        pivot + turn(yaw, pitch) * turn(self.yaw, self.pitch).inverse() * (self.target - pivot)
    }

    /// Orbit about `pivot`, a full turn per view height, so the pivot keeps its pixel.
    pub fn orbit_about(&mut self, pivot: Vec3, delta: Vec2, height: f32) {
        let rate = ORBIT_PER_HEIGHT / height.max(ORBIT_LOWEST);
        let yaw = self.yaw - delta.x * rate;
        let pitch = (self.pitch + delta.y * rate).clamp(-PITCH_LIMIT, PITCH_LIMIT);
        self.target = self.target_turned(pivot, yaw, pitch);
        (self.yaw, self.pitch) = (yaw, pitch);
    }

    pub(crate) fn ortho_now(&self) -> bool {
        super::display::projection().ortho_for(self)
    }

    /// World units from the view centre to the top edge when orthographic.
    pub(crate) fn half_height(&self) -> f32 {
        self.distance * half_tan()
    }

    /// Where `p` lands in a view `size` logical pixels big, None behind the eye.
    pub fn pixel(&self, p: Vec3, size: Vec2) -> Option<Vec2> {
        let c = self.projection(size.x / size.y.max(1.0)) * self.view() * p.extend(1.0);
        (c.w > 1e-9).then(|| Vec2::new((c.x / c.w + 1.0) * 0.5 * size.x, (1.0 - c.y / c.w) * 0.5 * size.y))
    }

    /// How far in front of the eye `p` is, along the view axis.
    pub fn depth(&self, p: Vec3) -> f32 {
        let eye = self.eye();
        (p - eye).dot((self.target - eye).normalize_or_zero())
    }

    /// Pans so `grab` lands on the `cursor` pixel of a view `size` big, FundaCAD 1's exact pan: whatever its depth,
    /// the grabbed point stays under the cursor.
    pub fn pan_to(&mut self, grab: Vec3, cursor: Vec2, size: Vec2) {
        let Some(at) = self.pixel(grab, size) else { return };
        let d = cursor - at;
        let depth = self.pan_depth(grab);
        if !(depth.is_finite() && depth > 0.0) {
            return;
        }
        let per_pixel = 2.0 * depth * half_tan() / size.y.max(1.0);
        let view = self.view();
        let (right, up) = (view.row(0).truncate(), view.row(1).truncate());
        self.target += (-right * d.x + up * d.y) * per_pixel;
    }

    /// The depth a pan holding `grab` measures its pixels at, the target's in an orthographic view.
    pub fn pan_depth(&self, grab: Vec3) -> f32 {
        if self.ortho_now() {
            self.distance
        } else {
            self.depth(grab)
        }
    }

    /// The world size of one logical pixel at the orbit target, for a viewport `height` pixels tall.
    pub fn per_pixel(&self, height: f32) -> f32 {
        2.0 * self.distance * half_tan() / height.max(1.0)
    }

    #[cfg(test)]
    /// Pan so the point under the cursor follows it, for a viewport `height` logical pixels tall.
    pub fn pan(&mut self, delta: Vec2, height: f32) {
        let per_pixel = self.per_pixel(height);
        let view = self.view();
        let right = view.row(0).truncate();
        let up = view.row(1).truncate();
        self.target += (-right * delta.x + up * delta.y) * per_pixel;
    }

    #[cfg(test)]
    /// Zoom by `steps` (positive is in) towards the cursor at `ndc` (-1..1, y up).
    pub fn zoom_at(&mut self, steps: f32, ndc: Vec2, aspect: f32) {
        let factor = 0.88f32.powf(steps);
        let half_h = self.distance * half_tan();
        let view = self.view();
        let right = view.row(0).truncate();
        let up = view.row(1).truncate();
        let under_cursor = self.target + right * (ndc.x * half_h * aspect) + up * (ndc.y * half_h);
        self.target = under_cursor + (self.target - under_cursor) * factor;
        self.distance = (self.distance * factor).clamp(1e-3, 1e5);
    }

    /// Whether the box lies wholly outside the view: every corner past the same side of the frustum, or behind the
    /// eye, as FundaCAD 1's boxOffScreen.
    pub fn box_off_screen(&self, min: Vec3, max: Vec3, aspect: f32) -> bool {
        let eye = self.eye();
        let view = self.view();
        let (right, up) = (view.row(0).truncate(), view.row(1).truncate());
        let forward = -view.row(2).truncate();
        let a = if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 };
        let (t, ortho) = (half_tan(), self.ortho_now());
        let mut out = [0u8; 5];
        for i in 0..8 {
            let c = Vec3::select(glam::BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), max, min) - eye;
            let z = c.dot(forward);
            let hy = if ortho { self.distance * t } else { z * t };
            let (x, y) = (c.dot(right), c.dot(up));
            out[0] += u8::from(x < -hy * a);
            out[1] += u8::from(x > hy * a);
            out[2] += u8::from(y < -hy);
            out[3] += u8::from(y > hy);
            out[4] += u8::from(!ortho && z <= 0.0);
        }
        out.contains(&8)
    }

    /// Moves the target to `depth` along the view axis without changing the image, FundaCAD 1's reseat. Orthographic
    /// keeps its size, which here is the distance, so it takes any finite depth; perspective refuses one outside the
    /// content's limits, as FundaCAD 1's canReseat.
    pub fn reseat(&mut self, depth: f32) -> bool {
        let ok = match self.ortho_now() {
            true => depth.is_finite(),
            false => (super::clip::min_distance()..=super::clip::max_distance()).contains(&depth),
        };
        if !ok {
            return false;
        }
        let eye = self.eye();
        self.target = eye - (eye - self.target) / self.distance * depth;
        if !self.ortho_now() {
            self.distance = depth;
        }
        true
    }

    /// Puts a target that wandered out of the model's ball, `centre` and `radius` times 1.5, back along the view axis
    /// to where the axis crosses the ball nearest the current depth, as FundaCAD 1's contain.
    pub fn contain(&mut self, centre: Vec3, radius: f32) {
        let r = radius.max(1e-9) * 1.5;
        if self.target.distance(centre) <= r {
            return;
        }
        let dc = self.depth(centre);
        let eye = self.eye();
        let forward = (self.target - eye).normalize_or_zero();
        let off = (eye + forward * dc).distance(centre);
        let mut depth = dc;
        if off < r {
            let h = (r * r - off * off).sqrt();
            depth = if (dc - h - self.distance).abs() < (dc + h - self.distance).abs() { dc - h } else { dc + h };
        }
        if !self.ortho_now() {
            depth = depth.max(super::clip::min_distance());
            if depth > super::clip::max_distance() {
                return;
            }
        }
        self.reseat(depth);
    }

    /// Frames a bounding sphere.
    pub fn fit(&mut self, centre: Vec3, radius: f32) {
        self.target = centre;
        self.distance = super::clip::clamp_distance(radius.max(1e-3) / (fov_y() * 0.5).sin() * 1.1);
    }

    /// Aims at the box's centre from the distance that puts its silhouette FIT_MARGIN in from every edge of a view
    /// `aspect` wide, as FundaCAD 1's frameBox. False, the camera untouched, for an empty or degenerate box.
    pub fn fit_box(&mut self, min: Vec3, max: Vec3, aspect: f32) -> bool {
        let c = (min + max) * 0.5;
        if !(c.is_finite() && min.cmple(max).all()) {
            return false;
        }
        let a = if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 };
        let k = 1.0 - 2.0 * FIT_MARGIN;
        let view = self.view();
        let (right, up) = (view.row(0).truncate(), view.row(1).truncate());
        let forward = -view.row(2).truncate();
        let t = half_tan();
        let ortho = self.ortho_now();
        let mut need = 0f32;
        for i in 0..8 {
            let corner = Vec3::select(glam::BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), max, min) - c;
            let x = corner.dot(right).abs() / (a * k);
            let y = corner.dot(up).abs() / k;
            need = match ortho {
                true => need.max(x / t).max(y / t),
                false => {
                    let z = corner.dot(forward);
                    need.max(x / t - z).max(y / t - z)
                }
            };
        }
        if !(need.is_finite() && need > 1e-6) {
            return false;
        }
        self.target = c;
        self.distance = super::clip::clamp_distance(need);
        true
    }
}
