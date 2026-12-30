use super::*;

#[test]
fn nice_steps_round_to_the_nearest_one_two_five() {
    assert_eq!(nice_step(1.4), 1.0);
    assert_eq!(nice_step(1.5), 2.0);
    assert_eq!(nice_step(3.4), 2.0);
    assert_eq!(nice_step(3.5), 5.0);
    assert_eq!(nice_step(7.4), 5.0);
    assert_eq!(nice_step(7.5), 10.0);
    assert!((nice_step(0.03) - 0.02).abs() < 1e-12);
    assert_eq!(nice_step(0.0), 1.0);
    assert_eq!(nice_step(f64::NAN), 1.0);
}

#[test]
fn a_move_slides_in_tenths_of_the_grid_cell() {
    // 0.1 mm a pixel draws a 5 mm grid (6.4 niced), the move slides in 0.5 mm.
    assert!((move_step(0.1, false) - 0.5).abs() < 1e-12);
    assert!((move_step(0.1, true) - 0.05).abs() < 1e-12);
    assert!((move_step(1.0, false) - 5.0).abs() < 1e-12);
    assert_eq!(move_step(1e-7, true), 0.001);
    assert_eq!(move_step(0.0, false), 0.001);
}

#[test]
fn other_handles_snap_to_a_niced_pixel() {
    assert!((drag_step(0.1, false) - 0.1).abs() < 1e-12);
    assert!((drag_step(0.13, false) - 0.1).abs() < 1e-12);
    assert!((drag_step(0.3, false) - 0.2).abs() < 1e-12);
    assert!((drag_step(0.3, true) - 0.02).abs() < 1e-12);
    assert_eq!(drag_step(-1.0, false), 0.001);
    assert_eq!(step(Kind::Linear, 0.1, false), drag_step(0.1, false));
    assert_eq!(step(Kind::Move, 0.1, false), move_step(0.1, false));
}

#[test]
fn move_arrows_are_larger_than_pattern_arrows() {
    assert_eq!(arrow(Kind::Move), Arrow { length: 95.0, head: 22.4, head_r: 6.4, shaft: 4.4 });
    for k in [Kind::Linear, Kind::Rect, Kind::Circular, Kind::Split, Kind::Draft, Kind::OffsetFace] {
        assert_eq!(arrow(k), Arrow { length: 45.0, head: 11.0, head_r: 3.6, shaft: 2.2 });
    }
    assert_eq!(grab(Handle::Arrow(0)), 9.0);
    assert_eq!(grab(Handle::Ring(1)), 11.0);
}

#[test]
fn the_ring_under_the_hand_thickens_and_the_held_one_lights() {
    let (r0, r1) = (Handle::Ring(0), Handle::Ring(1));
    let idle = RingLook { width: 3.0, opacity: 0.75, held: false };
    assert_eq!(ring_look(r0, None, None), idle);
    assert_eq!(ring_look(r0, Some(Handle::Arrow(0)), None), idle);
    assert_eq!(ring_look(r0, Some(r0), None), RingLook { width: 6.8, opacity: 1.0, held: false });
    assert_eq!(ring_look(r1, Some(r0), None), RingLook { width: 3.0, opacity: 0.22, held: false });
    assert_eq!(ring_look(r0, Some(r1), Some(r0)), RingLook { width: 6.8, opacity: 1.0, held: true });
    assert_eq!(ring_look(r1, None, Some(r0)), RingLook { width: 3.0, opacity: 0.1, held: false });
    assert_eq!(ring_look(r0, Some(r0), Some(Handle::Arrow(2))), idle);
}

#[test]
fn hot_and_axis_colours_are_fundacad_1s() {
    assert_eq!(HOT, 0xffe9a8);
    assert_eq!(AXIS, [0xff5a5a, 0x5ad15a, 0x5a9bff]);
    assert_eq!(axis(4), axis(1));
}

#[test]
fn squares_and_cubes_are_taken_from_inside_the_origin_and_push_by_reach() {
    assert_eq!(grab(Handle::Plane(0)), 0.0);
    assert_eq!(grab(Handle::Cube(2)), 0.0);
    assert_eq!(grab(Handle::Origin), 7.7);
    assert_eq!(grab(Handle::Push(1)), 11.0);
    assert_eq!(SNAPPED, 0x64d2ff);
}

#[test]
fn a_turn_reads_in_whole_degrees_or_one_decimal() {
    assert_eq!(format_turn(15.0), "15°");
    assert_eq!(format_turn(-0.0), "0°");
    assert_eq!(format_turn(7.25), "7.3°");
    assert_eq!(format_turn(-90.04), "-90°");
}

#[test]
fn the_push_outline_stands_off_the_profile_and_past_both_points() {
    let profile = [(0.0, 5.0), (4.5, 14.0), (1.5, 14.0), (1.5, 31.0), (4.5, 31.0), (0.0, 45.0)];
    let o = outset(&profile, PUSH_OUTLINE);
    assert_eq!(o.len(), profile.len());
    assert!(o[0].1 < profile[0].1);
    assert!(o[5].1 > profile[5].1);
    assert!(o[3].0 > profile[3].0);
    assert!(o.iter().all(|(r, _)| *r >= 0.0));
}
