use glam::DVec2;

use super::triangulate;

fn area(tris: &[[DVec2; 3]]) -> f64 {
    tris.iter().map(|[a, b, c]| (*b - *a).perp_dot(*c - *a).abs() / 2.0).sum()
}

fn square(c: DVec2, half: f64) -> Vec<DVec2> {
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|&(x, y)| c + DVec2::new(x, y) * half).collect()
}

#[test]
fn a_square_is_two_triangles() {
    let tris = triangulate(&square(DVec2::ZERO, 1.0), &[]);
    assert_eq!(tris.len(), 2);
    assert!((area(&tris) - 4.0).abs() < 1e-9);
}

#[test]
fn a_hole_is_left_open() {
    let hole = square(DVec2::ZERO, 0.5);
    let tris = triangulate(&square(DVec2::ZERO, 2.0), &[hole]);
    assert!((area(&tris) - 15.0).abs() < 1e-9);
    let inside = |p: DVec2| {
        tris.iter().any(|[a, b, c]| {
            let s = |u: DVec2, v: DVec2| (v - u).perp_dot(p - u);
            let (d1, d2, d3) = (s(*a, *b), s(*b, *c), s(*c, *a));
            !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
        })
    };
    assert!(!inside(DVec2::new(0.1, 0.1)));
    assert!(inside(DVec2::new(1.5, 1.5)));
}

#[test]
fn a_concave_ring_keeps_its_area() {
    let l = [(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (1.0, 1.0), (1.0, 2.0), (0.0, 2.0)].map(|(x, y)| DVec2::new(x, y));
    assert!((area(&triangulate(&l, &[])) - 3.0).abs() < 1e-9);
}

#[test]
fn a_closing_repeat_and_either_winding_fill_the_same() {
    let mut ring = square(DVec2::ZERO, 1.0);
    ring.reverse();
    ring.push(ring[0]);
    assert!((area(&triangulate(&ring, &[])) - 4.0).abs() < 1e-9);
}

#[test]
fn two_holes_and_a_degenerate_one() {
    let holes = vec![square(DVec2::new(-1.0, 0.0), 0.25), square(DVec2::new(1.0, 0.0), 0.25), vec![DVec2::ZERO]];
    let tris = triangulate(&square(DVec2::ZERO, 2.0), &holes);
    assert!((area(&tris) - (16.0 - 0.5)).abs() < 1e-9);
}

#[test]
fn a_degenerate_outline_fills_nothing() {
    assert!(triangulate(&[DVec2::ZERO, DVec2::X], &[]).is_empty());
}
