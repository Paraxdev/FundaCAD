use super::super::{knob_moves, slider_value};
use super::{apply_reason, matches, material, selected_bodies, selected_faces, usage, worn_by, worn_by_faces, Pick};
use serde_json::json;

#[test]
fn apply_takes_the_whole_bodies_once_each() {
    let face = Pick::Face { body: "b3".into(), face: 2, point: [0.0; 3], normal: [0.0, 0.0, 1.0] };
    let picks = vec![
        Pick::Body { body: "b1".into() },
        face,
        Pick::Body { body: "b2".into() },
        Pick::Body { body: "b1".into() },
    ];
    assert_eq!(selected_bodies(&picks), ["b1", "b2"]);
}

#[test]
fn the_selection_wears_a_material_only_when_every_body_does() {
    let mut d = json!({}).as_object().unwrap().clone();
    material::assign(&mut d, &["b1".into(), "b2".into()], Some("gold"));
    material::assign(&mut d, &["b3".into()], Some("steel"));
    assert_eq!(worn_by(Some(&d), &["b1".into(), "b2".into()]).as_deref(), Some("gold"));
    assert_eq!(worn_by(Some(&d), &["b1".into(), "b3".into()]), None);
    assert_eq!(worn_by(Some(&d), &["b4".into()]), None);
    assert_eq!(worn_by(Some(&d), &[]), None);
}

#[test]
fn a_slider_writes_only_when_its_knob_moves() {
    let depth_write = |stored: f32, frac: f32| {
        let (lo, hi) = material::TINT_DEPTH_RANGE;
        Some(slider_value(lo, hi, 1.0, frac)).filter(|v| knob_moves(lo, hi, stored, *v))
    };
    assert_eq!(depth_write(20.0, 0.25), Some(51.0));
    assert_eq!(depth_write(20.0, 19.0 / 199.0), None);
    assert_eq!(depth_write(20.0, 20.0 / 199.0), Some(21.0));
    assert_eq!(depth_write(350.0, 1.0), None, "a depth stored past the track reads at its end");
    assert_eq!(depth_write(0.0, 0.0), None);
    assert_eq!(depth_write(0.0, 0.002), None);
    assert_eq!(depth_write(0.0, 0.004), Some(2.0));
    assert_eq!(depth_write(37.0, 0.9), Some(180.0));
}

#[test]
fn picked_faces_wear_their_own_material_or_their_body_s() {
    let face = |body: &str, face| Pick::Face { body: body.into(), face, point: [0.0; 3], normal: [0.0, 0.0, 1.0] };
    let picks = vec![face("b1", 2), Pick::Body { body: "b2".into() }, face("b1", 2), face("b1", 3)];
    assert_eq!(selected_faces(&picks), [("b1".to_string(), 2), ("b1".to_string(), 3)]);
    let mut d = json!({}).as_object().unwrap().clone();
    material::assign(&mut d, &["b1".into()], Some("gold"));
    material::assign(&mut d, &["b2".into()], Some("steel"));
    material::assign_faces(&mut d, &[("b1".into(), 2)], Some("steel"));
    let worn = |faces: &[(&str, u32)]| {
        let faces: Vec<(String, u32)> = faces.iter().map(|(b, f)| (b.to_string(), *f)).collect();
        worn_by_faces(Some(&d), &faces)
    };
    assert_eq!(worn(&[("b1", 2)]).as_deref(), Some("steel"));
    assert_eq!(worn(&[("b1", 3)]).as_deref(), Some("gold"), "a face of its body's material wears that");
    assert_eq!(worn(&[("b1", 2), ("b1", 3)]), None);
    assert_eq!(worn(&[("b1", 2), ("b2", 7)]).as_deref(), Some("steel"));

    let used = usage(Some(&d), ["b1", "b2", "b3"]);
    assert_eq!(used.get("gold"), Some(&(1, 0)));
    assert_eq!(used.get("steel"), Some(&(1, 1)), "bodies and faces are two counts");
}

#[test]
fn the_search_finds_a_material_by_name_finish_or_colour_in_any_case() {
    assert!(matches("", "Steel", "Glossy metallic", 0x8a8f96));
    assert!(matches("  STEEL ", "Brushed steel", "Glossy", 0));
    assert!(matches("metal", "Steel", "Glossy metallic", 0));
    assert!(matches("#ff0000", "Red", "Matte", 0xff0000));
    assert!(!matches("brass", "Steel", "Glossy metallic", 0));
    assert!(matches("aluminium", "Aluminum", "", 0), "the old spelling finds the new name");
    assert!(matches("alumini", "Aluminium", "", 0) && matches("gre", "Felt, grey", "", 0), "half typed old names");
    assert!(matches("gray", "Felt, grey", "", 0), "the new spelling finds a stored old name");
}

#[test]
fn a_greyed_apply_says_what_is_missing() {
    assert_eq!(apply_reason(0, true), Some("render.mat.applyReason"));
    assert_eq!(apply_reason(0, false), Some("render.mat.applyReason"));
    assert_eq!(apply_reason(2, false), Some("render.mat.applyPick"));
    assert_eq!(apply_reason(2, true), None);
}
