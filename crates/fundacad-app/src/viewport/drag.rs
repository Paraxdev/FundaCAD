use std::collections::{HashMap, HashSet};

use glam::{DVec3, IVec3, Vec3};

use super::round_face::Round;
use super::scene::{SceneBody, Vertex};

/// Faces whose normals are this close to the push axis count as caps.
const PARALLEL: f32 = 0.999;

/// Where along the line `anchor + axis * t` the ray passes closest. None when the ray runs along the line.
pub fn axis_travel(anchor: Vec3, axis: Vec3, origin: Vec3, dir: Vec3) -> Option<f32> {
    let b = axis.dot(dir);
    let denom = 1.0 - b * b;
    if denom < 1e-4 {
        return None;
    }
    let w = anchor - origin;
    Some((b * dir.dot(w) - axis.dot(w)) / denom)
}

/// The plane, as an offset along `axis`, of the cap made by `owner` facing `axis` nearest to `near`.
pub fn cap_plane(body: &SceneBody, owner: &str, axis: Vec3, near: f32) -> Option<f32> {
    body.vertices
        .iter()
        .filter(|v| v.normal().dot(axis) > PARALLEL && body.owner(v.face) == Some(owner))
        .map(|v| v.position().dot(axis))
        .min_by(|a, b| (a - near).abs().total_cmp(&(b - near).abs()))
}

/// 1 for every vertex that rides with the cap at `plane`: the caps `owner` made facing `axis`, and the wall vertices
/// on their edges. Other features' faces on the same plane stay put, walls included.
pub fn stretch_mask(body: &SceneBody, owner: &str, axis: Vec3, plane: f32, tolerance: f32) -> Vec<f32> {
    mask(body, axis, plane, tolerance, |v| body.owner(v.face) == Some(owner))
}

/// The stretch mask of the one flat `face` at `plane`, for a face no feature can push yet.
pub fn face_mask(body: &SceneBody, face: u32, axis: Vec3, plane: f32, tolerance: f32) -> Vec<f32> {
    mask(body, axis, plane, tolerance, |v| v.face == face)
}

/// The plane of a flat `face`, as an offset along `axis`, read off its own vertices.
pub fn face_plane(body: &SceneBody, face: u32, axis: Vec3) -> Option<f32> {
    body.vertices.iter().find(|v| v.face == face).map(|v| v.position().dot(axis))
}

/// Whether every vertex of `face` faces `normal`.
pub fn flat(body: &SceneBody, face: u32, normal: Vec3) -> bool {
    body.vertices.iter().filter(|v| v.face == face).all(|v| v.normal().dot(normal) > PARALLEL)
}

/// The shape of `face` around the picked `at` facing `normal`: flat, a fitted round, or curved toward or away.
pub fn shape(body: &SceneBody, face: u32, normal: Vec3, at: Vec3) -> crate::plastic::Shape {
    use crate::plastic::Shape;
    if flat(body, face, normal) {
        return Shape::Flat;
    }
    let (points, normals): (Vec<DVec3>, Vec<DVec3>) = body
        .vertices
        .iter()
        .filter(|v| v.face == face)
        .map(|v| (v.position().as_dvec3(), v.normal().as_dvec3()))
        .unzip();
    match super::round_face::fit(&points, &normals) {
        Some(fit) => {
            let (axis, radius) = match fit.round {
                Round::Cylinder { axis, radius, .. } => (Some(axis.as_vec3()), radius),
                Round::Sphere { radius, .. } => (None, radius),
            };
            Shape::Round { axis, radius: radius as f32, convex: fit.solid_inside }
        }
        None => {
            // The face bends away behind its tangent plane at the pick where the solid is inside it.
            let behind: f32 = points.iter().map(|p| (p.as_vec3() - at).dot(normal)).sum();
            Shape::Curved { convex: behind <= 0.0 }
        }
    }
}

