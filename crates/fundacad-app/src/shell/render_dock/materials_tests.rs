use super::{material, selected_bodies, worn_by, Pick};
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
