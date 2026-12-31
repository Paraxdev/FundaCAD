use super::*;
use crate::vec3::*;

fn bounds(cage: &Cage) -> (P3, P3) {
    let smooth = Smooth::new(cage, 3).unwrap();
    smooth.shape(&cage.points).spots.iter().fold(([f64::MAX; 3], [f64::MIN; 3]), |(l, h), p| {
        (std::array::from_fn(|i| l[i].min(p[i])), std::array::from_fn(|i| h[i].max(p[i])))
    })
}

#[test]
fn every_start_shape_is_sound_and_looks_out() {
    for cage in [
        cuboid([10.0, 20.0, 30.0], [1, 1, 1]),
        cuboid([10.0, 20.0, 30.0], [2, 3, 4]),
        sphere(10.0, 2),
        cylinder(5.0, 20.0, 8, 3),
        cylinder(5.0, 20.0, 4, 1),
        torus(20.0, 5.0, 8, 6),
        tube(&[[0.0; 3], [0.0, 0.0, 10.0], [0.0, 10.0, 20.0]], 2.0, 6, true),
    ] {
        cage.check().unwrap();
        assert!(cage.is_closed());
        assert!(cage.volume() > 0.0);
    }
    plane([10.0, 10.0], [2, 2]).check().unwrap();
}

#[test]
fn the_surface_has_the_size_that_was_asked_for() {
    let (low, high) = bounds(&cuboid([10.0, 20.0, 30.0], [2, 3, 4]));
    close(low, [-5.0, -10.0, -15.0], 1e-9);
    close(high, [5.0, 10.0, 15.0], 1e-9);
    let (low, high) = bounds(&cylinder(5.0, 20.0, 8, 3));
    close(low, [-5.0, -5.0, -10.0], 1e-9);
    close(high, [5.0, 5.0, 10.0], 1e-9);
    let ball = sphere(10.0, 2);
    for p in ball.spots().unwrap() {
        assert!((length(p) - 10.0).abs() < 1e-8);
    }
}

#[test]
fn a_tube_along_a_ring_closes_without_a_twist() {
    let path: Vec<P3> = (0..=12)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / 12.0;
            [20.0 * a.cos(), 20.0 * a.sin(), 6.0 * (2.0 * a).sin()]
        })
        .collect();
    let cage = tube(&path, 2.0, 6, true);
    cage.check().unwrap();
    assert!(cage.is_closed());
    assert_eq!(cage.points.len(), 72);
    for [a, b] in cage.edges() {
        assert!(distance(cage.points[a as usize], cage.points[b as usize]) < 14.0);
    }
}

#[test]
fn part_of_a_turn_stays_open() {
    let row = [[5.0, 0.0, 0.0], [6.0, 0.0, 5.0], [5.0, 0.0, 10.0]];
    let cage = revolve(&row, false, [0.0; 3], [0.0, 0.0, 1.0], 1.5, 3);
    cage.check().unwrap();
    assert_eq!((cage.points.len(), cage.faces.len()), (12, 6));
    assert!(!cage.is_closed());
}
