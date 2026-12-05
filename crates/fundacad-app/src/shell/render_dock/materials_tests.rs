use super::{
    channel_frac, channel_write, depth_write, matches, material, selected_bodies, selected_faces, shows_scatter, usage,
    worn_by, worn_by_faces, Pick,
};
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
    material::assign(&mut d, &["b1".into(), "b2".into()], Some("m-gold"));
    material::assign(&mut d, &["b3".into()], Some("m-steel"));
    assert_eq!(worn_by(Some(&d), &["b1".into(), "b2".into()]).as_deref(), Some("m-gold"));
    assert_eq!(worn_by(Some(&d), &["b1".into(), "b3".into()]), None);
    assert_eq!(worn_by(Some(&d), &["b4".into()]), None);
    assert_eq!(worn_by(Some(&d), &[]), None);
}

#[test]
fn the_subsurface_colour_row_shows_only_above_zero() {
    let at = |w: f32| shows_scatter(&material::Finish { subsurface_weight: w, ..material::Finish::plain(0x3a7bd5) });
    assert_eq!([at(0.0), at(0.01), at(0.6), at(-0.2)], [false, true, true, false]);
}

#[test]
fn a_channel_slider_clamps_a_stored_radius_into_its_track() {
    assert_eq!(channel_frac(2.0), 1.0);
    assert_eq!(channel_frac(1.0), 1.0);
    assert_eq!(channel_frac(0.01), 0.0);
    assert_eq!(channel_frac(0.0), 0.0);
    assert!((channel_frac(0.34) - 1.0 / 3.0).abs() < 1e-6);
}

#[test]
fn a_channel_slider_writes_only_a_changed_value() {
    let writes = [
        channel_write(2.0, 1.0),
        channel_write(1.37, 1.0),
        channel_write(1.0, 1.0),
        channel_write(1.37, 0.98),
        channel_write(2.0, 0.6),
        channel_write(0.2, 0.0),
        channel_write(0.004, 0.0),
        channel_write(0.01, 0.0),
        channel_write(0.2, 0.25),
    ];
    assert_eq!(writes, [None, None, None, Some(0.98), Some(0.6), Some(0.01), None, None, Some(0.26)]);
}

#[test]
fn the_tint_depth_writes_whole_mm_only_when_it_moves() {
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
    material::assign(&mut d, &["b1".into()], Some("m-gold"));
    material::assign(&mut d, &["b2".into()], Some("m-steel"));
    material::assign_faces(&mut d, &[("b1".into(), 2)], Some("m-steel"));
    let worn = |faces: &[(&str, u32)]| {
        let faces: Vec<(String, u32)> = faces.iter().map(|(b, f)| (b.to_string(), *f)).collect();
        worn_by_faces(Some(&d), &faces)
    };
    assert_eq!(worn(&[("b1", 2)]).as_deref(), Some("m-steel"));
    assert_eq!(worn(&[("b1", 3)]).as_deref(), Some("m-gold"), "a face of its body's material wears that");
    assert_eq!(worn(&[("b1", 2), ("b1", 3)]), None);
    assert_eq!(worn(&[("b1", 2), ("b2", 7)]).as_deref(), Some("m-steel"));

    let used = usage(Some(&d), ["b1", "b2", "b3"]);
    assert_eq!(used.get("m-gold"), Some(&(1, 0)));
    assert_eq!(used.get("m-steel"), Some(&(1, 1)), "bodies and faces are two counts");
}

#[test]
fn the_search_finds_a_material_by_name_finish_or_colour_in_any_case() {
    assert!(matches("", "Steel", "Glossy metallic", 0x8a8f96));
    assert!(matches("  STEEL ", "Brushed steel", "Glossy", 0));
    assert!(matches("metal", "Steel", "Glossy metallic", 0));
    assert!(matches("#ff0000", "Red", "Matte", 0xff0000));
    assert!(!matches("brass", "Steel", "Glossy metallic", 0));
}
