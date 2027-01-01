use serde_json::json;

use super::*;

fn face(dir: Vec3) -> Value {
    json!({"kind": "face", "by": "normal", "dir": dir})
}

fn nearest() -> Value {
    json!({"kind": "face", "by": "nearest", "point": [1, 2, 3], "body": "body1"})
}

/// A cantilever printed standing up: fixed at -X, pushed down at +X.
fn bar() -> Setup {
    let mut s = Setup::new(Some("body1".into()));
    s.layers.direction = Some(Axis::PosZ);
    s.supports[0].faces = FaceSet::of_selectors(vec![face([-1., 0., 0.])]);
    s.loads[0].faces = FaceSet::of_selectors(vec![face([1., 0., 0.])]);
    s.loads[0].direction = Direction::Axis(Axis::NegZ);
    s
}

fn wall_bracket() -> Value {
    json!({
        "body": "body1",
        "supports": [{"id": 1, "type": "fixed", "faces": [{"kind": "face", "by": "match",
            "fp": {"centroid": [0, 0, 30], "normal": [-1, 0, 0], "area": 1440, "surface": "plane"}, "body": "body1"}]}],
        "loads": [{"id": 1, "kind": "force", "faces": [{"kind": "face", "by": "match",
            "fp": {"centroid": [70, 0, 57.5], "normal": [1, 0, 0], "area": 120, "surface": "plane"}, "body": "body1"}],
            "force": 30.0, "direction": "-Z", "custom": [0.0, 0.0, -1.0], "pressure": 0.1}],
        "gravity": {"on": true, "direction": "-Z"},
        "material": "PLA",
        "custom": {"E": 2000.0, "nu": 0.35, "yield": 40.0, "density": 1.2},
        "size": null
    })
}

#[test]
fn a_new_setup_has_one_fixed_support_and_one_force_into_the_face() {
    let s = Setup::new(Some("body1".into()));
    assert_eq!(s.supports.len(), 1);
    assert_eq!(s.supports[0].kind, SupportKind::Fixed);
    assert_eq!(s.loads.len(), 1);
    assert_eq!(s.loads[0].kind, LoadKind::Force);
    assert_eq!(s.loads[0].direction, Direction::Into);
    assert_eq!(s.loads[0].force, defaults::FORCE);
    assert_eq!(s.material, "PLA");
    assert_eq!((s.made, s.layers), (Some(Made::Printed), Layers { on: true, direction: None }));
    assert!(!s.gravity.on);
    assert_eq!(s.size, None);
}

