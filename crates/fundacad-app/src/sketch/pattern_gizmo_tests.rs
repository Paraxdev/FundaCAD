use glam::DVec2;
use serde_json::json;

use super::*;
use crate::sketch::pattern::defaults;

fn pending(kind: &str) -> Pending {
    Pending {
        pat: defaults(kind, "p", DVec2::ZERO, &["c".into()]),
        centre: DVec2::ZERO,
        original: None,
        sweep: None,
        typed: Vec::new(),
        slot: None,
        centre_drag: false,
        grip: None,
        keep_step: kind != "patternCircular",
    }
}

fn near(a: DVec2, b: DVec2) -> bool {
    a.distance(b) < 1e-9
}

#[test]
fn the_sweep_snaps_at_a_quarter_a_half_and_a_full_turn() {
    assert_eq!(snap_sweep(94.), 90.);
    assert_eq!(snap_sweep(-176.5), -180.);
    assert_eq!(snap_sweep(355.), 360.);
    assert_eq!(snap_sweep(500.), 360.);
    assert_eq!(snap_sweep(127.4), 127.);
    assert_eq!(snap_sweep(83.), 83.);
    assert_eq!(snap_sweep(0.2), 1.);
    assert_eq!(snap_sweep(-0.2), -1.);
}

#[test]
fn a_ring_starts_full_and_its_count_holds_at_two() {
    let mut q = pending("patternCircular");
    assert_eq!(q.value("angle"), Some(360.));
    assert!(q.set_count("count", 1.));
    assert_eq!(q.value("count"), Some(2.));
    assert!(!q.step_count("count", -1.));
    assert_eq!(q.value("count"), Some(2.));
    assert!(!q.set("count", 0.), "a typed count holds at two as the chip does");
    assert_eq!(q.value("count"), Some(2.));
    assert!(q.step_count("count", 1.));
    assert_eq!(q.value("count"), Some(3.));
    assert!(!q.set_count("count", f64::NAN));
}

#[test]
fn a_new_count_spreads_over_the_sweep_or_keeps_the_step() {
    let mut q = pending("patternCircular");
    q.set_sweep(180.);
    q.set_count("count", 4.);
    assert_eq!(q.value("angle"), Some(180.));
    q.keep_step = true;
    q.set_count("count", 3.);
    assert_eq!(q.value("angle"), Some(120.));
    q.set_count("count", 9.);
    assert_eq!(q.value("angle"), Some(360.));
}

#[test]
fn the_sweep_handle_drags_from_its_copy_and_snaps() {
    let mut q = pending("patternCircular");
    let src = DVec2::new(10., 0.);
    q.grab(Grip::Sweep);
    let at = |deg: f64| DVec2::from_angle(deg.to_radians()) * 10.;
    q.drag(Grip::Sweep, at(-40.), Some(src));
    assert_eq!(q.value("angle"), Some(320.));
    q.drag(Grip::Sweep, at(-88.), Some(src));
    q.drag(Grip::Sweep, at(-180.), Some(src));
    q.drag(Grip::Sweep, at(-268.), Some(src));
    assert_eq!(q.value("angle"), Some(90.));
    q.drag(Grip::Sweep, at(-237.), Some(src));
    assert_eq!(q.value("angle"), Some(123.));
    q.drag(Grip::Sweep, at(5.), Some(src));
    assert_eq!(q.value("angle"), Some(5.));
    q.drag(Grip::Sweep, at(-3.), Some(src));
    assert_eq!(q.value("angle"), Some(-3.));
}

#[test]
fn the_sweep_handle_sits_on_the_last_copy() {
    let mut q = pending("patternCircular");
    let src = DVec2::new(10., 0.);
    q.set_sweep(90.);
    let g = q.grips(src);
    assert_eq!(g.len(), 1);
    assert!(near(g[0].2, DVec2::new(0., 10.)));
    let last = crate::sketch::pattern::expand(
        &q.pat,
        &[json!({"type": "circle", "id": "c", "x": 10, "y": 0, "radius": 1})],
        &Default::default(),
    );
    let l = last.last().unwrap();
    assert!(near(g[0].2, DVec2::new(l["x"].as_f64().unwrap(), l["y"].as_f64().unwrap())));
}

