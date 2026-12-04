use serde_json::{json, Map, Value};

use super::{applies, label, placed, rule, short, start};
use crate::inspector::{self, Row};
use crate::selection::{Pick, Selection};

/// The inspector reads texture from the compiled in kind with dev-plugins, else from the package's ui/texture.json.
fn texture_kind() {
    if crate::plugins::features::kind("texture").is_some() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.Texture");
    for k in crate::plugins::forms::read(&dir, &["texture".to_owned()], "en") {
        let _ = crate::plugins::forms::register(k.unwrap());
    }
}

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn face(body: &str, x: f32) -> Pick {
    Pick::Face { body: body.into(), face: 0, point: [x, 0., 0.], normal: [0., 0., 1.] }
}

#[test]
fn the_rows_follow_the_pattern() {
    let knurl = obj(json!({"kind": "knurl"}));
    assert!(applies("angle", &knurl) && applies("sharpness", &knurl));
    assert!(!applies("seed", &knurl) && !applies("imagePath", &knurl) && !applies("invert", &knurl));
    let voronoi = obj(json!({"kind": "voronoi"}));
    assert!(applies("seed", &voronoi) && !applies("angle", &voronoi) && !applies("sharpness", &voronoi));
    let image = obj(json!({"kind": "image"}));
    assert!(applies("imagePath", &image) && applies("invert", &image));
    assert!(!applies("projection", &image) && !applies("seamBlend", &image));
    let faceted_waves = obj(json!({"kind": "waves", "profile": "facet"}));
    assert!(!applies("sharpness", &faceted_waves));
    assert!(applies("sharpness", &obj(json!({"kind": "waves", "profile": "round"}))));
}

#[test]
fn the_seam_row_follows_the_projection() {
    let tri = obj(json!({"kind": "hex"}));
    assert!(applies("seamBlend", &tri) && !applies("seamBand", &tri));
    let boxed = obj(json!({"kind": "hex", "projection": "box"}));
    assert!(!applies("seamBlend", &boxed) && applies("seamBand", &boxed));
}

#[test]
fn sharpness_is_named_by_the_profile() {
    assert_eq!(label("sharpness", &obj(json!({"profile": "round"}))), Some("texture.sharp.round"));
    assert_eq!(label("sharpness", &obj(json!({}))), Some("texture.sharp.facet"));
    assert_eq!(label("depth", &obj(json!({}))), None);
}

#[test]
fn faces_picked_first_are_textured_on_their_body() {
    let sel = Selection { picks: vec![face("b1", 1.), face("b2", 2.), face("b1", 3.)] };
    let s = start(&Map::new(), &sel).unwrap();
    assert_eq!(s.feature["body"], json!("b1"));
    assert_eq!(s.feature["faces"].as_array().unwrap().len(), 2);
    assert_eq!(s.feature["kind"], json!("knurl"));
    assert_eq!(s.feature["depth"], json!(0.4));
    assert!(s.arm().is_none());
}

#[test]
fn a_body_picked_first_is_textured_whole() {
    let sel = Selection { picks: vec![Pick::Body { body: "b3".into() }] };
    let s = start(&Map::new(), &sel).unwrap();
    assert_eq!(s.feature["body"], json!("b3"));
    assert!(s.feature.get("faces").is_none());
    assert!(s.need.is_empty());
}

#[test]
fn nothing_picked_asks_for_faces() {
    let s = start(&Map::new(), &Selection::default()).unwrap();
    assert_eq!(s.arm().map(|t| t.field), Some("faces"));
}

#[test]
fn a_picked_face_names_its_body() {
    let mut f = Map::new();
    placed(&mut f, "faces", &json!({"kind": "face", "point": [0, 0, 0], "body": "b7"})).unwrap();
    assert_eq!(f["body"], json!("b7"));
}

#[test]
fn faces_stay_on_one_body() {
    let mut f = obj(json!({"body": "b1", "faces": [{"kind": "face", "body": "b1"}]}));
    assert_eq!(placed(&mut f, "faces", &json!({"kind": "face", "body": "b2"})), Err("texture.status.oneBody"));
    assert!(placed(&mut f, "faces", &json!({"kind": "face", "body": "b1"})).is_ok());
    placed(&mut f, "body", &json!("b2")).unwrap();
    assert!(f.get("faces").is_none());
}

#[test]
fn a_body_alone_is_enough_to_finish() {
    assert_eq!(short(&Map::new()), Some("texture.status.pickTarget"));
    assert_eq!(short(&obj(json!({"body": "b1"}))), None);
    assert_eq!(short(&obj(json!({"faces": [{"kind": "face"}]}))), None);
}

#[test]
fn values_the_engine_refuses_are_refused() {
    texture_kind();
    assert!(rule("depth").positive && rule("scale").positive);
    assert!(rule("triBudget").integer && rule("grime").at_least == Some(0.));
    let doc = obj(json!({"features": [{"id": "f1", "type": "texture", "kind": "knurl"}]}));
    let rows = inspector::rows(&doc, "f1", &[]);
    assert!(rows.iter().any(|r| matches!(r, Row::Number(n) if n.field == "depth" && n.rule.positive)));
}

#[test]
fn the_inspector_shows_the_texture_rows() {
    texture_kind();
    let doc = obj(json!({"features": [
        {"id": "f1", "type": "box"},
        {"id": "f2", "type": "texture", "kind": "image", "depth": 0.4, "scale": 2, "imagePath": "C:/a/b.png"}
    ]}));
    let rows = inspector::rows(&doc, "f2", &[]);
    assert!(rows.iter().any(|r| matches!(r, Row::File { field: "imagePath", path: Some(p), .. } if p == "C:/a/b.png")));
    assert!(rows.iter().any(|r| matches!(r, Row::Toggle { field: "invert", .. })));
    assert!(rows.iter().any(|r| matches!(r, Row::Choice(c) if c.field == "kind" && c.current == "image")));
    assert!(!rows.iter().any(|r| matches!(r, Row::Number(n) if n.field == "angle")));
    let faces = crate::i18n::t("texture.field.faces");
    assert!(rows.iter().any(|r| matches!(r, Row::Target { label, .. } if crate::i18n::t(label) == faces)));
    assert_eq!(crate::document::meta(&doc["features"][1].as_object().cloned().unwrap()).0, "texture/texture");
}
