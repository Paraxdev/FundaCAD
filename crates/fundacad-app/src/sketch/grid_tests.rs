use glam::DVec2;

use super::grid::*;

#[test]
fn the_step_is_a_round_number_near_64_pixels() {
    assert_eq!(nice_step(1.4), 1.0);
    assert_eq!(nice_step(3.4), 2.0);
    assert_eq!(nice_step(7.4), 5.0);
    assert_eq!(nice_step(7.6), 10.0);
    assert_eq!(nice_step(0.0), 1.0);
    // 10 px per mm: 6.4 mm a cell, so 5
    assert_eq!(step(0.1), 5.0);
    // 1 px per mm: 64 mm, so 50
    assert_eq!(step(1.0), 50.0);
    assert!((step(0.001) - 0.05).abs() < 1e-12);
    assert_eq!(step(f64::NAN), 1.0);
}

#[test]
fn the_snap_step_follows_the_drawn_one_down_to_a_floor() {
    assert_eq!(snap_step(0.1), 5.0);
    assert_eq!(snap_step(1e-6), MIN_SNAP_STEP);
}

#[test]
fn every_fifth_line_from_the_origin_is_major() {
    let l = lines(DVec2::ZERO, 1.0, 10.0);
    assert_eq!(l.major.len() + l.minor.len(), 42);
    let mut xs: Vec<f64> = l.major.iter().filter(|(a, b)| a.x == b.x).map(|(a, _)| a.x).collect();
    xs.sort_by(f64::total_cmp);
    assert_eq!(xs, [-10.0, -5.0, 0.0, 5.0, 10.0]);
    assert!(l
        .minor
        .iter()
        .all(|(a, b)| a.x == b.x && (a.x / 5.0).fract() != 0.0 || a.y == b.y && (a.y / 5.0).fract() != 0.0));
}

#[test]
fn the_lattice_reaches_past_the_asked_square_and_stays_on_whole_steps() {
    let c = DVec2::new(12.3, -4.7);
    let l = lines(c, 2.0, 9.0);
    for (a, b) in l.major.iter().chain(&l.minor) {
        assert!(a.x <= c.x - 9.0 + 1e-9 || a.x == b.x);
        assert!(b.x >= c.x + 9.0 - 1e-9 || a.x == b.x);
        assert!(a.y <= c.y - 9.0 + 1e-9 || a.y == b.y);
        assert!(b.y >= c.y + 9.0 - 1e-9 || a.y == b.y);
        for v in [a.x, a.y, b.x, b.y] {
            assert_eq!((v / 2.0).fract(), 0.0);
        }
    }
    assert!((reach(0.1, 1000.0) - 150.0).abs() < 1e-9);
    assert_eq!(reach(f64::INFINITY, 1000.0), 0.0);
}

#[test]
fn a_lattice_too_fine_for_its_reach_is_left_out() {
    assert_eq!(lines(DVec2::ZERO, 0.001, 10.0), Lines::default());
    assert_eq!(lines(DVec2::ZERO, 0.0, 10.0), Lines::default());
}

#[test]
fn the_grid_lifts_three_quarters_of_a_pixel_off_its_plane() {
    assert!((lift(0.1) - 0.075).abs() < 1e-12);
    assert_eq!(lift(2.0), 1.5);
    assert_eq!(lift(f64::NAN), 0.0);
    assert_eq!(lift(-1.0), 0.0);
}
