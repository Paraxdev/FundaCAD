use super::*;
use serde_json::json;

fn doc() -> Doc {
    json!({"version": 10, "parameters": {}, "features": []}).as_object().unwrap().clone()
}

#[test]
fn the_starter_set_is_fundacad_1s_in_its_order_and_normal_form() {
    let ids: Vec<_> = STARTER.iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), 19);
    assert_eq!((ids[0], ids[7], ids[18]), ("m-aluminium", "m-carpaint", "m-emitter"));
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len());
    assert_eq!(
        STARTER[7].to_json(),
        json!({"id": "m-carpaint", "name": "Car paint, red", "color": "#a51321", "metalness": 0.55, "roughness": 0.38, "clearcoat": 1})
    );
    assert_eq!(
        STARTER[15].to_json(),
        json!({"id": "m-glass-tinted", "name": "Glass, tinted", "color": "#d8efe6", "metalness": 0, "roughness": 0.05,
            "opacity": 0.2, "attenuationColor": "#2a8f6a", "attenuationDistance": 20})
    );
    for p in &STARTER {
        let f = finish_of(&p.to_json()).expect(p.id);
        for (k, v) in p.fields {
            if let Some(field) = Field::ALL.iter().find(|f| f.key() == *k) {
                assert_ne!(*v as f32, field.default(), "{} keeps a default {k}", p.id);
            }
        }
        assert!(f.casts_light);
    }
    let lit = finish_of(&STARTER[18].to_json()).unwrap();
    assert_eq!((lit.color, lit.emissive), (0x42e07a, 0.8));
}

#[test]
fn colours_read_as_a_hand_typed_library_has_them() {
    assert_eq!(as_hex(&json!("#ABC")), Some(0xaabbcc));
    assert_eq!(as_hex(&json!(" b06a3b ")), Some(0xb06a3b));
    assert_eq!(as_hex(&json!("#12345")), None);
    assert_eq!(as_hex(&json!("#gggggg")), None);
    assert!(finish_of(&json!({"id": "x", "name": "x"})).is_none(), "no colour, no finish");
    let f = finish_of(&json!({"id": "x", "colour": "#fff", "roughness": 7})).unwrap();
    assert_eq!((f.color, f.roughness, f.metalness), (0xffffff, 1.0, METALNESS));
}

#[test]
fn assigning_writes_the_library_and_clearing_takes_it_back_out() {
    let mut d = doc();
    assert_eq!(library(Some(&d)).len(), 19);
    assign(&mut d, &["b1".into(), "b2".into()], Some("m-gold"));
    assert_eq!(d[ASSIGN_KEY], json!({"b1": "m-gold", "b2": "m-gold"}));
    assert_eq!(d[LIBRARY_KEY].as_array().unwrap().len(), 19);
    assert_eq!(body_material(&d, "b1").as_deref(), Some("m-gold"));
    assign(&mut d, &["b1".into()], Some("m-nothing"));
    assert!(body_material(&d, "b1").is_none(), "a missing material takes it off");
    assign(&mut d, &["b2".into()], None);
    assert!(d.get(ASSIGN_KEY).is_none() && d.get(LIBRARY_KEY).is_none(), "{d:?}");
}

#[test]
fn an_edited_library_stays_with_nothing_wearing_it() {
    let mut d = doc();
    set_field(&mut d, "m-steel", Field::Emissive, 0.5).unwrap();
    let steel = library(Some(&d)).into_iter().find(|m| id_of(m) == Some("m-steel")).unwrap();
    assert_eq!(steel["emissive"], json!(0.5));
    set_field(&mut d, "m-steel", Field::Emissive, 0.0).unwrap();
    assert!(d.get(LIBRARY_KEY).is_none(), "back to the starter set");
    set_field(&mut d, "m-steel", Field::Roughness, ROUGHNESS).unwrap();
    let steel = library(Some(&d)).into_iter().find(|m| id_of(m) == Some("m-steel")).unwrap();
    assert!(steel.get("roughness").is_none(), "a default is left out");
    assert!(set_field(&mut d, "m-gone", Field::Metalness, 0.3).is_err());
}

