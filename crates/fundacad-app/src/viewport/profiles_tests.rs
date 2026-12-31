use glam::DVec2;
use serde_json::json;

use super::{area_fill, area_of, areas, handle_areas, names, region_beats_surface, Area, Shown, FILL};
use crate::selection::Pick;
use crate::sketch::Plane;

/// A 10 by 6 rectangle at (12, 4) on XY, the area a region point inside it names.
fn area(sketch: &str) -> Area {
    let ring = vec![DVec2::new(12.0, 4.0), DVec2::new(22.0, 4.0), DVec2::new(22.0, 10.0), DVec2::new(12.0, 10.0)];
    areas::of_outlines(sketch, Plane::named("XY").unwrap(), &[ring]).remove(0)
}

#[test]
fn a_held_entry_names_its_area_by_region_point_profile_or_sketch_id() {
    let a = area("s1");
    let own = json!({"sketch":"s1"});
    let other = json!({"sketch":"s2"});
    assert!(names(&a, &json!([13.0, 5.0, 0.0]), Some(&own)));
    assert!(!names(&a, &json!([13.0, 5.0, 0.0]), Some(&other)), "a point of another sketch");
    assert!(!names(&a, &json!([30.0, 5.0, 0.0]), Some(&own)), "a point outside the area");
    assert!(!names(&a, &json!([13.0, 5.0, 0.0]), None), "a point with no sketch named");
    assert!(!names(&a, &json!([13.0, 5.0]), Some(&own)));
    assert!(names(&a, &json!({"sketch": "s1", "region": [21.0, 9.0, 0.0]}), None));
    assert!(!names(&a, &json!({"sketch": "s2", "region": [21.0, 9.0, 0.0]}), Some(&own)));
    assert!(!names(&a, &json!({"sketch": "s1"}), Some(&own)));
    assert!(names(&a, &json!("s1"), None));
    assert!(!names(&a, &json!("s2"), Some(&own)));
    assert!(!names(&a, &json!(null), Some(&own)));
}

#[test]
fn sweep_lights_only_the_chosen_area_until_the_whole_sketch_is_selected() {
    let a = area("s1");
    let mut f = json!({"type": "sweep", "profile": "s1", "region": [13.0, 5.0, 0.0]});
    assert!(names(&a, &f["profile"], Some(&f)));
    f["region"] = json!([30.0, 5.0, 0.0]);
    assert!(!names(&a, &f["profile"], Some(&f)));
    f.as_object_mut().unwrap().remove("region");
    assert!(names(&a, &f["profile"], Some(&f)));
}

#[test]
fn a_shown_area_is_always_shaded_and_lit_when_hovered_or_chosen() {
    assert_eq!(area_fill(false, false, 0x4bf9bc), (FILL, 0.18));
    assert_eq!(area_fill(false, true, 0x4bf9bc), (FILL, 0.34));
    assert_eq!(area_fill(true, false, 0x4bf9bc), (0x4bf9bc, 0.34));
}

#[test]
fn a_profile_takes_the_click_unless_a_body_stands_in_front() {
    assert!(region_beats_surface(50.0, None, 100.0, 60.0), "nothing behind");
    assert!(region_beats_surface(50.0, Some((80.0, 60.0)), 100.0, 60.0), "the body is behind the sketch");
    assert!(region_beats_surface(50.0, Some((49.9, 500.0)), 100.0, 60.0), "a sketch on part of the face it lies on");
    assert!(!region_beats_surface(50.0, Some((30.0, 500.0)), 100.0, 60.0), "the body hides the sketch");
}

#[test]
fn a_profile_tracing_its_whole_face_leaves_the_click_to_the_face() {
    assert!(!region_beats_surface(50.0, Some((50.0, 60.0)), 100.0, 60.0), "same area");
    assert!(!region_beats_surface(50.0, Some((49.9, 60.0)), 100.0, 61.0), "within 2%");
    assert!(region_beats_surface(50.0, Some((50.0, 60.0)), 100.0, 50.0), "a smaller profile on the face");
    assert!(region_beats_surface(50.0, Some((50.0, 0.0)), 100.0, 60.0), "no face area");
}

#[test]
fn an_area_counts_its_outline_less_its_holes() {
    let mut a = area("s1");
    assert!((area_of(&a) - 60.0).abs() < 1e-9);
    a.holes.push(vec![DVec2::new(13.0, 5.0), DVec2::new(15.0, 5.0), DVec2::new(15.0, 7.0), DVec2::new(13.0, 7.0)]);
    assert!((area_of(&a) - 56.0).abs() < 1e-9);
}

#[test]
fn a_sketch_picked_by_its_line_gets_the_arrow_only_with_one_closed_area() {
    let shown = |n: usize| Shown {
        sketch: "s1".into(),
        plane: Plane::named("XY").unwrap(),
        lines: vec![],
        marks: vec![],
        areas: (0..n).map(|_| area("s1")).collect(),
    };
    let line = [Pick::Sketch { feature: "s1".into() }];
    let (n, points) = handle_areas(&line, &[shown(1)]).unwrap();
    assert_eq!(n, glam::DVec3::Z);
    assert_eq!(points, vec![area("s1").point]);
    assert!(handle_areas(&line, &[shown(2)]).is_none());
    assert!(handle_areas(&line, &[shown(0)]).is_none());
    let two = [Pick::Sketch { feature: "s1".into() }, Pick::Sketch { feature: "s2".into() }];
    assert!(handle_areas(&two, &[shown(1)]).is_none());
}

#[test]
fn areas_picked_on_two_planes_get_no_arrow() {
    let ring = vec![DVec2::new(12.0, 4.0), DVec2::new(22.0, 4.0), DVec2::new(22.0, 10.0), DVec2::new(12.0, 10.0)];
    let on = |sketch: &str, plane: &str| {
        let a = areas::of_outlines(sketch, Plane::named(plane).unwrap(), std::slice::from_ref(&ring)).remove(0);
        let pick = Pick::Area { sketch: sketch.into(), point: a.point };
        let s = Shown {
            sketch: sketch.into(),
            plane: Plane::named(plane).unwrap(),
            lines: vec![],
            marks: vec![],
            areas: vec![a],
        };
        (pick, s)
    };
    let (a, sa) = on("s1", "XY");
    let (b, sb) = on("s2", "XY");
    let (c, sc) = on("s3", "XZ");
    let shown = [sa, sb, sc];
    assert!(handle_areas(&[a.clone(), b], &shown).is_some());
    assert!(handle_areas(&[a, c], &shown).is_none());
}

#[test]
fn the_depth_tie_scales_with_the_model() {
    assert!(!region_beats_surface(200.0, Some((200.2, 10_000.0)), 173.0, 10_000.0), "coplanar on a 173mm model");
    assert!(region_beats_surface(200.0, Some((200.2, 10_000.0)), 10.0, 10_000.0), "in front on a 10mm one");
    assert!(region_beats_surface(200.0, Some((200.2, 10_000.0)), f64::INFINITY, 10_000.0), "no usable model size");
    assert!(region_beats_surface(200.0, Some((200.2, 10_000.0)), f64::NAN, 10_000.0), "no usable model size");
    assert!(!region_beats_surface(200.0, Some((199.0, 314.0)), f64::INFINITY, 314.0), "a nearer body still hides it");
}
