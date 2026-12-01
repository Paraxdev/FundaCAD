use glam::DVec3;

use super::{
    drag_force, drag_label, drag_patch, drag_start, snap_drag, ArrowGrab, Patch, Snap, Snapped, ARROW_MIN_PX,
    FORCE_DRAG_MAX, SNAP_DEGREES,
};

fn snaps() -> Vec<Snap> {
    vec![
        Snap { word: "-Z", dir: [0., 0., -1.] },
        Snap { word: "+X", dir: [1., 0., 0.] },
        Snap { word: "+Y", dir: [0., 1., 0.] },
    ]
}

fn grab() -> ArrowGrab {
    ArrowGrab { load: 2, force: 1000., snaps: snaps() }
}

// Looking along +Y, so +Y faces the camera and X and Z lie in the drag plane.
const VIEW: DVec3 = DVec3::Y;

#[test]
fn a_drag_near_an_axis_snaps_onto_it_and_measures_along_it() {
    let v = DVec3::new(0.1, 0., -2.);
    let s = snap_drag(v, VIEW, &snaps(), SNAP_DEGREES).unwrap();
    assert_eq!((s.snap, s.dir), (Some(0), DVec3::NEG_Z));
    assert!((s.length - 2.).abs() < 1e-12);
}

#[test]
fn a_drag_between_axes_takes_a_custom_vector_and_one_facing_the_camera_is_skipped() {
    let s = snap_drag(DVec3::new(1., 0., 1.), VIEW, &snaps(), SNAP_DEGREES).unwrap();
    assert_eq!(s.snap, None);
    assert!(s.dir.distance(DVec3::new(1., 0., 1.).normalize()) < 1e-12);
    assert!((s.length - 2f64.sqrt()).abs() < 1e-12);
    let into_view = DVec3::new(0., 0., 0.01);
    assert_ne!(snap_drag(into_view, VIEW, &snaps(), SNAP_DEGREES).unwrap().snap, Some(2));
    assert_eq!(snap_drag(DVec3::ZERO, VIEW, &snaps(), SNAP_DEGREES), None);
}

#[test]
fn a_tie_keeps_the_first_snap_so_a_drag_along_the_arrow_keeps_its_name() {
    let mut s = snaps();
    s.push(Snap { word: "into", dir: [0., 0., -1.] });
    assert_eq!(snap_drag(DVec3::NEG_Z, VIEW, &s, SNAP_DEGREES).unwrap().snap, Some(0));
}

#[test]
fn a_press_and_release_on_the_tip_changes_nothing() {
    let start = drag_start(1000., Some(190.));
    assert_eq!((start.px, start.offset_px), (200., 10.));
    assert_eq!(drag_force(start, 190. + start.offset_px), 1000.);
}

#[test]
fn doubling_the_arrow_is_eight_times_the_force_and_the_drag_is_capped() {
    let start = drag_start(8., None);
    assert_eq!(start.px, 40.);
    assert_eq!(drag_force(start, 80.), 64.);
    assert_eq!(drag_force(drag_start(1e5, None), 1e4), FORCE_DRAG_MAX);
    let nothing = drag_start(0., None);
    assert_eq!(nothing.px, ARROW_MIN_PX);
    assert!((nothing.force - 0.512).abs() < 1e-12);
}

#[test]
fn the_patch_names_a_snap_or_rounds_a_custom_vector() {
    let start = drag_start(1000., None);
    let snapped = Snapped { snap: Some(1), dir: DVec3::X, length: 2. };
    let p = drag_patch(&grab(), &snapped, 0.01, start);
    assert_eq!(p, Patch { load: 2, word: "+X", custom: None, force: 1000. });
    assert_eq!(drag_label(&p), "1000 N, right (+X)");
    let custom = Snapped { snap: None, dir: DVec3::new(1., 0., 1.).normalize(), length: 1. };
    let p = drag_patch(&grab(), &custom, 0.01, start);
    assert_eq!((p.word, p.custom, p.force), ("custom", Some([0.707, 0., 0.707]), 120.));
    assert_eq!(drag_label(&p), "120 N");
}

#[test]
fn a_snap_onto_a_custom_own_direction_writes_its_vector() {
    let g = ArrowGrab { load: 2, force: 10., snaps: vec![Snap { word: "custom", dir: [0., 0., -1.] }] };
    let snapped = Snapped { snap: Some(0), dir: DVec3::NEG_Z, length: 1. };
    let p = drag_patch(&g, &snapped, 0.01, drag_start(10., None));
    assert_eq!((p.word, p.custom), ("custom", Some([0., 0., -1.])));
    assert!(!drag_label(&p).contains(','), "{}", drag_label(&p));
}