#[test]
fn unknown_fields_ride_through_an_edit() {
    let mut d = doc();
    d.insert(LIBRARY_KEY.into(), json!([{"id": "m-a", "name": "A", "color": "#102030", "surface": {"kind": "noise"}}]));
    set_field(&mut d, "m-a", Field::Metalness, 0.7).unwrap();
    assert_eq!(d[LIBRARY_KEY][0]["surface"], json!({"kind": "noise"}));
    assert_eq!(d[LIBRARY_KEY][0]["metalness"], json!(0.7));
}

#[test]
fn materials_round_trip_through_save_and_open() {
    let dir = std::env::temp_dir().join(format!("fc2-material-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut d = doc();
    assign(&mut d, &["b1".into()], Some("m-emitter"));
    set_field(&mut d, "m-emitter", Field::Emissive, 1.0).unwrap();
    for name in ["part.funda", "part.fundab"] {
        let path = dir.join(name);
        crate::files::write(&path, &d, None).unwrap();
        let text = fundacad_format::read_document(&path, &dir.join("blobs")).unwrap();
        let back: Doc = serde_json::from_str(&text).unwrap();
        assert_eq!(back[LIBRARY_KEY], d[LIBRARY_KEY], "{name}");
        assert_eq!(back[ASSIGN_KEY], json!({"b1": "m-emitter"}), "{name}");
        assert_eq!(finishes(&back)["b1"].emissive, 1.0);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_fundacad_1_file_dresses_its_bodies() {
    let d = json!({
        "materials": [{"id": "m-x", "name": "X", "color": "#ff0000", "metalness": 1, "emissive": 0.25, "castsLight": false}],
        "bodyMaterial": {"b1": "m-x", "b2": "m-missing"}
    });
    let f = finishes(d.as_object().unwrap());
    assert_eq!(f.len(), 1);
    assert_eq!((f["b1"].metalness, f["b1"].emissive, f["b1"].casts_light), (1.0, 0.25, false));
    let rows = per_body(d.as_object(), ["b2", "b1"].into_iter());
    assert_eq!(rows[0], None);
    assert_eq!(rows[1], Some(f["b1"]));
}

#[test]
fn only_an_emissive_material_glows() {
    let plain = gpu(None);
    assert_eq!(plain, [[0.0; 4]; 2]);
    assert!(!glows(&plain));
    let chrome = finish_of(&STARTER[5].to_json()).unwrap();
    assert!(!glows(&gpu(Some(&chrome))), "a mirror reaches a glow's brightness but is not one");
    assert!(is_shiny(&chrome));
    let lit = finish_of(&STARTER[18].to_json()).unwrap();
    let rows = gpu(Some(&lit));
    assert!(glows(&rows));
    assert_eq!(rows[0][3], 1.0);
    assert!((rows[1][2] - 0.8 * MAX_EMISSIVE_INTENSITY).abs() < 1e-6);
    let plastic = finish_of(&STARTER[9].to_json()).unwrap();
    assert!(!is_shiny(&plastic));
}

#[test]
fn the_finish_words_follow_fundacad_1s_ranking() {
    let label = |i: usize| finish_label(&finish_of(&STARTER[i].to_json()).unwrap());
    assert_eq!(label(5), ("glossy", Some("metallic")));
    assert_eq!(label(13), ("glossy", Some("transparent")));
    assert_eq!(label(18), ("satin", Some("lit")));
    assert_eq!(label(11), ("matte", None));
}

#[test]
fn an_empty_library_reads_as_the_starter_set() {
    let mut d = json!({"materials": []}).as_object().unwrap().clone();
    assert_eq!(library(Some(&d)).len(), STARTER.len());
    assign(&mut d, &["b1".to_string()], Some("m-steel"));
    assert_eq!(d["materials"], Value::Array(starter_json()));
    assert_eq!(body_material(&d, "b1").as_deref(), Some("m-steel"));
    assign(&mut d, &["b1".to_string()], None);
    assert!(d.is_empty());
}

#[test]
fn material_edits_are_render_only_so_the_engine_is_not_asked_to_rebuild() {
    let before = doc();
    let mut d = before.clone();
    assign(&mut d, &["b1".into()], Some("m-carpaint"));
    set_field(&mut d, "m-carpaint", Field::Roughness, 0.2).unwrap();
    d.insert(super::super::paint::COLORS_KEY.into(), json!({"b1": 1}));
    assert_ne!(d, before);
    assert!(fundacad_client::builds_same(&before, &d));
    d.insert("features".into(), json!([{"id": "f1", "type": "box"}]));
    assert!(!fundacad_client::builds_same(&before, &d));
}