#[test]
fn rows_take_the_next_id_and_the_last_support_stays() {
    let mut s = Setup::new(None);
    s.add_support();
    s.add_load();
    s.add_load();
    assert_eq!(s.supports.iter().map(|x| x.id).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(s.loads.iter().map(|x| x.id).collect::<Vec<_>>(), [1, 2, 3]);
    s.remove_support(1);
    s.remove_support(2);
    assert_eq!(s.supports.len(), 1);
    s.remove_load(2);
    s.add_load();
    assert_eq!(s.loads.iter().map(|x| x.id).collect::<Vec<_>>(), [1, 3, 4]);
    s.remove_load(1);
    s.remove_load(3);
    s.remove_load(4);
    assert!(s.loads.is_empty());
}

#[test]
fn a_saved_study_round_trips() {
    let study = wall_bracket();
    let s = Setup::from_study(&study);
    assert_eq!(s.body.as_deref(), Some("body1"));
    assert_eq!(s.loads[0].direction, Direction::Axis(Axis::NegZ));
    assert_eq!(s.loads[0].force, 30.);
    assert!(s.gravity.on);
    assert_eq!(s.to_study(), study);
}

#[test]
fn a_study_from_before_the_making_was_asked_runs_as_it_did() {
    let s = Setup::from_study(&wall_bracket());
    assert_eq!((s.made, s.made_shown()), (None, Some(Made::Printed)));
    assert!(!s.layered());
    let r = s.request().unwrap();
    assert_eq!(r["material"], json!("PLA"));
    assert!(r.get("made").is_none() && r.get("layers").is_none(), "{r:?}");
}

#[test]
fn the_making_and_the_layers_are_saved_with_the_study() {
    let mut s = bar();
    s.custom.elongation = Some(4.);
    let study = s.to_study();
    assert_eq!(study["made"], json!("printed"));
    assert_eq!(study["layers"], json!({"on": true, "direction": "+Z"}));
    assert_eq!(Setup::from_study(&study), s);
}

#[test]
fn the_mesh_detail_is_saved_and_sent_only_when_it_is_not_standard() {
    let mut s = bar();
    for (detail, word, elements) in [
        (Detail::Coarse, json!("off"), None),
        (Detail::Standard, Value::Null, None),
        (Detail::Fine, json!("fine"), Some(60_000)),
    ] {
        s.detail = detail;
        let (study, sent) = (s.to_study(), s.request().unwrap());
        assert_eq!(study.get("refine").unwrap_or(&Value::Null), &word);
        assert_eq!(sent.get("refine").unwrap_or(&Value::Null), &word);
        assert_eq!(sent.get("maxElements").and_then(Value::as_u64), elements);
        assert_eq!(Setup::from_study(&study), s);
    }
    let mut odd = s.to_study();
    odd["refine"] = json!("finest");
    assert_eq!(Setup::from_study(&odd).detail, Detail::Standard);
}

#[test]
fn the_making_comes_first_and_brings_a_material_that_fits() {
    let mut s = bar();
    s.material = "PETG".into();
    s.set_made(Made::Molded);
    assert_eq!(s.material, "PETG", "a material made both ways stays");
    s.set_made(Made::Metal);
    let metals = materials(Some(Made::Metal));
    assert_eq!(s.material, metals[0]);
    assert_eq!(metals.last(), Some(&CUSTOM));
    assert!(!metals.contains(&"PLA"));
    assert_eq!(s.request().unwrap().get("layers"), None, "only a printed part has layers");
    s.material = CUSTOM.into();
    s.set_made(Made::Resin);
    assert_eq!(s.material, CUSTOM);
}

#[test]
fn layer_lines_need_a_way_and_another_body_asks_for_it_again() {
    let mut s = bar();
    let r = s.request().unwrap();
    assert_eq!((&r["made"], &r["layers"]), (&json!("printed"), &json!([0., 0., 1.])));
    s.set_body(Some("body1".into()));
    assert_eq!(s.layers.direction, Some(Axis::PosZ));
    s.set_body(Some("body2".into()));
    assert_eq!(s.request().unwrap_err(), "Pick which way the layers stack, or turn off Layer lines.");
    s.layers.on = false;
    assert_eq!(s.request().unwrap().get("layers"), None);
}

#[test]
fn a_match_selector_faces_by_its_fingerprint_normal_and_area() {
    let s = Setup::from_study(&wall_bracket());
    assert_eq!(s.supports[0].faces.facings, vec![Some(([-1440., 0., 0.], 1440.))]);
    assert_eq!(into_direction(&s.supports[0].faces, &[]), Some([1., 0., 0.]));
}

#[test]
fn a_blank_field_saves_its_default() {
    let mut s = bar();
    s.loads[0].force = f64::NAN;
    s.custom.e = f64::NAN;
    s.size = Some(f64::NAN);
    let study = s.to_study();
    assert_eq!(study["loads"][0]["force"], json!(defaults::FORCE));
    assert_eq!(study["custom"]["E"], json!(defaults::E));
    assert_eq!(study["size"], Value::Null);
}

#[test]
fn the_request_maps_supports_loads_and_material() {
    let r = bar().request().unwrap();
    assert_eq!(r["body"], json!("body1"));
    assert_eq!(r["supports"], json!([{"faces": [face([-1., 0., 0.])], "type": "fixed"}]));
    assert_eq!(r["loads"], json!([{"faces": [face([1., 0., 0.])], "force": [0., 0., -100.]}]));
    assert_eq!(r["material"], json!("PLA"));
    assert!(r.get("gravity").is_none());
    assert!(r.get("size").is_none());
}

#[test]
fn into_the_face_pushes_against_its_outward_normal() {
    let mut s = bar();
    s.loads[0].direction = Direction::Into;
    s.loads[0].force = 50.;
    let r = s.request().unwrap();
    assert_eq!(r["loads"][0]["force"], json!([-50., 0., 0.]));
}

#[test]
fn into_needs_every_face_to_say_which_way_it_faces() {
    let mut s = bar();
    s.loads[0].direction = Direction::Into;
    s.loads[0].faces = FaceSet::of_selectors(vec![nearest()]);
    let e = s.request().unwrap_err();
    assert!(e.starts_with("The load: a face is hidden in the view"), "{e}");
    s.loads[0].faces.facings = vec![Some(([0., 0., 3.], 3.))];
    assert_eq!(s.request().unwrap()["loads"][0]["force"], json!([0., 0., -100.]));
}

#[test]
fn opposite_faces_have_no_single_into_direction() {
    let mut s = bar();
    s.loads[0].direction = Direction::Into;
    s.loads[0].faces = FaceSet::of_selectors(vec![face([1., 0., 0.]), face([-1., 0., 0.])]);
    assert!(s.request().unwrap_err().contains("point different ways"));
}

#[test]
fn a_custom_vector_is_made_unit_then_scaled() {
    let mut s = bar();
    s.loads[0].direction = Direction::Custom;
    s.loads[0].custom = [3., 0., 4.];
    s.loads[0].force = 10.;
    assert_eq!(s.request().unwrap()["loads"][0]["force"], json!([6., 0., 8.]));
    s.loads[0].custom = [0., 0., 0.];
    assert_eq!(s.request().unwrap_err(), "The load: the custom direction is zero.");
}

#[test]
fn a_pressure_load_sends_its_pressure() {
    let mut s = bar();
    s.loads[0].kind = LoadKind::Pressure;
    s.loads[0].pressure = 0.5;
    assert_eq!(s.request().unwrap()["loads"][0], json!({"faces": [face([1., 0., 0.])], "pressure": 0.5}));
    s.loads[0].pressure = 0.;
    assert_eq!(s.request().unwrap_err(), "The load needs a pressure.");
}

#[test]
fn own_weight_alone_is_a_study_and_drops_the_untouched_load() {
    let mut s = Setup::new(Some("body1".into()));
    s.supports[0].faces = FaceSet::of_selectors(vec![face([0., 0., -1.])]);
    assert_eq!(s.request().unwrap_err(), "The load has no faces yet, place it on the body or use selected faces.");
    s.gravity = Gravity { on: true, direction: Axis::PosX };
    assert_eq!(s.request().unwrap_err(), "Pick which way the layers stack, or turn off Layer lines.");
    s.layers.on = false;
    let r = s.request().unwrap();
    assert_eq!(r["loads"], json!([]));
    assert_eq!(r["gravity"], json!([GRAVITY, 0., 0.]));
}

#[test]
fn what_is_in_the_way_is_named() {
    let mut s = bar();
    s.body = None;
    assert_eq!(s.request().unwrap_err(), "Pick the body to analyze.");
    let mut s = bar();
    s.loads.clear();
    assert_eq!(s.request().unwrap_err(), "Add a load, or turn on Own weight.");
    let mut s = bar();
    s.add_support();
    assert_eq!(s.request().unwrap_err(), "Support 2 has no faces yet, place it on the body or use selected faces.");
    let mut s = bar();
    s.loads[0].force = f64::NAN;
    assert_eq!(s.request().unwrap_err(), "The load needs a force.");
    let mut s = bar();
    s.size = Some(f64::NAN);
    assert_eq!(s.request().unwrap_err(), "The mesh size must be above 0, or blank for automatic.");
    s.size = Some(1.5);
    assert_eq!(s.request().unwrap()["size"], json!(1.5));
}

#[test]
fn a_spot_holds_only_on_a_fixed_support() {
    let mut s = bar();
    s.supports[0].spots = vec![json!({"at": [0, 0, 0], "radius": 2, "normal": [0, 0, 1]})];
    s.supports[0].kind = SupportKind::Pinned;
    assert!(s.request().unwrap_err().starts_with("The support is pinned but has a spot"));
    s.supports[0].kind = SupportKind::Fixed;
    let r = s.request().unwrap();
    assert_eq!(r["supports"][0]["spots"], json!([{"at": [0., 0., 0.], "radius": 2.}]));
}

#[test]
fn a_custom_material_is_checked_and_sent_whole() {
    let mut s = bar();
    s.material = CUSTOM.into();
    s.custom = CustomMaterial { e: 1000., nu: 0.3, yield_: 20., density: f64::NAN, elongation: None };
    assert_eq!(s.request().unwrap()["material"], json!({"E": 1000., "nu": 0.3, "yield": 20., "name": "Custom"}));
    s.gravity.on = true;
    assert_eq!(s.request().unwrap_err(), "Own weight needs the material's density in g/cm3.");
    s.custom.density = 1.1;
    assert_eq!(s.request().unwrap()["material"]["density"], json!(1.1));
    s.custom.elongation = Some(f64::NAN);
    assert_eq!(
        s.request().unwrap_err(),
        "The elongation at break must be above 0 %, or blank when you do not know it."
    );
    s.custom.elongation = Some(3.);
    assert_eq!(s.request().unwrap()["material"]["elongation"], json!(3.));
    s.custom.nu = 0.5;
    assert_eq!(s.request().unwrap_err(), "Poisson's ratio must be from 0 to below 0.5.");
    s.material = "unobtainium".into();
    assert_eq!(s.request().unwrap_err(), "Unknown material unobtainium.");
}

#[test]
fn every_material_on_offer_has_figures_and_a_name() {
    for made in Made::ALL {
        assert!(!made_label(made).starts_with("stress."), "{made:?}");
        for name in materials(Some(made)).into_iter().filter(|n| *n != CUSTOM) {
            assert!(preset(name).is_some(), "{name}");
            assert_eq!(stored_name(name), name);
            assert!(!material_label(name).starts_with("stress."), "{name}");
        }
    }
    let old = ["PLA", "PETG", "ABS", "ASA", "PA12 nylon", "PC", "aluminium 6061-T6", "steel S235"];
    assert!(old.iter().all(|n| preset(n).is_some_and(|p| p.strength.is_some())));
}

#[test]
fn both_spellings_of_aluminum_are_the_one_preset() {
    let mut study = wall_bracket();
    for name in ["aluminium 6061-T6", "aluminum 6061-T6"] {
        assert_eq!(preset(name).map(|p| p.e), Some(69000.));
        assert_eq!(material_label(name), "aluminum 6061-T6");
        study["material"] = json!(name);
        assert_eq!(Setup::from_study(&study).material, "aluminium 6061-T6");
    }
}

#[test]
fn the_face_count_reads_faces_and_spots() {
    let two = FaceSet::of_selectors(vec![nearest(), nearest()]);
    assert_eq!(face_count_label(&FaceSet::default(), 0), "No faces yet");
    assert_eq!(face_count_label(&FaceSet::of_selectors(vec![nearest()]), 0), "1 face");
    assert_eq!(face_count_label(&two, 1), "2 faces, 1 spot");
    assert_eq!(face_count_label(&FaceSet::default(), 3), "3 spots");
}

#[test]
fn the_summary_names_rows_weight_and_material() {
    let mut s = bar();
    assert_eq!(s.summary(), "1 support, 1 load, PLA, layers +Z");
    s.layers.on = false;
    assert_eq!(s.summary(), "1 support, 1 load, PLA");
    s.add_load();
    s.gravity.on = true;
    assert_eq!(s.summary(), "1 support, 2 loads, own weight -Z, PLA");
}

#[test]
fn a_mesh_face_facing_is_its_area_weighted_normal() {
    // A unit square in z = 0 facing +Z, two triangles of face 4, and one triangle of face 5 facing -Z.
    let positions = [0., 0., 0., 1., 0., 0., 1., 1., 0., 0., 1., 0.];
    let indices = [0, 1, 2, 0, 2, 3, 0, 2, 1];
    let face_ids = [4, 4, 5];
    let (n, a) = mesh_facing(&positions, &indices, &face_ids, 4).unwrap();
    assert_eq!((n, a), ([0., 0., 1.], 1.));
    let (n, _) = mesh_facing(&positions, &indices, &face_ids, 5).unwrap();
    assert_eq!(n, [0., 0., -0.5]);
    assert_eq!(mesh_facing(&positions, &indices, &face_ids, 9), None);
}

#[test]
fn repeated_or_zero_row_ids_are_renumbered_from_one() {
    let mut study = wall_bracket();
    study["loads"] = json!([{"id": 3, "force": 1.0}, {"id": 3, "force": 2.0}]);
    study["supports"] = json!([{"id": 0, "faces": []}, {"id": 7, "faces": []}]);
    let s = Setup::from_study(&study);
    assert_eq!(s.loads.iter().map(|l| l.id).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(s.supports.iter().map(|x| x.id).collect::<Vec<_>>(), [1, 7]);
}

#[test]
fn a_study_without_row_lists_is_not_read() {
    assert!(Setup::readable(&wall_bracket()));
    assert!(!Setup::readable(&json!(null)));
    assert!(!Setup::readable(&json!({"supports": [], "loads": {}})));
}

#[test]
fn a_saved_spot_without_a_size_takes_the_default_radius_and_is_kept() {
    let mut study = wall_bracket();
    study["supports"][0]["spots"] = json!([{"at": [1, 2, 3], "radius": -1}, {"at": [4, 5, 6]}]);
    let s = Setup::from_study(&study);
    assert_eq!(s.supports[0].spots.len(), 2);
    assert!(s.supports[0].spots.iter().all(|p| p["radius"] == json!(defaults::RADIUS)));
    assert_eq!(s.to_study()["supports"][0]["spots"].as_array().map(Vec::len), Some(2));
}