#[test]
fn a_menu_flips_the_ring_and_sets_a_preset_sweep() {
    let mut q = pending("patternCircular");
    assert!(q.set_sweep(90.));
    assert!(!q.set_sweep(90.));
    assert!(!q.set_sweep(0.));
    assert!(q.flip("count"));
    assert_eq!(q.value("angle"), Some(-90.));
}

#[test]
fn a_rect_arrow_sets_its_spacing_and_opens_its_direction() {
    let mut q = pending("patternRect");
    let src = DVec2::new(1., 1.);
    q.grab(Grip::Spacing(1));
    q.drag(Grip::Spacing(1), DVec2::new(5., 9.), Some(src));
    assert_eq!(q.value("spacingY"), Some(8.));
    assert_eq!(q.value("countY"), Some(2.));
    q.drag(Grip::Spacing(0), DVec2::new(21., 30.), Some(src));
    assert_eq!(q.value("spacingX"), Some(20.));
    assert_eq!(q.value("angle"), None);
}

#[test]
fn a_single_row_arrow_turns_the_row() {
    let mut q = pending("patternRect");
    q.drag(Grip::Spacing(0), DVec2::new(0., 12.), Some(DVec2::ZERO));
    assert_eq!(q.value("spacingX"), Some(12.));
    assert_eq!(q.value("angle"), Some(90.));
    let g = q.grips(DVec2::ZERO);
    assert!(near(g[0].2, DVec2::new(0., 12.)));
}

#[test]
fn a_rect_count_keeps_its_spacing_or_its_length() {
    let mut q = pending("patternRect");
    assert!(q.set_count("countX", 5.));
    assert_eq!(q.value("spacingX"), Some(15.));
    q.keep_step = false;
    q.set_count("countX", 3.);
    assert_eq!(q.value("spacingX"), Some(30.));
    assert!(q.set_count("countY", 0.) == false);
    assert!(q.flip("countX"));
    assert_eq!(q.value("spacingX"), Some(-30.));
}

#[test]
fn a_release_ends_a_handle_drag() {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    let id = crate::sketch::add_sketch(&mut d, json!("XY")).unwrap();
    let f = crate::sketch::feature_mut(&mut d, &id).unwrap();
    f.insert("entities".into(), json!([{"type": "circle", "id": "c", "x": 10, "y": 0, "radius": 2}]));
    let mut e = Editor::open(&d, &id).unwrap();
    e.selected = vec!["c".into()];
    e.arm(crate::sketch::Tool::Pattern("patternCircular"));
    assert!(e.pattern_grips().is_empty(), "the centre starts on the source");
    assert!(e.pattern_grab(DVec2::new(10., 0.), 1.));
    e.pattern_follow(DVec2::ZERO, 0.);
    assert!(e.pattern_release());
    assert_eq!(e.pattern_grips().len(), 1);
    e.pattern_grab_grip(Grip::Sweep);
    e.pattern_follow(DVec2::new(0., -10.), 0.);
    assert_eq!(e.pattern.as_ref().unwrap().value("angle"), Some(270.));
    assert!(e.pattern_release());
    e.pattern_follow(DVec2::new(10., 1.), 0.);
    assert_eq!(e.pattern.as_ref().unwrap().value("angle"), Some(270.));
    let label = e.pattern_commit();
    assert!(label.is_some());
    assert_eq!(e.patterns[0]["angle"], 270.0);
}