/// Whether another surface runs on smoothly from the curved `face`, not counting the rest of a round cut in pieces.
pub fn runs_smooth(body: &SceneBody, face: u32, normal: Vec3, at: Vec3) -> bool {
    use crate::plastic::Shape;
    let key = |p: Vec3| (p * 1e3).round().as_ivec3();
    let mut edge: HashMap<IVec3, Vec<Vec3>> = HashMap::new();
    for v in body.vertices.iter().filter(|v| v.face == face) {
        edge.entry(key(v.position())).or_default().push(v.normal());
    }
    let mut met: HashMap<u32, (Vec3, Vec3)> = HashMap::new();
    for v in body.vertices.iter().filter(|v| v.face != face) {
        let smooth = |ns: &Vec<Vec3>| ns.iter().any(|n| n.dot(v.normal()) > PARALLEL);
        if edge.get(&key(v.position())).is_some_and(smooth) {
            met.entry(v.face).or_insert((v.normal(), v.position()));
        }
    }
    let own = shape(body, face, normal, at);
    met.into_iter().any(|(f, (n, p))| match (own, shape(body, f, n, p)) {
        (Shape::Round { axis: a, radius: r, convex: c }, Shape::Round { axis: a2, radius: r2, convex: c2 }) => {
            let along = match (a, a2) {
                (Some(a), Some(b)) => a.dot(b).abs() > PARALLEL,
                (a, b) => a.is_none() && b.is_none(),
            };
            !(along && c == c2 && (r - r2).abs() < 1e-2 * r)
        }
        _ => true,
    })
}

fn mask(body: &SceneBody, axis: Vec3, plane: f32, tolerance: f32, picked: impl Fn(&Vertex) -> bool) -> Vec<f32> {
    let on_plane = |v: &Vertex| (v.position().dot(axis) - plane).abs() <= tolerance;
    let is_cap = |v: &Vertex| v.normal().dot(axis) > PARALLEL && picked(v);
    let key = |p: Vec3| (p / tolerance.max(1e-6)).round().as_ivec3();
    let edge: HashSet<IVec3> =
        body.vertices.iter().filter(|v| on_plane(v) && is_cap(v)).map(|v| key(v.position())).collect();
    body.vertices
        .iter()
        .map(|v| {
            let wall = v.normal().dot(axis).abs() < PARALLEL && edge.contains(&key(v.position()));
            if on_plane(v) && (is_cap(v) || wall) {
                1.0
            } else {
                0.0
            }
        })
        .collect()
}

/// The cap `owner` made facing `axis`, if one sits within `tolerance` of `expected`, and the mask that stretches it.
/// With `mirror`, the sketch origin of a symmetric extrude, the opposite cap rides the other way (-1).
pub fn cap(
    body: &SceneBody,
    owner: &str,
    axis: Vec3,
    expected: f32,
    mirror: Option<Vec3>,
    tolerance: f32,
) -> Option<(f32, Vec<f32>)> {
    let plane = cap_plane(body, owner, axis, expected).filter(|p| (p - expected).abs() <= tolerance)?;
    let mut mask = stretch_mask(body, owner, axis, plane, tolerance * 0.1);
    if let Some(origin) = mirror {
        let back = plane - 2.0 * origin.dot(axis);
        // The back cap may be trimmed by another feature than the front one, so it is found by where it sits.
        let on_back =
            |v: &&Vertex| v.normal().dot(-axis) > PARALLEL && (v.position().dot(-axis) - back).abs() <= tolerance;
        let back_owner = match cap_plane(body, owner, -axis, back).filter(|p| (p - back).abs() <= tolerance) {
            Some(bp) => Some((owner, bp)),
            None => {
                body.vertices.iter().find(on_back).and_then(|v| Some((body.owner(v.face)?, v.position().dot(-axis))))
            }
        };
        if let Some((bo, bp)) = back_owner {
            for (m, b) in mask.iter_mut().zip(stretch_mask(body, bo, -axis, bp, tolerance * 0.1)) {
                *m -= b;
            }
        }
    }
    Some((plane, mask))
}

