use super::*;

const PX: f64 = 0.13;

#[test]
fn the_number_is_kept_to_what_a_pixel_can_tell_apart() {
    assert_eq!([0.13, 0.1, 0.099, 2.7, -0.13, 1e-7].map(|p| quantum(p, false)), [0.1, 0.1, 0.01, 1.0, 0.1, 0.001]);
    assert_eq!(quantum(0.13, true), 0.01);
    assert_eq!(quantum(f64::NAN, false), 0.001);
    assert_eq!([0.1, 0.03, 1.0].map(round_gap), [5.0, 1.0, 50.0]);
}

#[test]
fn every_pixel_moves_the_value_and_none_makes_it_jump() {
    let at = |px: f64| follow(13.37 + px * PX, 13.37, PX, false);
    assert_eq!(at(0.0), 13.37);
    let mut still = 0;
    for px in -400..400 {
        let (a, b) = (at(f64::from(px)), at(f64::from(px + 1)));
        assert!(b >= a && b - a <= 2.0 * PX + 0.1 + 1e-9, "{px}: {a} to {b}");
        still += usize::from(a == b);
        assert!((a - (13.37 + f64::from(px) * PX)).abs() <= 2.0 * PX + 0.05 + 1e-9, "{px}: {a}");
    }
    // Rests of 4 px at each of the 21 round values and at the start.
    assert!(still < 22 * 5, "{still} of 800 pixels did nothing");
}

#[test]
fn a_target_pulls_within_four_pixels_and_lets_go_without_a_jump() {
    let at = |px: f64| pull(20.0 + px * PX, &[(20.0, 0)], PX * REACH_PX);
    assert_eq!([at(1.9), at(-1.9)], [(20.0, Some(0)); 2]);
    assert!(((at(3.0).0 - 20.0) / PX - 2.0).abs() < 1e-9, "half way out it has caught up half");
    assert_eq!(at(3.0).1, None);
    assert!(((at(4.0).0 - 20.0) / PX - 4.0).abs() < 1e-9);
}

#[test]
fn close_targets_of_one_rank_share_the_way_and_a_better_one_wins() {
    let two = [(10.0, 1), (10.4, 1)];
    assert_eq!(pull(10.05, &two, 1.0), (10.0, Some(1)));
    assert_eq!(pull(10.36, &two, 1.0), (10.4, Some(1)));
    assert!((pull(10.1999, &two, 1.0).0 - pull(10.2001, &two, 1.0).0).abs() < 0.001);
    assert_eq!(pull(10.05, &[(10.4, 0), (10.0, 1)], 1.0), (10.4, Some(0)));
}

#[test]
fn fine_steps_a_tenth_as_far_and_is_pulled_to_nothing() {
    assert_eq!(follow(15.04, 13.0, PX, true), 15.04);
    assert_eq!(follow(15.04, 13.0, PX, false), 15.0);
    assert_eq!(follow(f64::NAN, 13.0, PX, false), 13.0);
}
