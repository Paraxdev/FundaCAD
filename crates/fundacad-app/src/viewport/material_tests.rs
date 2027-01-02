use super::super::material_library::{built_in, shipped};
use super::*;
use serde_json::json;

fn doc() -> Doc {
    json!({"version": 10, "parameters": {}, "features": []}).as_object().unwrap().clone()
}

#[test]
fn colours_read_as_a_hand_typed_library_has_them() {
    assert_eq!(as_hex(&json!("#ABC")), Some(0xaabbcc));
    assert_eq!(as_hex(&json!(" b06a3b ")), Some(0xb06a3b));
    assert_eq!(as_hex(&json!("#12345")), None);
    assert_eq!(as_hex(&json!("#gggggg")), None);
    assert!(finish_of(&json!({"id": "x", "name": "x"})).is_none(), "no colour, no finish");
    let f = finish_of(&json!({"id": "x", "colour": "#fff", "roughness": 7})).unwrap();
    assert_eq!((f.base_color, f.roughness, f.metallic), (0xffffff, 1.0, METALNESS));
}

#[test]
fn assigning_writes_the_library_and_clearing_takes_it_back_out() {
    let mut d = doc();
    assert_eq!(library(Some(&d)).len(), shipped().len());
    assign(&mut d, &["b1".into(), "b2".into()], Some("gold"));
    assert_eq!(d[ASSIGN_KEY], json!({"b1": "gold", "b2": "gold"}));
    assert_eq!(d[LIBRARY_KEY].as_array().unwrap().len(), shipped().len());
    assert_eq!(body_material(&d, "b1").as_deref(), Some("gold"));
    assign(&mut d, &["b1".into()], Some("m-nothing"));
    assert!(body_material(&d, "b1").is_none(), "a missing material takes it off");
    assign(&mut d, &["b2".into()], None);
    assert!(d.get(ASSIGN_KEY).is_none() && d.get(LIBRARY_KEY).is_none(), "{d:?}");
}

#[test]
fn an_edited_library_stays_with_nothing_wearing_it() {
    let mut d = doc();
    set_field(&mut d, "steel", Field::Emission, 0.5).unwrap();
    let steel = library(Some(&d)).into_iter().find(|m| id_of(m) == Some("steel")).unwrap();
    assert_eq!(steel["emissive"], json!(0.5));
    set_field(&mut d, "steel", Field::Emission, 0.0).unwrap();
    assert!(d.get(LIBRARY_KEY).is_none(), "back to the shipped set");
    set_field(&mut d, "steel", Field::Roughness, ROUGHNESS).unwrap();
    let steel = library(Some(&d)).into_iter().find(|m| id_of(m) == Some("steel")).unwrap();
    assert!(steel.get("roughness").is_none(), "a default is left out");
    assert!(set_field(&mut d, "m-gone", Field::Metallic, 0.3).is_err());
}

#[test]
fn unknown_fields_ride_through_an_edit() {
    let mut d = doc();
    d.insert(LIBRARY_KEY.into(), json!([{"id": "m-a", "name": "A", "color": "#102030", "surface": {"kind": "noise"}}]));
    set_field(&mut d, "m-a", Field::Metallic, 0.7).unwrap();
    assert_eq!(d[LIBRARY_KEY][0]["surface"], json!({"kind": "noise"}));
    assert_eq!(d[LIBRARY_KEY][0]["metalness"], json!(0.7));
}