impl super::Push {
    /// A cone has rows of vertices between its rims. Moving only the rim folds the side back on itself.
    pub(super) fn stretch_cone(&mut self, body: &SceneBody) {
        if self.mask.is_empty()
            || !crate::tools::feature(&self.before, &self.grip.feature).is_some_and(|f| f["type"] == "cone")
        {
            return;
        }
        let height = self.value_at(self.shown) as f32;
        for (v, weight) in body.vertices.iter().zip(&mut self.mask) {
            if body.owner(v.face) == Some(self.faces.1.as_str()) {
                *weight = (1.0 - (self.mesh_plane - v.position().dot(self.axis)) / height).clamp(0.0, 1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::viewport::scene::tests::block;

    #[test]
    fn travel_is_the_closest_point_on_the_axis() {
        let t = axis_travel(Vec3::ZERO, Vec3::Z, Vec3::new(5.0, 0.0, 3.0), -Vec3::X).unwrap();
        assert!((t - 3.0).abs() < 1e-6);
        assert!(axis_travel(Vec3::ZERO, Vec3::Z, Vec3::new(0.0, 0.0, 9.0), -Vec3::Z).is_none());
    }

    #[test]
    fn the_top_cap_and_its_wall_edges_ride() {
        let body = SceneBody::new(Arc::new(block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1")));
        assert_eq!(cap_plane(&body, "ex1", Vec3::Z, 0.0), Some(5.0));
        assert_eq!(cap_plane(&body, "other", Vec3::Z, 0.0), None);
        let mask = stretch_mask(&body, "ex1", Vec3::Z, 5.0, 1e-4);
        for (v, m) in body.vertices.iter().zip(&mask) {
            assert_eq!(*m == 1.0, v.position().z == 5.0, "{v:?}");
        }
        let foreign = stretch_mask(&body, "other", Vec3::Z, 5.0, 1e-4);
        let cap = body.vertices.iter().zip(&foreign).filter(|(v, _)| v.face == 5);
        assert!(cap.into_iter().all(|(_, m)| *m == 0.0));
    }

    #[test]
    fn walls_of_another_feature_on_the_cap_plane_stay() {
        let mut tall = block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1");
        let other = block(Vec3::new(20.0, 0.0, 0.0), Vec3::new(30.0, 10.0, 5.0), "ex2");
        let base = tall.positions.len() as u32 / 3;
        tall.positions.extend(&other.positions);
        tall.normals.as_mut().unwrap().extend(other.normals.as_ref().unwrap());
        tall.indices.extend(other.indices.iter().map(|i| i + base));
        let faces = tall.face_owners.len() as u32;
        tall.face_ids.extend(other.face_ids.iter().map(|f| f + faces));
        tall.face_owners.extend(other.face_owners.iter().cloned());
        let body = SceneBody::new(Arc::new(tall));
        let mask = stretch_mask(&body, "ex1", Vec3::Z, 5.0, 1e-4);
        for (v, m) in body.vertices.iter().zip(&mask) {
            assert_eq!(*m == 1.0, v.position().z == 5.0 && v.position().x <= 10.0, "{v:?}");
        }
    }

    #[test]
    fn a_symmetric_cap_pulls_its_mirror_the_other_way() {
        let body = SceneBody::new(Arc::new(block(Vec3::new(0.0, 0.0, -5.0), Vec3::new(10.0, 10.0, 5.0), "ex1")));
        assert!(cap(&body, "ex1", Vec3::Z, 4.0, None, 1e-3).is_none());
        let (plane, mask) = cap(&body, "ex1", Vec3::Z, 5.0, Some(Vec3::ZERO), 1e-3).unwrap();
        assert_eq!(plane, 5.0);
        for (v, m) in body.vertices.iter().zip(&mask) {
            assert_eq!(*m, v.position().z / 5.0, "{v:?}");
        }
        let (_, one) = cap(&body, "ex1", Vec3::Z, 5.0, None, 1e-3).unwrap();
        assert!(one.iter().all(|m| *m >= 0.0));
    }

    #[test]
    fn a_mirror_cap_another_feature_trimmed_still_rides() {
        let mut src = block(Vec3::new(0.0, 0.0, -5.0), Vec3::new(10.0, 10.0, 5.0), "ex1");
        src.face_owners[4] = Some("fillet".into());
        let body = SceneBody::new(Arc::new(src));
        let (_, mask) = cap(&body, "ex1", Vec3::Z, 5.0, Some(Vec3::ZERO), 1e-3).unwrap();
        for (v, m) in body.vertices.iter().zip(&mask) {
            assert_eq!(*m, v.position().z / 5.0, "{v:?}");
        }
    }
}
