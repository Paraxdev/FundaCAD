use glam::Vec3;

use super::*;
use crate::viewport::stress_overlay::StressMesh;

/// A unit square at z = 0 in two triangles, stress rising with x, every vertex moved 1 mm up.
fn square(moves: bool) -> StressMesh {
    let positions = [0., 0., 0., 10., 0., 0., 10., 10., 0., 0., 10., 0.];
    let displacement = if moves { vec![0., 0., 1., 0., 0., 1., 0., 0., 1., 0., 0., 1.] } else { Vec::new() };
    StressMesh::new(&positions, &[0, 1, 2, 0, 2, 3], &[0., 10., 10., 0.], &displacement, (0., 10.)).unwrap()
}

#[test]
fn a_ray_lands_on_the_triangle_it_crosses_with_weights_of_its_corners() {
    let m = square(true);
    let (t, p) = pick_surface(&m, 0., Vec3::new(7.5, 2.5, 5.), Vec3::NEG_Z, |_| true).unwrap();
    assert!((t - 5.).abs() < 1e-5);
    assert_eq!(p.tri, 0);
    assert!((p.weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
    let at = point_at(&m, 0., p).unwrap();
    assert!(at.distance(Vec3::new(7.5, 2.5, 0.)) < 1e-4);
    assert!(pick_surface(&m, 0., Vec3::new(20., 2.5, 5.), Vec3::NEG_Z, |_| true).is_none());
}

#[test]
fn the_ray_meets_the_surface_where_it_is_drawn_bent() {
    let m = square(true);
    let (t, p) = pick_surface(&m, 3., Vec3::new(2.5, 7.5, 5.), Vec3::NEG_Z, |_| true).unwrap();
    assert!((t - 2.).abs() < 1e-5, "{t}");
    assert_eq!(p.tri, 1);
    assert!((point_at(&m, 3., p).unwrap().z - 3.).abs() < 1e-5);
}

#[test]
fn a_reading_weights_the_engine_values_of_the_corners() {
    let m = square(true);
    let r = reading(&m, SurfacePoint { tri: 0, weights: [0.5, 0.5, 0.] }).unwrap();
    assert!((r.von_mises - 5.).abs() < 1e-9);
    assert!((r.deflection.unwrap() - 1.).abs() < 1e-6);
    assert_eq!(reading(&square(false), SurfacePoint { tri: 0, weights: [1., 0., 0.] }).unwrap().deflection, None);
    assert!(reading(&m, SurfacePoint { tri: 9, weights: [1., 0., 0.] }).is_none());
}

#[test]
fn the_peak_is_marked_on_a_corner_of_its_nearest_vertex() {
    let m = square(false);
    let v = nearest_vertex(&m, [10.2, 9.9, 0.]).unwrap();
    assert_eq!(v, 2);
    let c = corner(&m, v).unwrap();
    assert_eq!(c, SurfacePoint { tri: 0, weights: [0., 0., 1.] });
    assert_eq!(reading(&m, c).unwrap().von_mises, 10.);
    assert!(corner(&m, 7).is_none());
}

#[test]
fn a_reading_on_the_refined_surface_is_the_engines_at_the_same_place() {
    let positions = [0., 0., 0., 10., 0., 0., 10., 10., 0., 0., 10., 0.];
    let displacement = [0., 0., 1., 0., 0., 2., 0., 0., 3., 0., 0., 4.];
    let m =
        StressMesh::with_level(&positions, &[0, 1, 2, 0, 2, 3], &[], &[0., 10., 10., 0.], &displacement, (0., 10.), 2)
            .unwrap();
    assert_eq!(m.indices.len() / 3, 32);
    let (_, p) = pick_surface(&m, 0., Vec3::new(7.5, 2.5, 5.), Vec3::NEG_Z, |_| true).unwrap();
    let e = engine_point(&m, p).unwrap();
    assert_eq!(e.tri, 0);
    let r = reading(&m, p).unwrap();
    assert!((r.von_mises - 10. * f64::from(e.weights[1] + e.weights[2])).abs() < 1e-4, "{r:?}");
    let up = 1. * e.weights[0] + 2. * e.weights[1] + 3. * e.weights[2];
    assert!((r.deflection.unwrap() - f64::from(up)).abs() < 1e-4);
    let v = nearest_vertex(&m, [10.2, 9.9, 0.]).unwrap();
    assert_eq!(reading(&m, corner(&m, v).unwrap()).unwrap().von_mises, 10.);
}

#[test]
fn a_ray_goes_on_through_what_a_section_cuts_away() {
    let m = square(true);
    let keep_left = |q: Vec3| q.x < 5.;
    assert!(pick_surface(&m, 0., Vec3::new(7.5, 2.5, 5.), Vec3::NEG_Z, keep_left).is_none());
    assert!(pick_surface(&m, 0., Vec3::new(2.5, 7.5, 5.), Vec3::NEG_Z, keep_left).is_some());
}