#[test]
fn materials_round_trip_through_save_and_open() {
    let dir = std::env::temp_dir().join(format!("fc2-material-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut d = doc();
    assign(&mut d, &["b1".into()], Some("light-green"));
    set_field(&mut d, "light-green", Field::Emission, 1.0).unwrap();
    for name in ["part.funda", "part.fundab"] {
        let path = dir.join(name);
        crate::files::write(&path, &d, None).unwrap();
        let text = fundacad_format::read_document(&path, &dir.join("blobs")).unwrap();
        let back: Doc = serde_json::from_str(&text).unwrap();
        assert_eq!(back[LIBRARY_KEY], d[LIBRARY_KEY], "{name}");
        assert_eq!(back[ASSIGN_KEY], json!({"b1": "light-green"}), "{name}");
        assert_eq!(finishes(&back)["b1"].emission_strength, MAX_EMISSIVE_INTENSITY);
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
    assert_eq!((f["b1"].metallic, f["b1"].emission_strength, f["b1"].casts_light), (1.0, 1.0, false));
    let rows = per_body(d.as_object(), ["b2", "b1"].into_iter());
    assert_eq!(rows[0], None);
    assert_eq!(rows[1], Some(f["b1"].clone()));
}

#[test]
fn only_an_emissive_material_glows() {
    let plain = gpu(None);
    assert_eq!(plain, NO_ROWS);
    assert!(!glows(&plain));
    let chrome = starter("chrome");
    assert!(!glows(&gpu(Some(&chrome))), "a mirror reaches a glow's brightness but is not one");
    assert!(is_shiny(&chrome));
    let lit = starter("light-green");
    let rows = gpu(Some(&lit));
    assert!(glows(&rows));
    assert_eq!(rows[0][3], 1.0);
    assert!((rows[1][2] - 0.8 * MAX_EMISSIVE_INTENSITY).abs() < 1e-6);
    let plastic = starter("plastic-white");
    assert!(!is_shiny(&plastic));
}

#[test]
fn the_finish_words_follow_fundacad_1s_ranking() {
    let label = |id: &str| finish_label(&starter(id));
    assert_eq!(label("chrome"), ("glossy", Some("metallic")));
    assert_eq!(label("glass"), ("glossy", Some("transparent")));
    assert_eq!(label("light-green"), ("satin", Some("lit")));
    assert_eq!(label("rubber"), ("matte", None));
}

#[test]
fn an_empty_library_reads_as_the_shipped_set() {
    let mut d = json!({"materials": []}).as_object().unwrap().clone();
    assert_eq!(library(Some(&d)).len(), shipped().len());
    assign(&mut d, &["b1".to_string()], Some("steel"));
    assert_eq!(d["materials"], json!(shipped()));
    assert_eq!(body_material(&d, "b1").as_deref(), Some("steel"));
    assign(&mut d, &["b1".to_string()], None);
    assert!(d.is_empty());
}

#[test]
fn material_edits_are_render_only_so_the_engine_is_not_asked_to_rebuild() {
    let before = doc();
    let mut d = before.clone();
    assign(&mut d, &["b1".into()], Some("paint-gloss-red"));
    set_field(&mut d, "paint-gloss-red", Field::Roughness, 0.2).unwrap();
    d.insert(super::super::paint::COLORS_KEY.into(), json!({"b1": 1}));
    assert_ne!(d, before);
    assert!(fundacad_client::builds_same(&before, &d));
    d.insert("features".into(), json!([{"id": "f1", "type": "box"}]));
    assert!(!fundacad_client::builds_same(&before, &d));
}

fn starter(id: &str) -> Finish {
    finish_of(built_in(id).unwrap()).unwrap()
}

#[test]
fn the_glass_presets_transmit_instead_of_fading() {
    for id in ["glass", "glass-frosted", "glass-green", "diamond", "acrylic-clear"] {
        let f = starter(id);
        assert_eq!((f.transmission_weight, f.alpha), (1.0, 1.0), "{id}");
        assert!(see_through(&gpu(Some(&f))), "{id}");
    }
    assert!(starter("glass-frosted").roughness > starter("glass").roughness);
    assert_eq!(starter("acrylic-clear").ior, 1.49);
    assert_eq!(starter("diamond").ior, 2.42);
    let tinted = starter("glass-green");
    assert_eq!((tinted.absorption_color, tinted.absorption_distance), (0x2a8f6a, 30.0));
    assert!(!see_through(&gpu(Some(&starter("steel")))));
}

#[test]
fn the_subsurface_presets_carry_their_radius() {
    for id in ["wax", "jade"] {
        let f = starter(id);
        assert_eq!((f.subsurface_weight, f.transmission_weight), (1.0, 0.0), "{id}");
        assert!(f.subsurface_scale > 0.0);
    }
    let jade = starter("jade");
    assert_eq!((jade.subsurface_radius, jade.subsurface_scale), ([0.45, 1.0, 0.6], 2.0));
    assert_eq!(built_in("wax").unwrap()["subsurfaceRadius"], json!([1, 0.7, 0.4]));
}

#[test]
fn an_old_document_keeps_its_glass_and_its_defaults() {
    let old = json!({"id": "m-acrylic", "name": "Acrylic, clear", "color": "#dfeaf0", "metalness": 0, "roughness": 0.15,
        "opacity": 0.45});
    let f = finish_of(&old).unwrap();
    assert_eq!((f.transmission_weight, f.alpha, f.ior), (1.0, 1.0, IOR));
    assert_eq!((f.subsurface_weight, f.subsurface_radius, f.coat_weight), (0.0, SUBSURFACE_RADIUS, 0.0));
    let ghost = finish_of(&json!({"id": "m-mine", "color": "#dfeaf0", "opacity": 0.45})).unwrap();
    assert_eq!((ghost.transmission_weight, ghost.alpha), (0.0, 0.45), "a material of the user's own keeps its alpha");
    let chosen =
        finish_of(&json!({"id": "m-glass", "color": "#fff", "opacity": 0.5, "transmissionWeight": 0})).unwrap();
    assert_eq!((chosen.transmission_weight, chosen.alpha), (0.0, 0.5), "an explicit weight wins");
    let bad = finish_of(&json!({"id": "x", "color": "#fff", "ior": 9, "subsurfaceRadius": [1, "a", -2]})).unwrap();
    assert_eq!((bad.ior, bad.subsurface_radius), (2.5, [1.0, 0.2, 0.1]));
}

#[test]
fn the_ior_slider_writes_its_own_range_and_fields_name_their_sockets() {
    let mut d = doc();
    set_field(&mut d, "glass", Field::Ior, 1.33).unwrap();
    assert_eq!(starter_in(&d, "glass")["ior"], json!(1.33));
    set_field(&mut d, "glass", Field::Transmission, 0.5).unwrap();
    assert_eq!(starter_in(&d, "glass")["transmissionWeight"], json!(0.5));
    let sockets: Vec<_> = Field::ALL.iter().map(|f| f.socket()).collect();
    assert!(sockets.contains(&"Transmission Weight") && sockets.contains(&"Subsurface Weight"));
}

fn starter_in(d: &Doc, id: &str) -> Value {
    library(Some(d)).into_iter().find(|m| id_of(m) == Some(id)).unwrap()
}

#[test]
fn an_old_glass_can_be_turned_off_and_stays_off() {
    let mut d = json!({"version": 10, "parameters": {}, "features": [], "materials": [
        {"id": "m-glass", "name": "Glass", "color": "#ffffff", "metalness": 0, "roughness": 0.02, "opacity": 0.3}
    ]})
    .as_object()
    .unwrap()
    .clone();
    set_field(&mut d, "m-glass", Field::Transmission, 0.0).unwrap();
    let f = finish_of(&starter_in(&d, "m-glass")).unwrap();
    assert_eq!((f.transmission_weight, f.alpha), (0.0, 1.0));
    set_field(&mut d, "m-glass", Field::Roughness, 0.4).unwrap();
    assert_eq!(finish_of(&starter_in(&d, "m-glass")).unwrap().transmission_weight, 0.0);
}

#[test]
fn a_worn_body_is_see_through_from_any_transmission_or_alpha_below_one() {
    let rows = |worn: f32, t: f32, alpha: f32| {
        let mut rows = NO_ROWS;
        rows[..4].copy_from_slice(&[
            [0.3, 0.6, 0.2, worn],
            [0.1, 0.4, 0.0, 0.0],
            [t, 1.5, 0.0, alpha],
            [1.0, 0.2, 0.1, 0.0],
        ]);
        rows
    };
    assert!(!see_through(&rows(1.0, 0.0, 1.0)));
    assert!(see_through(&rows(1.0, 0.01, 1.0)));
    assert!(see_through(&rows(1.0, 0.8, 1.0)));
    assert!(see_through(&rows(1.0, 0.0, 0.99)));
    assert!(see_through(&rows(1.0, 0.8, 0.99)));
    assert!(!see_through(&rows(0.0, 0.8, 0.99)));
    assert!(!see_through(&rows(0.5, 0.8, 1.0)));
    assert!(see_through(&rows(0.51, 0.8, 1.0)));
}

fn radius_of(d: &Doc, id: &str) -> Option<Value> {
    starter_in(d, id).get("subsurfaceRadius").cloned()
}

#[test]
fn the_scatter_colour_writes_all_three_radii_and_the_default_leaves_the_entry() {
    let mut d = doc();
    set_scatter_colour(&mut d, "plastic-white", 0xff5e1a).unwrap();
    let mut want = built_in("plastic-white").unwrap().clone();
    want["subsurfaceRadius"] = json!([1, 0.37, 0.1]);
    assert_eq!(starter_in(&d, "plastic-white"), want);
    set_scatter_colour(&mut d, "plastic-white", 0xff5e00).unwrap();
    assert_eq!(radius_of(&d, "plastic-white"), Some(json!([1, 0.37, 0.01])), "black reaches the floor");
    set_scatter_colour(&mut d, "plastic-white", 0xff331a).unwrap();
    assert_eq!(radius_of(&d, "plastic-white"), None, "back at the default the key goes");
    assert!(set_scatter_colour(&mut d, "m-nothing", 0xffffff).is_err());
    assert!(set_colour(&mut d, "plastic-white", Colour::Scatter, None).is_err());
}

#[test]
fn the_scatter_colour_shows_the_stored_radii_and_old_entries_load_unchanged() {
    let m = json!({"id": "m-mine", "color": "#c08040", "subsurfaceRadius": [2.0, 0.5, 0.3]});
    let f = finish_of(&m).unwrap();
    assert_eq!(f.subsurface_radius, [2.0, 0.5, 0.3]);
    assert_eq!(scatter_colour(&f), 0xff804d, "a reach past 1 shows as full");
    assert_eq!(scatter_colour(&Finish::plain(0x808080)), 0xff331a);
}

#[test]
fn a_scatter_colour_keeps_a_reach_past_one_where_it_stays_full() {
    let mut d = lib_doc(json!([{"id": "m-a", "color": "#c08040", "subsurfaceRadius": [2.3, 0.5, 3.5]}]));
    set_scatter_colour(&mut d, "m-a", 0xff33ff).unwrap();
    assert_eq!(library(Some(&d))[0]["subsurfaceRadius"], json!([2.3, 0.2, 3.5]));
    set_scatter_colour(&mut d, "m-a", 0x8033ff).unwrap();
    assert_eq!(library(Some(&d))[0]["subsurfaceRadius"], json!([0.5, 0.2, 3.5]));
}

#[test]
fn a_second_document_reads_its_own_radius() {
    let mut first = doc();
    assign(&mut first, &["b1".into()], Some("plastic-white"));
    set_scatter_colour(&mut first, "plastic-white", 0x6b331a).unwrap();
    let a = per_body(Some(&first), ["b1"].into_iter());
    assert_eq!(a[0].as_ref().unwrap().subsurface_radius, [0.42, 0.2, 0.1]);
    let mut second = doc();
    assign(&mut second, &["b1".into()], Some("plastic-white"));
    let b = per_body(Some(&second), ["b1"].into_iter());
    assert_eq!(b[0].as_ref().unwrap().subsurface_radius, SUBSURFACE_RADIUS);
}

#[test]
fn the_scatter_row_is_the_radius_over_its_largest_channel() {
    let with = |r: [f32; 3]| Finish { subsurface_weight: 0.6, subsurface_radius: r, ..starter("plastic-white") };
    assert_eq!(gpu(Some(&with([0.45, 1.0, 0.6])))[3], [0.45, 1.0, 0.6, 0.0]);
    assert_eq!(gpu(Some(&with([2.0, 0.5, 0.25])))[3], [1.0, 0.25, 0.125, 0.0]);
    assert_eq!(scatter_tint(&with([0.5, 4.0, 1.5])), [0.125, 1.0, 0.375]);
    assert_eq!(gpu(Some(&starter("plastic-white")))[3], [1.0, 0.2, 0.1, 0.0], "no radius takes the default tint");
    assert_eq!(gpu(None), NO_ROWS);
}

fn lib_doc(entries: Value) -> Doc {
    json!({"version": 10, "parameters": {}, "features": [], "materials": entries}).as_object().unwrap().clone()
}

#[test]
fn a_picked_colour_is_written_as_fc1_hex_and_drops_the_aliases() {
    let mut d = lib_doc(json!([
        {"id": "m-mine", "name": "Mine", "colour": "#ff0000", "hex": "#00ff00", "roughness": 0.3},
        {"id": "m-other", "name": "Other", "color": "#123456"}
    ]));
    set_colour(&mut d, "m-mine", Colour::Base, Some(0x3a7bd5)).unwrap();
    assert_eq!(starter_in(&d, "m-mine"), json!({"id": "m-mine", "name": "Mine", "color": "#3a7bd5", "roughness": 0.3}));
    assert_eq!(finish_of(&starter_in(&d, "m-mine")).unwrap().base_color, 0x3a7bd5);
    assert_eq!(starter_in(&d, "m-other"), json!({"id": "m-other", "name": "Other", "color": "#123456"}));
    set_colour(&mut d, "m-mine", Colour::Base, Some(0x00010a)).unwrap();
    assert_eq!(starter_in(&d, "m-mine")["color"], json!("#00010a"));
    assert!(set_colour(&mut d, "m-mine", Colour::Base, None).is_err());
    assert_eq!(starter_in(&d, "m-mine")["color"], json!("#00010a"));
    assert!(set_colour(&mut d, "m-gone", Colour::Base, Some(0x3a7bd5)).is_err());
}

#[test]
fn a_starter_colour_edit_keeps_the_library_in_the_document() {
    let mut d = doc();
    set_colour(&mut d, "paint-gloss-red", Colour::Base, Some(0x2b5c8a)).unwrap();
    assert_eq!(starter_in(&d, "paint-gloss-red")["color"], json!("#2b5c8a"));
    assert!(d.contains_key("materials"));
    set_colour(&mut d, "paint-gloss-red", Colour::Base, Some(0xa51321)).unwrap();
    assert!(!d.contains_key("materials"), "back to the shipped set leaves the document clean");
    let mut other = doc();
    set_colour(&mut other, "gold", Colour::Base, Some(0x806020)).unwrap();
    assert_eq!(starter_in(&other, "paint-gloss-red")["color"], json!("#a51321"), "a second document keeps its own");
}

#[test]
fn a_first_tint_brings_a_depth_only_when_there_is_none() {
    let mut d = lib_doc(json!([
        {"id": "m-a", "name": "A", "color": "#ffffff", "transmissionWeight": 1},
        {"id": "m-b", "name": "B", "color": "#ffffff", "transmissionWeight": 1, "attenuationDistance": 35},
        {"id": "m-c", "name": "C", "color": "#ffffff", "transmissionWeight": 1, "attenuationDistance": -4}
    ]));
    assert!(!Colour::Tint.held(&starter_in(&d, "m-a")));
    set_colour(&mut d, "m-a", Colour::Tint, Some(0x2a8f6a)).unwrap();
    set_colour(&mut d, "m-b", Colour::Tint, Some(0x8f2a6a)).unwrap();
    set_colour(&mut d, "m-c", Colour::Tint, Some(0x6a2a8f)).unwrap();
    let a = starter_in(&d, "m-a");
    assert_eq!(
        a,
        json!({"id": "m-a", "name": "A", "color": "#ffffff", "transmissionWeight": 1, "attenuationColor": "#2a8f6a",
            "attenuationDistance": 20})
    );
    assert!(Colour::Tint.held(&a));
    let f = finish_of(&a).unwrap();
    assert_eq!((f.absorption_color, f.absorption_distance), (0x2a8f6a, 20.0));
    assert_eq!(starter_in(&d, "m-b")["attenuationDistance"], json!(35));
    assert_eq!(starter_in(&d, "m-c")["attenuationDistance"], json!(20));
    set_colour(&mut d, "m-b", Colour::Tint, None).unwrap();
    assert_eq!(
        starter_in(&d, "m-b"),
        json!({"id": "m-b", "name": "B", "color": "#ffffff", "transmissionWeight": 1, "attenuationDistance": 35})
    );
    assert_eq!(finish_of(&starter_in(&d, "m-b")).unwrap().absorption_color, 0xffffff);
}

#[test]
fn a_tint_on_an_old_glass_pins_its_glass_first() {
    let mut d = lib_doc(json!([
        {"id": "m-glass", "name": "Glass", "color": "#ffffff", "roughness": 0.02, "opacity": 0.3}
    ]));
    set_colour(&mut d, "m-glass", Colour::Tint, Some(0x4a7b9d)).unwrap();
    let g = starter_in(&d, "m-glass");
    assert_eq!(
        g,
        json!({"id": "m-glass", "name": "Glass", "color": "#ffffff", "roughness": 0.02, "transmissionWeight": 1,
            "attenuationColor": "#4a7b9d", "attenuationDistance": 20})
    );
    let f = finish_of(&g).unwrap();
    assert_eq!((f.transmission_weight, f.alpha), (1.0, 1.0));
}

#[test]
fn the_tint_depth_is_whole_mm_inside_its_range() {
    let mut d = lib_doc(json!([{"id": "m-a", "name": "A", "color": "#ffffff", "attenuationColor": "#2a8f6a"}]));
    let depth = |d: &Doc| starter_in(d, "m-a")["attenuationDistance"].clone();
    set_tint_depth(&mut d, "m-a", 47.6).unwrap();
    assert_eq!(depth(&d), json!(48));
    set_tint_depth(&mut d, "m-a", 0.4).unwrap();
    assert_eq!(depth(&d), json!(1));
    set_tint_depth(&mut d, "m-a", 1.0).unwrap();
    assert_eq!(depth(&d), json!(1));
    set_tint_depth(&mut d, "m-a", 200.0).unwrap();
    assert_eq!(depth(&d), json!(200));
    set_tint_depth(&mut d, "m-a", 731.0).unwrap();
    assert_eq!(depth(&d), json!(200));
    assert!(set_tint_depth(&mut d, "m-gone", 30.0).is_err());
}

#[test]
fn face_keys_read_as_fundacad_1_parses_them() {
    assert_eq!(face_key("b3", 17), "b3#17");
    assert_eq!(parse_face_key("b3#17"), Some(("b3", 17)));
    assert_eq!(parse_face_key("part:a#b#4"), Some(("part:a#b", 4)));
    for bad in ["b3#", "#4", "b3", "b3#-1", "b3#1.5", "b3# 2"] {
        assert_eq!(parse_face_key(bad), None, "{bad}");
    }
}

#[test]
fn dressing_faces_writes_fundacad_1s_keys_and_clearing_takes_them_back_out() {
    let mut d = doc();
    assign_faces(&mut d, &[("b2".into(), 5), ("b2".into(), 11)], Some("gold"));
    assign_faces(&mut d, &[("b7".into(), 0)], Some("paint-gloss-red"));
    assert_eq!(d[FACE_KEY], json!({"b2#5": "gold", "b2#11": "gold", "b7#0": "paint-gloss-red"}));
    assert!(d.contains_key(LIBRARY_KEY), "a dressed face keeps the library written");
    assert_eq!(face_material_count(&d, &["b2".into()]), 2);
    assert_eq!(face_material_count(&d, &["b2".into(), "b7".into()]), 3);
    assert_eq!(face_material_count(&d, &["b5".into()]), 0);
    assign_faces(&mut d, &[("b2".into(), 5)], Some("m-gone"));
    assert_eq!(face_material(&d, "b2", 5), None);
    assert_eq!(face_material(&d, "b2", 11).as_deref(), Some("gold"));
    clear_faces(&mut d, &["b2".into()]);
    assert_eq!(d[FACE_KEY], json!({"b7#0": "paint-gloss-red"}));
    clear_faces(&mut d, &["b7".into()]);
    assert!(d.get(FACE_KEY).is_none() && d.get(LIBRARY_KEY).is_none(), "{d:?}");
}

#[test]
fn a_redressed_face_drops_its_old_print_and_keeps_the_others() {
    let mut d = doc();
    d.insert(FACE_KEY.into(), json!({"b1#3": "gold", "b1#8": "gold"}));
    d.insert(PRINTS_KEY.into(), json!({"b1#3": {"c": [1.5, -2.25, 4.0]}, "b1#8": {"c": [-6.5, 0.75, 3.0]}}));
    assign_faces(&mut d, &[("b1".into(), 8)], Some("gold"));
    assert_eq!(d[PRINTS_KEY]["b1#8"], json!({"c": [-6.5, 0.75, 3.0]}), "the same material keeps its print");
    assign_faces(&mut d, &[("b1".into(), 3)], Some("paint-gloss-red"));
    assert_eq!(d[PRINTS_KEY], json!({"b1#8": {"c": [-6.5, 0.75, 3.0]}}));
    clear_faces(&mut d, &["b1".into()]);
    assert!(d.get(PRINTS_KEY).is_none() && d.get(FACE_KEY).is_none(), "{d:?}");
}

#[test]
fn face_materials_round_trip_through_save_and_open_without_leaking_into_the_next_file() {
    let dir = std::env::temp_dir().join(format!("fc2-face-material-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut d = doc();
    assign_faces(&mut d, &[("b3".into(), 14)], Some("light-green"));
    d.insert(PRINTS_KEY.into(), json!({"b3#14": {"c": [2.5, -1.25, 9.0], "n": [0, 0, 1]}}));
    let plain = doc();
    for name in ["part.funda", "part.fundab"] {
        let path = dir.join(name);
        crate::files::write(&path, &d, None).unwrap();
        let text = fundacad_format::read_document(&path, &dir.join("blobs")).unwrap();
        let back: Doc = serde_json::from_str(&text).unwrap();
        assert_eq!(back[FACE_KEY], json!({"b3#14": "light-green"}), "{name}");
        assert_eq!(back[PRINTS_KEY], d[PRINTS_KEY], "{name}");
        assert_eq!(face_material(&back, "b3", 14).as_deref(), Some("light-green"));
        let other = dir.join(format!("other-{name}"));
        crate::files::write(&other, &plain, None).unwrap();
        let text = fundacad_format::read_document(&other, &dir.join("blobs")).unwrap();
        let next: Doc = serde_json::from_str(&text).unwrap();
        assert!(next.get(FACE_KEY).is_none(), "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn face_material_edits_are_render_only() {
    let before = doc();
    let mut d = before.clone();
    assign_faces(&mut d, &[("b1".into(), 2)], Some("gold"));
    d.insert(PRINTS_KEY.into(), json!({"b1#2": {"c": [1, 2, 3]}}));
    assert!(fundacad_client::builds_same(&before, &d));
}

#[test]
fn tinted_glass_carries_its_absorption_row() {
    let tinted = starter("glass-green");
    let [r, g, b, _] = look::linear(0x2a8f6a, 1.0);
    assert_eq!(gpu(Some(&tinted))[4], [r, g, b, 30.0]);
    assert_eq!(gpu(Some(&starter("glass")))[4], [0.0; 4], "clear glass absorbs nothing");
    let opaque = Finish { absorption_distance: 5.0, ..starter("plastic-white") };
    assert_eq!(gpu(Some(&opaque))[4], [0.0; 4], "only light that goes through is absorbed");
}

#[test]
fn a_cleared_tint_comes_back_with_its_depth() {
    let mut d = lib_doc(json!([{"id": "m-a", "name": "A", "color": "#ffffff", "transmissionWeight": 1}]));
    set_colour(&mut d, "m-a", Colour::Tint, Some(0x4a7b9d)).unwrap();
    set_tint_depth(&mut d, "m-a", 60.0).unwrap();
    set_colour(&mut d, "m-a", Colour::Tint, None).unwrap();
    let g = starter_in(&d, "m-a");
    assert!(!Colour::Tint.held(&g));
    assert_eq!(finish_of(&g).unwrap().absorption_color, 0xffffff);
    set_colour(&mut d, "m-a", Colour::Tint, Some(TINT_COLOUR)).unwrap();
    let g = starter_in(&d, "m-a");
    assert!(Colour::Tint.held(&g), "the tint can be turned back on");
    let f = finish_of(&g).unwrap();
    assert_eq!((f.absorption_color, f.absorption_distance), (TINT_COLOUR, 60.0), "the depth set before is kept");
    let (_, s, _) = rgb_to_hsv_parts(TINT_COLOUR);
    assert!(s > 0.2, "the seed has a hue for the picker's strip to move");
}

fn rgb_to_hsv_parts(c: u32) -> (f32, f32, f32) {
    let [r, g, b] = [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff].map(|v| v as f32 / 255.0);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    (0.0, if hi > 0.0 { (hi - lo) / hi } else { 0.0 }, hi)
}

#[test]
fn dispersion_goes_to_zero_and_back() {
    let mut d = doc();
    assert_eq!(starter("diamond").dispersion, 5.0);
    set_field(&mut d, "glass", Field::Dispersion, 0.0).unwrap();
    assert!(starter_in(&d, "glass").get("dispersion").is_none(), "0 removes it");
    set_field(&mut d, "glass", Field::Dispersion, 3.5).unwrap();
    assert_eq!(starter_in(&d, "glass")["dispersion"], json!(3.5));
    assert_eq!(finish_of(&starter_in(&d, "glass")).unwrap().dispersion, 3.5);
    set_field(&mut d, "glass", Field::Dispersion, 40.0).unwrap();
    assert_eq!(starter_in(&d, "glass")["dispersion"], json!(10), "held to its range");
}

#[test]
fn ids_are_slugs_of_the_name_made_unique() {
    assert_eq!(slug_id("Car paint, red"), "m-car-paint-red");
    assert_eq!(slug_id("  --  "), "m-material");
    assert_eq!(slug_id("Größe 2"), "m-gr-e-2");
    let taken = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    assert_eq!(unique_id("m-a", &taken(&["m-a", "m-a-2"])), "m-a-3");
    assert_eq!(unique_id("m-b", &taken(&["m-a"])), "m-b");
}

#[test]
fn a_fresh_name_counts_past_the_names_taken_in_any_case() {
    let lib = vec![json!({"id": "a", "name": "material"}), json!({"id": "b", "name": "Material 2"})];
    assert_eq!(fresh_name(&lib, "Material"), "Material 3");
    assert_eq!(fresh_name(&lib, "Steel"), "Steel");
}

#[test]
fn new_blank_and_duplicate_land_in_the_library_as_one_undoable_edit() {
    let mut d = doc();
    let blank = new_entry(Some(&d), None, "Material");
    assert_eq!(blank, json!({"id": "m-material", "name": "Material", "color": NEW_COLOUR}));
    add(&mut d, &blank).unwrap();
    let lib = library(Some(&d));
    assert_eq!(lib.len(), shipped().len() + 1);
    let gold = lib.iter().find(|m| id_of(m) == Some("gold")).unwrap().clone();
    let copy = new_entry(Some(&d), Some(&gold), "Gold copy");
    assert_eq!(id_of(&copy), Some("m-gold-copy"));
    assert_eq!(copy["metalness"], gold["metalness"]);
    add(&mut d, &copy).unwrap();
    assert!(add(&mut d, &copy).is_err());
    let again = new_entry(Some(&d), Some(&gold), "Gold copy");
    assert_eq!(id_of(&again), Some("m-gold-copy-2"));
}

#[test]
fn a_rename_trims_and_a_blank_one_is_refused() {
    let mut d = doc();
    rename(&mut d, "gold", "  Rose gold ").unwrap();
    let lib = library(Some(&d));
    assert_eq!(name_of(lib.iter().find(|m| id_of(m) == Some("gold")).unwrap()), "Rose gold");
    assert!(rename(&mut d, "gold", "   ").is_err());
    assert!(rename(&mut d, "m-nope", "X").is_err());
}

#[test]
fn delete_takes_the_material_off_what_wears_it_and_unassign_keeps_it() {
    let mut d = doc();
    assign(&mut d, &["b1".into(), "b2".into()], Some("gold"));
    assign_faces(&mut d, &[("b3".into(), 4)], Some("steel"));
    d.insert(PRINTS_KEY.into(), json!({ face_key("b3", 4): "print" }));
    unassign(&mut d, &["gold".into()]);
    assert_eq!(body_material(&d, "b1"), None);
    assert!(library(Some(&d)).iter().any(|m| id_of(m) == Some("gold")));
    assert_eq!(face_material(&d, "b3", 4).as_deref(), Some("steel"));
    remove(&mut d, &["steel".into(), "copper".into()]);
    let lib = library(Some(&d));
    assert_eq!(lib.len(), shipped().len() - 2);
    assert_eq!(face_material(&d, "b3", 4), None);
    assert!(!d.contains_key(FACE_KEY));
    assert!(!d.contains_key(PRINTS_KEY));
}

#[test]
fn a_library_file_round_trips_and_merges_by_id() {
    let mut d = doc();
    let text = serialize_library(&library(Some(&d)));
    let (back, problem) = parse_library(&text, &library(Some(&d)));
    assert_eq!(problem, None);
    assert_eq!(back, library(Some(&d)));
    let incoming = vec![
        json!({"id": "gold", "name": "Gold", "color": "#ffcc00"}),
        json!({"id": "m-new", "name": "New", "color": "#123456"}),
    ];
    assert_eq!(placed(&library(Some(&d)), &incoming), (incoming.clone(), 1));
    import(&mut d, &incoming);
    let lib = library(Some(&d));
    assert_eq!(lib.len(), shipped().len() + 1);
    assert_eq!(lib.iter().find(|m| id_of(m) == Some("gold")).unwrap()["color"], json!("#ffcc00"));
}

#[test]
fn a_broken_library_file_says_why() {
    assert_eq!(parse_library("{", &[]).1, Some(Problem::NotJson));
    assert_eq!(parse_library("{\"x\": 1}", &[]).1, Some(Problem::NoList));
    let (got, problem) = parse_library(
        r##"[{"name": " Teal ", "colour": "0a8"}, {"name": "No colour"}, {"color": "#fff"}, {"id": "m-teal", "color": "#000"}]"##,
        &[],
    );
    assert_eq!(problem, Some(Problem::Skipped { dropped: 1, total: 4 }));
    assert_eq!(got[0], json!({"id": "m-teal", "name": "Teal", "color": "#00aa88"}));
    assert_eq!(got[1], json!({"id": "m-material-3", "name": "m-material-3", "color": "#ffffff"}));
    assert_eq!(id_of(&got[2]), Some("m-teal-2"));
}

#[test]
fn an_import_takes_the_look_of_the_file_whole() {
    let mut d = doc();
    set_graph(&mut d, "gold", Some(json!({"nodes": [], "links": []}))).unwrap();
    let plain = json!({"id": "gold", "name": "Gold", "color": "#ffcc00"});
    import(&mut d, std::slice::from_ref(&plain));
    assert_eq!(entry(Some(&d), "gold"), Some(plain));
}

#[test]
fn an_import_leaves_another_material_that_has_the_same_id() {
    let mut d = doc();
    let mine = json!({"id": "m-material", "name": "\u{8d64}\u{3044}", "color": "#ff0000"});
    add(&mut d, &mine).unwrap();
    assign(&mut d, &["b1".into()], Some("m-material"));
    let mixes = |id: &str| json!({"nodes": [{"id": "lib", "type": "librarymaterial", "params": {"material": id}}]});
    let incoming = [
        json!({"id": "m-material", "name": "\u{9752}\u{3044}", "color": "#0000ff"}),
        json!({"id": "m-mix", "name": "Mix", "color": "#808080", "surfaceGraph": mixes("m-material")}),
    ];
    let file = serde_json::to_string(&incoming).unwrap();
    let local = json!({"id": "m-material-1", "name": incoming[0]["name"], "color": "#00ff00"});
    add(&mut d, &local).unwrap();
    let count = library(Some(&d)).len();
    for expected in [0, 2] {
        let lib = library(Some(&d));
        let (parsed, problem) = parse_library(&file, &lib);
        assert_eq!(problem, None);
        let (rows, updated) = placed(&lib, &parsed);
        assert_eq!((id_of(&rows[0]), updated), (Some("m-material-2"), expected));
        import(&mut d, &rows);
        assert_eq!(library(Some(&d)).len(), count + 2);
        assert_eq!(entry(Some(&d), "m-material").as_ref(), Some(&mine));
        assert_eq!(entry(Some(&d), "m-material-1").as_ref(), Some(&local));
        assert_eq!(entry(Some(&d), "m-material-2").unwrap()["color"], json!("#0000ff"));
        assert_eq!(entry(Some(&d), "m-mix").unwrap()["surfaceGraph"], mixes("m-material-2"));
    }
}

#[test]
fn an_import_does_not_replace_a_local_material_with_the_next_suffix_and_same_name() {
    let mut d = doc();
    let local = json!({"id": "m-material-2", "name": "Blue", "color": "#00ff00"});
    add(&mut d, &json!({"id": "m-material", "name": "Red", "color": "#ff0000"})).unwrap();
    add(&mut d, &local).unwrap();
    assign(&mut d, &["b1".into()], Some("m-material-2"));
    for (color, updated) in [("#0000ff", 0), ("#123456", 1)] {
        let file = json!([{"id": "m-material", "name": "Blue", "color": color}]).to_string();
        let lib = library(Some(&d));
        let (parsed, _) = parse_library(&file, &lib);
        let (rows, count) = placed(&lib, &parsed);
        import(&mut d, &rows);
        assert_eq!(entry(Some(&d), "m-material-2"), Some(local.clone()));
        assert_eq!(body_material(&d, "b1").as_deref(), Some("m-material-2"));
        assert_eq!(count, updated);
        assert_eq!(entry(Some(&d), "m-material-3").unwrap()["color"], color);
        assert_eq!(library(Some(&d)).len(), lib.len() + 1 - updated);
        let copy = entry(Some(&d), "m-material-3").unwrap();
        assert!(new_entry(Some(&d), Some(&copy), "Copy").get(IMPORT_ID).is_none());
        let exported = serialize_library(&[copy]);
        assert!(!exported.contains(IMPORT_ID));
        d = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    }
}

#[test]
fn a_file_with_too_many_materials_is_refused() {
    let row = r##"{"name": "A", "color": "#111111"}"##;
    let file = |n: usize| format!("[{}]", vec![row; n].join(","));
    assert_eq!(parse_library(&file(MAX_IMPORT), &[]).0.len(), MAX_IMPORT);
    let total = MAX_IMPORT + 1;
    assert_eq!(parse_library(&file(total), &[]), (Vec::new(), Some(Problem::TooMany { total })));
}

#[test]
fn a_made_up_id_does_not_write_over_a_material_of_the_same_name() {
    let mut d = doc();
    let parsed = parse_library(r##"[{"name": "Material", "color": "#111111"}]"##, &library(Some(&d))).0;
    import(&mut d, &parsed);
    let (again, _) = parse_library(r##"[{"name": "Material", "color": "#222222"}]"##, &library(Some(&d)));
    assert_eq!(id_of(&again[0]), Some("m-material-2"));
    let (read, _) = parse_library(r##"[{"id": "m-material", "color": "#333333"}]"##, &library(Some(&d)));
    assert_eq!(id_of(&read[0]), Some("m-material"));
}

#[test]
fn an_untinted_material_shows_the_neutral_tint_seed_not_white() {
    assert_eq!(shown_tint(&json!({"id": "m", "color": "#808080"})), TINT_COLOUR);
    assert_eq!(shown_tint(&json!({"id": "m", "attenuationColor": "#ff0000"})), 0xff0000);
}

#[test]
fn coat_roughness_and_the_thin_film_go_from_the_file_to_both_renderers() {
    let mut d = doc();
    for (field, v) in [(Field::Coat, 1.0), (Field::CoatRoughness, 0.35), (Field::Film, 420.0), (Field::FilmIor, 1.8)] {
        set_field(&mut d, "steel", field, v).unwrap();
    }
    let m = starter_in(&d, "steel");
    assert_eq!((&m["clearcoatRoughness"], &m["iridescenceThickness"]), (&json!(0.35), &json!(420)));
    assert_eq!(m["iridescenceIor"], json!(1.8));
    let f = finish_of(&m).unwrap();
    assert_eq!((f.coat_roughness, f.film_thickness, f.film_ior), (0.35, 420.0, 1.8));
    assert_eq!(gpu(Some(&f))[5], [420.0, 1.8, 0.35, 0.0]);
    let page = crate::viewport::trace::feed::page_material(Some(&f));
    assert_eq!((page.iridescence_thickness, page.iridescence_ior), (Some(420.0), Some(1.8)));
    assert_eq!(page.clearcoat_roughness, Some(0.35));

    set_field(&mut d, "steel", Field::Film, 4000.0).unwrap();
    assert_eq!(starter_in(&d, "steel")["iridescenceThickness"], json!(1000), "held to its range");
    set_field(&mut d, "steel", Field::Film, 0.0).unwrap();
    assert!(starter_in(&d, "steel").get("iridescenceThickness").is_none(), "0 removes it");
}

#[test]
fn a_file_without_a_film_has_none() {
    let plain = finish_of(&json!({"id": "a", "color": "#808080"})).unwrap();
    assert_eq!((plain.film_thickness, plain.film_ior, plain.coat_roughness), (0.0, FILM_IOR, 0.0));
    assert_eq!(crate::viewport::trace::feed::page_material(Some(&plain)).iridescence_thickness, None);
    let old = finish_of(&json!({"id": "a", "color": "#808080", "iridescence": 0.7})).unwrap();
    assert_eq!(old.film_thickness, 0.0, "the old strength alone draws nothing, as before");
}

#[test]
fn chipped_paint_shows_the_steel_of_the_library_and_keeps_it_when_that_goes() {
    let mut d = doc();
    assign(&mut d, &["b7".into()], Some("paint-chipped"));
    let before = finishes(&d)["b7"].clone();
    set_colour(&mut d, "steel", Colour::Base, Some(0x203040)).unwrap();
    set_graph(&mut d, "steel", None).unwrap();
    let edited = finishes(&d)["b7"].clone();
    assert!(edited.graph != before.graph, "the chips follow an edit of the steel");
    remove(&mut d, &["steel".into()]);
    assert_eq!(finishes(&d)["b7"], edited);
}

#[test]
fn a_switch_and_a_white_filter_at_their_defaults_leave_the_entry() {
    let mut d = lib_doc(json!([{"id": "m-a", "color": "#336699"}]));
    let start = library(Some(&d));
    set_flag(&mut d, "m-a", Flag::ThinWall, true).unwrap();
    set_flag(&mut d, "m-a", Flag::CastsLight, false).unwrap();
    set_colour(&mut d, "m-a", Colour::Highlight, Some(0xff0000)).unwrap();
    set_colour(&mut d, "m-a", Colour::Coat, Some(0x00ff00)).unwrap();
    set_colour(&mut d, "m-a", Colour::Sheen, Some(0xffffff)).unwrap();
    let m = library(Some(&d))[0].clone();
    assert_eq!(
        m,
        json!({"id": "m-a", "color": "#336699", "thinWalled": true, "castsLight": false, "specularColor": "#ff0000",
               "clearcoatColor": "#00ff00", "sheenColor": "#ffffff"})
    );
    let f = own_finish(&m).unwrap();
    assert!(f.thin_walled && !f.casts_light);
    assert_eq!((f.specular_color, f.coat_color, f.sheen_color), (0xff0000, 0x00ff00, Some(0xffffff)));
    assert!(Colour::Sheen.held(&m) && !Colour::Coat.held(&m), "only a sheen can follow the base color again");

    set_flag(&mut d, "m-a", Flag::ThinWall, false).unwrap();
    set_flag(&mut d, "m-a", Flag::CastsLight, true).unwrap();
    set_colour(&mut d, "m-a", Colour::Highlight, Some(0xffffff)).unwrap();
    set_colour(&mut d, "m-a", Colour::Coat, Some(0xffffff)).unwrap();
    set_colour(&mut d, "m-a", Colour::Sheen, None).unwrap();
    assert_eq!(library(Some(&d)), start);
    assert!(set_colour(&mut d, "m-a", Colour::Coat, None).is_err());
}

#[test]
fn each_channels_reach_is_set_alone_and_stays_in_its_range() {
    let mut d = lib_doc(json!([{"id": "m-a", "color": "#336699"}]));
    let radius = |d: &Doc| library(Some(d))[0].get("subsurfaceRadius").cloned();
    set_reach(&mut d, "m-a", 1, 0.5).unwrap();
    assert_eq!(radius(&d), Some(json!([1, 0.5, 0.1])));
    set_reach(&mut d, "m-a", 2, 0.0).unwrap();
    assert_eq!(radius(&d), Some(json!([1, 0.5, 0.01])));
    set_reach(&mut d, "m-a", 1, 0.2).unwrap();
    set_reach(&mut d, "m-a", 2, 0.1).unwrap();
    assert_eq!(radius(&d), None, "back at the default the key goes");
}

#[test]
fn a_soft_pick_turns_a_metal_into_that_material_and_keeps_its_surface() {
    for soft in &SOFT {
        let mut d = lib_doc(json!([{"id": "m-a", "color": "#336699", "metalness": 1, "roughness": 0.2,
            "transmissionWeight": 1}]));
        assert!(!soft.is(&own_finish(&library(Some(&d))[0]).unwrap()));
        set_soft(&mut d, "m-a", soft).unwrap();
        let f = own_finish(&library(Some(&d))[0]).unwrap();
        assert!(soft.is(&f), "{}", soft.key);
        assert_eq!((f.metallic, f.roughness, f.subsurface_weight), (0.0, 0.2, 1.0));
        assert_eq!(f.transmission_weight, 0.0, "glass hides it");
        assert_eq!(SOFT.iter().filter(|s| s.is(&f)).count(), 1);
    }
}

#[test]
fn a_material_from_before_the_finer_lobes_packs_them_at_rest() {
    let old = json!({"id": "m-a", "color": "#336699", "metalness": 0, "roughness": 0.3, "clearcoat": 1});
    let rows = gpu(own_finish(&old).as_ref());
    assert_eq!(rows[3][3], 0.0);
    assert_eq!(rows[5][3], 0.0, "no chalk");
    assert_eq!(rows[7], [1.0; 4], "a white highlight at full strength");
    assert_eq!(rows[8], [1.0, 1.0, 1.0, COAT_IOR]);
    assert_eq!(rows[9][..3], [0.0; 3]);
    assert!(!thin(&rows));
}

#[test]
fn the_finer_lobes_go_from_the_file_to_both_renderers() {
    let m = json!({"id": "m-a", "color": "#000000", "metalness": 0, "transmissionWeight": 1, "thinWalled": true,
        "castsLight": false, "emissive": 0.5, "diffuseRoughness": 0.4, "sheen": 0.7, "sheenRoughness": 0.6,
        "specularIntensity": 0.3, "specularColor": "#ff0000", "anisotropy": 0.8, "anisotropyRotation": 90,
        "clearcoat": 1, "clearcoatIor": 1.8, "clearcoatColor": "#0000ff", "subsurfaceWeight": 1,
        "subsurfaceRadius": [0.5, 1, 0.2], "subsurfaceScale": 3, "subsurfaceDirection": 0.5});
    let f = own_finish(&m).unwrap();
    let rows = gpu(Some(&f));
    assert!(thin(&rows) && !lights_others(&rows) && glows(&rows));
    assert_eq!(rows[5][3], 0.4);
    assert_eq!(rows[6], [0.5, 0.5, 0.5, 0.6], "the sheen follows the base color half way to white");
    assert_eq!(rows[7], [1.0, 0.0, 0.0, 0.3]);
    assert_eq!(rows[8], [0.0, 0.0, 1.0, 1.8]);
    assert_eq!(rows[9], [0.7, 0.8, std::f32::consts::FRAC_PI_2, 6.0], "leaning forward light goes further");

    let p = crate::viewport::trace::feed::page_material(Some(&f));
    assert!(p.thin_walled && p.no_light);
    assert_eq!((p.sheen, p.sheen_color, p.sheen_roughness), (Some(0.7), Some([0.5; 3]), Some(0.6)));
    assert!(p.sheen_of_base);
    let own = own_finish(&json!({"id": "m-a", "color": "#000000", "sheen": 1, "sheenColor": "#ff0000"})).unwrap();
    assert!(!crate::viewport::trace::feed::page_material(Some(&own)).sheen_of_base);
    assert_eq!((gpu(Some(&own))[3][3], rows[3][3]), (0.0, 7.0), "the shader reads the same");
    assert_eq!((p.specular_intensity, p.specular_color), (Some(0.3), Some([1.0, 0.0, 0.0])));
    assert_eq!((p.anisotropy, p.anisotropy_rotation), (Some(0.8), Some(std::f32::consts::FRAC_PI_2)));
    assert_eq!((p.clearcoat_ior, p.clearcoat_color), (Some(1.8), Some([0.0, 0.0, 1.0])));
    assert_eq!((p.diffuse_roughness, p.subsurface_direction), (Some(0.4), Some(0.5)));
}
