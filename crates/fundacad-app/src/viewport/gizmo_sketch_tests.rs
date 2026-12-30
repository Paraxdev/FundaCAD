use glam::DVec2;
use serde_json::json;

use super::{outline, reading, Drag, HANDLES};
use crate::prefs::units::Unit;
use crate::sketch::modify::Similarity;
use crate::viewport::gizmo::{feel, Handle};

fn d(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

#[test]
fn the_in_plane_handles_are_fundacad_1s() {
    let shapes = outline(d(5.0, 5.0), 0.1);
    assert_eq!(shapes.iter().map(|(h, _)| *h).collect::<Vec<_>>(), HANDLES);
    let arrow = &shapes.iter().find(|(h, _)| *h == Handle::Arrow(1)).unwrap().1;
    assert_eq!(arrow[0], d(5.0, 5.0));
    assert!((arrow[1] - d(5.0, 5.0 + f64::from(feel::MOVE_ARROW) * 0.1)).length() < 1e-9);
    let ring = &shapes.iter().find(|(h, _)| *h == Handle::Ring(2)).unwrap().1;
    assert!(ring.iter().all(|p| ((*p - d(5.0, 5.0)).length() - f64::from(feel::RING) * 0.1).abs() < 1e-9));
}

#[test]
fn an_arrow_slides_along_its_own_axis_on_the_move_step() {
    let mut g = Drag::new(Handle::Arrow(0), d(0.0, 0.0), d(5.0, 0.0), d(10.0, 10.0), 0.1);
    let s = g.pose(d(8.13, 4.0), false);
    assert_eq!(s.t, d(3.0, 0.0));
    assert_eq!(s.f, 1.0);
    let s = g.pose(d(8.13, 4.0), true);
    assert!((s.t.x - 3.15).abs() < 1e-9 && s.t.y == 0.0);
}

#[test]
fn the_square_slides_both_ways() {
    let mut g = Drag::new(Handle::Plane(2), d(0.0, 0.0), d(2.0, 2.0), d(10.0, 10.0), 0.1);
    assert_eq!(g.pose(d(4.0, -1.0), false).t, d(2.0, -3.0));
}

#[test]
fn the_ring_turns_in_15_degree_steps_and_keeps_counting_past_the_seam() {
    let mut g = Drag::new(Handle::Ring(2), d(0.0, 0.0), d(1.0, 0.0), d(10.0, 10.0), 0.1);
    let at = |deg: f64| DVec2::from_angle(deg.to_radians());
    assert_eq!(g.pose(at(37.0), false).angle, 30.0);
    assert_eq!(g.pose(at(37.0), true).angle, 37.0);
    for a in [120.0, 179.0, -170.0, -100.0] {
        g.pose(at(a), false);
    }
    assert_eq!(g.pose(at(-90.0), false).angle, 270.0);
}

#[test]
fn a_cube_resizes_evenly_about_the_centre_and_never_to_nothing() {
    let mut g = Drag::new(Handle::Cube(0), d(0.0, 0.0), d(10.0, 0.0), d(20.0, 4.0), 0.1);
    let s = g.pose(d(15.0, 7.0), false);
    assert!((s.f - 1.5).abs() < 1e-9);
    assert_eq!(s.t, DVec2::ZERO);
    assert!(g.pose(d(-5.0, 0.0), false).f > 0.0);
}

#[test]
fn a_pose_moves_a_shape_scaled_then_turned_then_slid() {
    let s = Similarity { pivot: d(0.0, 0.0), f: 2.0, angle: 90.0, t: d(1.0, 0.0) };
    let l = s.apply(&json!({"type": "line", "x1": 1, "y1": 0, "x2": 2, "y2": 0}));
    assert!((l["x1"].as_f64().unwrap() - 1.0).abs() < 1e-9 && (l["y1"].as_f64().unwrap() - 2.0).abs() < 1e-9);
    assert_eq!(s.keys(), ["angle", "radius", "width", "height", "boxWidth", "rx", "ry"]);
    assert!(Similarity::identity(d(3.0, 3.0)).is_identity());
}

#[test]
fn the_readout_names_the_held_value() {
    let s = Similarity { pivot: DVec2::ZERO, f: 1.25, angle: 45.0, t: d(3.0, -2.0) };
    assert_eq!(reading(Handle::Arrow(0), &s, Unit::Mm), "3 mm");
    assert_eq!(reading(Handle::Plane(2), &s, Unit::Mm), "3 mm, -2 mm");
    assert_eq!(reading(Handle::Cube(1), &s, Unit::Mm), "×1.25");
    assert_eq!(reading(Handle::Ring(2), &s, Unit::Mm), feel::format_turn(45.0));
}
