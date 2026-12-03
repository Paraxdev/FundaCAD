use glam::DVec2;

use super::infer_line::*;

fn infer(x1: f64, y1: f64, x2: f64, y2: f64, step: f64) -> Option<&'static str> {
    infer_line_direction(DVec2::new(x1, y1), DVec2::new(x2, y2), step, INFER_TOL_DEG)
}

#[test]
fn with_no_grid_the_guess_takes_lines_within_the_tolerance() {
    assert_eq!(infer(3.0, -4.0, 103.0, -4.0, 0.0), Some("horizontal"));
    assert_eq!(infer(-7.0, 2.0, -7.0, 102.0, 0.0), Some("vertical"));
    assert_eq!(infer(3.0, -4.0, 103.0, -2.0, 0.0), Some("horizontal"));
    assert_eq!(infer(-7.0, 2.0, -5.0, 102.0, 0.0), Some("vertical"));
    assert_eq!(infer(3.0, -4.0, 103.0, 96.0, 0.0), None);
    assert_eq!(infer(3.0, -4.0, 103.0, 6.0, 0.0), None);
}

#[test]
fn either_drawing_direction_reads_the_same() {
    assert_eq!(infer(103.0, -2.0, 3.0, -4.0, 0.0), Some("horizontal"));
    assert_eq!(infer(-5.0, 102.0, -7.0, 2.0, 0.0), Some("vertical"));
}

#[test]
fn the_tolerance_holds_at_its_boundary_and_not_past_it() {
    let rise = |deg: f64| deg.to_radians().tan() * 100.0;
    assert_eq!(infer(3.0, -4.0, 103.0, -4.0 + rise(INFER_TOL_DEG - 0.01), 0.0), Some("horizontal"));
    assert_eq!(infer(3.0, -4.0, 103.0, -4.0 + rise(INFER_TOL_DEG + 0.01), 0.0), None);
    assert_eq!(infer(3.0, -4.0, 3.0 + rise(INFER_TOL_DEG - 0.01), 96.0, 0.0), Some("vertical"));
    assert_eq!(infer(3.0, -4.0, 3.0 + rise(INFER_TOL_DEG + 0.01), 96.0, 0.0), None);
}

#[test]
fn a_one_cell_rise_on_the_grid_is_kept() {
    // 1.43 degrees over this length, inside the guess, which used to flatten the 5 mm the user snapped to.
    assert_eq!(infer(10.0, -15.0, 210.0, -10.0, 5.0), None);
    assert_eq!(infer(10.0, -15.0, 210.0, -10.0, 0.0), Some("horizontal"));
}

#[test]
fn an_exact_lattice_line_is_still_recorded_and_a_lattice_diagonal_is_not() {
    assert_eq!(infer(-20.0, 10.0, 180.0, 10.0, 5.0), Some("horizontal"));
    assert_eq!(infer(15.0, -35.0, 15.0, 165.0, 5.0), Some("vertical"));
    assert_eq!(infer(-20.0, 10.0, -15.0, 15.0, 5.0), None);
    assert_eq!(infer(-20.0, 10.0, 80.0, 35.0, 5.0), None);
}

#[test]
fn an_end_off_the_lattice_falls_back_to_the_guess() {
    assert_eq!(infer(10.0, -15.0, 210.0, -10.7, 5.0), Some("horizontal"));
    assert_eq!(infer(10.7, -15.0, 210.0, -10.0, 5.0), Some("horizontal"));
}

#[test]
fn any_lattice_works_since_it_follows_the_zoom() {
    for step in [0.01, 0.1, 1.0, 5.0, 20.0, 50.0] {
        let (x0, y0) = (-3.0 * step, 7.0 * step);
        assert_eq!(infer(x0, y0, x0 + 40.0 * step, y0 + step, step), None, "step {step}");
        assert_eq!(infer(x0, y0, x0 + 40.0 * step, y0, step), Some("horizontal"), "step {step}");
    }
}

#[test]
fn the_grid_never_records_more_than_the_guess() {
    let cases = [
        (5.0, 5.0, 105.0, 5.0),
        (10.0, -20.0, 10.0, 60.0),
        (10.0, -15.0, 210.0, -10.0),
        (-20.0, 10.0, -15.0, 15.0),
        (-20.0, 10.0, 80.0, 35.0),
        (-20.0, 10.0, 15.0, 15.0),
    ];
    let mut answered = 0;
    for (x1, y1, x2, y2) in cases {
        if let Some(k) = infer(x1, y1, x2, y2, 5.0) {
            answered += 1;
            assert_eq!(infer(x1, y1, x2, y2, 0.0), Some(k), "{x1} {y1} {x2} {y2}");
        }
    }
    assert_eq!(answered, 2);
}

#[test]
fn a_degenerate_lattice_line_and_non_numbers_get_nothing() {
    assert_eq!(infer(10.0, 10.0, 10.0, 10.0, 5.0), None);
    assert_eq!(infer(f64::NAN, 3.0, 17.0, 3.0, 5.0), None);
    assert_eq!(infer(4.0, 3.0, f64::INFINITY, 3.0, 5.0), None);
}

#[test]
fn on_lattice_scales_with_the_step() {
    assert_eq!(
        [
            on_lattice(-15.0, 5.0),
            on_lattice(2.5, 5.0),
            on_lattice(0.03, 0.01),
            on_lattice(0.005, 0.01),
            on_lattice(150.0, 50.0),
            on_lattice(175.0, 50.0),
            on_lattice(15.0 + 1e-12, 5.0),
            on_lattice(5.0, 0.0),
            on_lattice(5.0, f64::NAN),
            on_lattice(f64::NAN, 5.0),
        ],
        [true, false, true, false, true, false, true, false, false, false]
    );
}

#[test]
fn a_zero_tolerance_keeps_only_the_exact_rules() {
    let at = |x1: f64, y1: f64, x2: f64, y2: f64, tol: f64| {
        infer_line_direction(DVec2::new(x1, y1), DVec2::new(x2, y2), 0.0, tol)
    };
    assert_eq!(at(20.0, 5.0, 20.0, -3.0, 0.0), Some("vertical"));
    assert_eq!(at(-4.0, 3.0, 17.3, 3.0, 0.0), Some("horizontal"));
    assert_eq!(at(20.0, 5.0, 20.2, 0.0, 0.0), None);
    assert_eq!(at(20.0, 5.0, 20.2, 0.0, INFER_TOL_DEG), Some("vertical"));
}
