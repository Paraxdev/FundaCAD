use super::*;
use std::sync::Arc;

fn doc(v: Value) -> Doc {
    v.as_object().unwrap().clone()
}

fn body(id: &str, fields: Value) -> Arc<Body> {
    let face_owners = vec![Some("f1".to_string()); 4];
    Arc::new(Body { id: id.into(), face_owners, fields: doc(fields), ..Default::default() })
}

fn words() -> Words {
    Words { group: "Imported colors".into(), names: vec![("Red".into(), 0xd23b30), ("Blue".into(), 0x3050c8)] }
}

fn assembly() -> Doc {
    doc(json!({"features": [{"id": "f1", "type": "import", "nodes": [
        {"name": "asm", "parent": null, "color": "#d23b30"},
        {"name": "a", "parent": 0},
        {"name": "b", "parent": 0, "color": "#cad1ee"},
        {"name": "c", "parent": 0, "color": "#3050c8"},
    ]}]}))
}

const TWO_BLUE_ONE_RED: &str = r##"{"palette": ["#3050c8", "#d23b30"], "runs": [[2, 0], [1, 1], [1, null]]}"##;

fn painted() -> Value {
    serde_json::from_str(TWO_BLUE_ONE_RED).unwrap()
}

#[test]
fn a_chosen_part_color_beats_its_faces_unless_the_faces_are_asked_for() {
    let d = assembly();
    let trees = Trees::of(&d);
    let of = |node: u32, fields: Value| {
        let mut f = fields.as_object().unwrap().clone();
        f.insert("nodeRef".into(), json!(format!("f1/{node}")));
        found(&trees, &body("b", Value::Object(f)))
    };
    let faces = Pick { body: Some(0x3050c8), faces: vec![(2, 0xd23b30)] };

    let own = of(3, json!({"faceColors": painted(), "faceCount": 4})).unwrap();
    assert_eq!(own.pick(Source::Bodies), Pick { body: Some(0x3050c8), faces: vec![] });
    assert_eq!(own.pick(Source::Faces), faces);

    let unchosen = of(2, json!({"faceColors": painted(), "faceCount": 4})).unwrap();
    assert_eq!(unchosen.pick(Source::Bodies), faces, "nobody chose the default lavender");

    let above = of(1, json!({"faceCount": 4})).unwrap();
    assert_eq!(above.pick(Source::Bodies), Pick { body: Some(0xd23b30), faces: vec![] });

    let cut = of(1, json!({"faceColors": painted(), "faceCount": 5})).unwrap();
    assert_eq!(cut.pick(Source::Bodies), Pick { body: Some(0x3050c8), faces: vec![] }, "its faces were renumbered");

    assert_eq!(found(&trees, &body("b", json!({"nodeRef": "f9/1"}))), None);
}

#[test]
fn equal_colors_share_a_material_and_one_the_library_has_is_reused() {
    let mut d = doc(json!({
        "materials": [{"id": "mine", "name": "Red", "color": "#D23B30"}],
        "materialSet": 9,
        "faceMaterials": {(material::face_key("a", 3)): "mine", (material::face_key("z", 1)): "mine"},
    }));
    let pick = |c| Pick { body: Some(c), faces: vec![] };
    let two = Pick { body: Some(0xd23b30), faces: vec![(1, 0x3050c8), (2, 0x3050ca)] };
    dress(&mut d, &[("a".into(), two), ("b".into(), pick(0x3050c8))], &words());

    let worn = |k: &str, of: &str| d[k][of].as_str().map(str::to_string);
    assert_eq!(worn(material::ASSIGN_KEY, "a").as_deref(), Some("mine"));
    let blue = worn(material::ASSIGN_KEY, "b").unwrap();
    assert_eq!(worn(material::FACE_KEY, &material::face_key("a", 1)), Some(blue.clone()));
    assert_ne!(worn(material::FACE_KEY, &material::face_key("a", 2)), Some(blue.clone()));
    assert_eq!(worn(material::FACE_KEY, &material::face_key("a", 3)), None, "the body's old faces go");
    assert!(worn(material::FACE_KEY, &material::face_key("z", 1)).is_some());
    let names: Vec<&str> = d["materials"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["group"] == "Imported colors")
        .map(material::name_of)
        .collect();
    assert_eq!(names, ["Blue", "Blue 2"]);
}

#[test]
fn clearing_takes_only_the_colors_of_the_file() {
    let mut d = doc(json!({"materials": [{"id": "wood", "name": "Wood", "color": "#3050c8", "roughness": 0.9}]}));
    let own = Found { own: Some(0x3050c8), whole: Some(0x3050c8), faces: vec![], most: None };
    let of: HashMap<String, Found> = [("a".to_string(), own)].into();
    dress(&mut d, &[("a".into(), Pick { body: Some(0x3050c8), faces: vec![] })], &words());
    assert!(wears(&d, &of));
    material::assign_faces(&mut d, &[("a".into(), 1)], Some("wood"));
    undress(&mut d, &of);
    assert!(!wears(&d, &of));
    assert!(d.get(material::ASSIGN_KEY).is_none());
    assert_eq!(material::face_material(&d, "a", 1).as_deref(), Some("wood"));
}

#[test]
fn thousands_of_colored_bodies_take_no_time() {
    let picks: Vec<(String, Pick)> = (0..5000u32)
        .map(|i| (format!("b{i}"), Pick { body: Some(i * 7919 % 0xffffff), faces: vec![(1, i % 50)] }))
        .collect();
    let mut d = Doc::new();
    let began = std::time::Instant::now();
    dress(&mut d, &picks, &words());
    assert_eq!(d[material::ASSIGN_KEY].as_object().unwrap().len(), 5000);
    assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
}
