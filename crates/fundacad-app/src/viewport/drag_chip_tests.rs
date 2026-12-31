use serde_json::{json, Value};

use super::DragChip;
use crate::plastic;
use fundacad_client::Doc;
use glam::Vec3;

fn doc() -> Doc {
    let v = json!({
        "features": [
            {"id": "sk1", "type": "sketch", "plane": "XY", "entities": []},
            {"id": "ex1", "type": "extrude", "sketch": "sk1", "distance": 10, "operation": "new"}
        ]
    });
    v.as_object().unwrap().clone()
}

fn chip(value: f64) -> DragChip {
    let before = doc();
    let first = plastic::grip(
        &before,
        "ex1",
        plastic::Faces { id: "body1", owners: &[], spots: &[] },
        Vec3::Z,
        Vec3::new(1.0, 1.0, 10.0),
    )
    .unwrap();
    let alt = plastic::press_pull(&before, "body1", Vec3::Z, Vec3::new(1.0, 1.0, 10.0)).ok();
    DragChip { key: "k".into(), before, first, alt, value, flipped: false, at: Vec3::ZERO }
}

fn ids(d: &Doc) -> Vec<&str> {
    d["features"].as_array().unwrap().iter().filter_map(|f| f["id"].as_str()).collect()
}

fn feature<'a>(d: &'a Doc, id: &str) -> &'a Value {
    d["features"].as_array().unwrap().iter().find(|f| f["id"] == id).unwrap()
}

#[test]
fn flipping_an_edit_puts_the_original_back_and_press_pulls_the_same_travel() {
    let c = chip(18.0);
    let d = c.flip_doc().unwrap();
    assert_eq!(ids(&d), ["sk1", "ex1", "pp1"]);
    assert_eq!(feature(&d, "ex1")["distance"], json!(10));
    assert_eq!(feature(&d, "pp1")["distance"], json!(8.0));
    assert_eq!(feature(&d, "pp1")["operation"], "join");
}

#[test]
fn flipping_back_edits_the_original_again() {
    let mut c = chip(18.0);
    c.flipped = true;
    let d = c.flip_doc().unwrap();
    assert_eq!(ids(&d), ["sk1", "ex1"]);
    assert_eq!(feature(&d, "ex1")["distance"], json!(18.0));
}

#[test]
fn a_push_inward_flips_to_a_cut() {
    let d = chip(6.0).flip_doc().unwrap();
    assert_eq!(feature(&d, "pp1")["distance"], json!(-4.0));
    assert_eq!(feature(&d, "pp1")["operation"], "cut");
}

#[test]
fn a_drag_that_added_a_press_pull_has_nothing_to_flip_to() {
    let before = doc();
    let first = plastic::press_pull(&before, "body1", Vec3::X, Vec3::new(5.0, 1.0, 1.0)).unwrap();
    let c = DragChip { key: "k".into(), before, first, alt: None, value: 3.0, flipped: false, at: Vec3::ZERO };
    assert!(c.flip_doc().is_err());
}

#[test]
fn the_chip_names_what_the_drag_did_each_way() {
    let mut c = chip(18.0);
    let edited = c.text(&c.before.clone());
    assert!(edited.contains("distance") && edited.contains("10") && edited.contains("18"), "{edited}");
    let now = c.flip_doc().unwrap();
    c.flipped = true;
    let added = c.text(&now);
    assert!(added.contains('8') && !added.contains("pp1"), "{added}");
}

#[test]
fn the_chip_counts_in_the_unit_picked() {
    crate::settings::write("unit", &"cm");
    let c = chip(18.0);
    let edited = c.text(&c.before.clone());
    assert!(edited.contains("1 to 1.8 cm"), "{edited}");
}

#[test]
fn the_chip_pins_what_the_drag_edited() {
    let c = chip(18.0);
    let mut now = c.before.clone();
    c.first.apply(&mut now, 18.0).unwrap();
    let t = c.pin_target(&now).unwrap();
    assert_eq!(plastic::pin::pin(&mut now, &t).unwrap(), "distance1");
    assert_eq!(now["paramDefs"]["distance1"]["expr"], "18");
    fundacad_core::params::edit::set_param_expr(&mut now, "distance1", "40").unwrap();
    assert_eq!(feature(&now, "ex1")["distance"], json!(40));
    assert_eq!(c.pin_target(&now), None);
}

#[test]
fn a_flipped_chip_pins_its_press_pull() {
    let mut c = chip(18.0);
    let mut now = c.flip_doc().unwrap();
    c.flipped = true;
    let t = c.pin_target(&now).unwrap();
    plastic::pin::pin(&mut now, &t).unwrap();
    fundacad_core::params::edit::set_param_expr(&mut now, "distance1", "3").unwrap();
    assert_eq!(feature(&now, "pp1")["distance"], json!(3));
    assert_eq!(feature(&now, "ex1")["distance"], json!(10));
}
