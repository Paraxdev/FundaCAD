//! FC1's planeGraze: a sketch plane seen nearly edge-on declines the click, where a pixel becomes metres of plane.
//! Measured on XY at a 130mm standoff, 90px above centre: facing 1.00 lands 13.8 mm out, 0.16 lands 257.8 mm, 0.000
//! lands 1.35 km.

#[cfg(test)]
#[path = "graze_tests.rs"]
mod tests;

use glam::{DVec2, DVec3, Vec3};

use super::plane::Plane;

/// About 5.7 degrees off edge-on, where a pixel is worth roughly ten times its square-on value.
pub const MIN_PLANE_FACING: f64 = 0.1;

/// Unsigned |cos| of view against normal, as drawing on the back of a plane is as legitimate as the front. A zero
/// vector faces nothing, so it reads as edge-on rather than as a NaN every threshold lets by.
pub fn plane_facing(view: DVec3, normal: DVec3) -> f64 {
    let (a, b) = (view.length(), normal.length());
    if !(a > 0.0) || !(b > 0.0) {
        return 0.0;
    }
    (view.dot(normal) / (a * b)).abs()
}

pub fn too_edge_on(view: DVec3, normal: DVec3, min: f64) -> bool {
    plane_facing(view, normal) < min
}

pub fn edge_on(plane: &Plane, view: DVec3) -> bool {
    too_edge_on(view, plane.n, MIN_PLANE_FACING)
}

/// The plane point under the cursor ray, none while the camera looking along `view` sees the plane edge-on.
pub fn click_on(plane: &Plane, origin: Vec3, dir: Vec3, view: DVec3) -> Option<DVec2> {
    if edge_on(plane, view) {
        return None;
    }
    plane.hit(origin, dir)
}