#[test]
fn a_typed_count_spreads_or_keeps_step_and_a_typed_sweep_stays_in_a_turn() {
    let mut q = pending("patternRect");
    q.keep_step = false;
    assert!(q.set("countX", 5.));
    assert_eq!(q.value("spacingX"), Some(7.5));
    assert_eq!(q.typed, ["countX"]);
    let mut r = pending("patternCircular");
    r.set_sweep(180.);
    r.keep_step = true;
    assert!(r.set("count", 3.));
    assert_eq!(r.value("angle"), Some(72.));
    assert!(r.set("angle", 500.));
    assert_eq!(r.value("angle"), Some(360.));
    assert!(!r.set("angle", 0.));
    assert!(!r.set("angle", 0.04));
    assert_eq!(r.value("angle"), Some(360.));
    assert!(r.set("angle", -720.));
    assert_eq!(r.value("angle"), Some(-360.));
}

#[test]
fn a_scrub_spreads_over_the_span_it_started_with() {
    let mut q = pending("patternRect");
    q.keep_step = false;
    q.pat["countX"] = json!(2.);
    q.pat["spacingX"] = json!(10.);
    let start = q.pat.clone();
    let mut drift = q.clone();
    for n in [4., 5., 7., 2.] {
        q.scrub_count(&start, "countX", n);
        drift.set_count("countX", n);
    }
    assert_eq!(q.value("spacingX"), Some(10.));
    assert_ne!(drift.value("spacingX"), Some(10.), "stepping from each rounded value drifts");
    assert!(!q.scrub_count(&start, "countX", 2.));
    q.pat["spacingX"] = json!(0.3);
    let start = q.pat.clone();
    assert!(q.scrub_count(&start, "countX", 50.));
    assert_eq!(q.value("spacingX"), Some(0.1));
}

#[test]
fn a_ring_keeping_its_step_never_closes_to_no_sweep() {
    let mut q = pending("patternCircular");
    q.keep_step = true;
    q.pat["count"] = json!(20.);
    q.pat["angle"] = json!(0.5);
    let start = q.pat.clone();
    assert!(q.scrub_count(&start, "count", 2.));
    assert_eq!(q.value("angle"), Some(0.1));
    assert_eq!(q.value("count"), Some(2.));
}

#[test]
fn a_single_copy_row_dragged_out_gains_a_copy() {
    let mut q = pending("patternRect");
    q.pat["countX"] = json!(1.);
    q.drag(Grip::Spacing(0), DVec2::new(12., 0.), Some(DVec2::ZERO));
    assert_eq!(q.value("countX"), Some(2.));
    assert_eq!(q.value("spacingX"), Some(12.));
}

#[test]
fn circling_on_past_a_full_turn_holds_it() {
    let mut q = pending("patternCircular");
    let src = DVec2::new(10., 0.);
    q.grab(Grip::Sweep);
    let at = |deg: f64| DVec2::from_angle(deg.to_radians()) * 10.;
    for deg in (10..=750).step_by(30) {
        q.drag(Grip::Sweep, at(deg as f64), Some(src));
        assert_eq!(q.value("angle"), Some(360.), "at {deg}");
    }
    for deg in [20., 0., -10.] {
        q.drag(Grip::Sweep, at(deg), Some(src));
    }
    assert_eq!(q.value("angle"), Some(350.));
}

#[test]
fn symmetric_toggles_on_a_row_and_a_part_ring_but_not_a_full_turn() {
    let mut r = pending("patternRect");
    assert!(r.toggle_symmetric());
    assert_eq!(r.pat["symmetric"], json!(true));
    assert!(r.toggle_symmetric());
    assert!(r.pat.get("symmetric").is_none(), "off drops the field");
    let mut c = pending("patternCircular");
    assert!(c.full_turn());
    assert!(!c.toggle_symmetric());
    c.set_sweep(90.);
    assert!(c.toggle_symmetric());
    c.set_sweep(360.);
    assert!(c.pat.get("symmetric").is_none(), "a full turn drops the flag its menu cannot clear");
}
