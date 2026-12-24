use super::*;
use serde_json::json;

fn doc(v: Value) -> Doc {
    v.as_object().unwrap().clone()
}

#[test]
fn a_slot_wins_over_the_material_and_the_material_over_the_grey() {
    let d = doc(json!({
        "bodyMaterial": {"a": "m-aluminium", "b": "m-carpaint"},
        "bodyColors": {"b": 2, "c": 3},
    }));
    let alu = material::finishes(&d)["a"].base_color;
    assert_eq!(body_paint(Some(&d), "a"), Some(alu));
    assert_eq!(body_paint(Some(&d), "b"), Some(0xd23b30));
    assert_eq!(body_paint(Some(&d), "c"), Some(0x3050c8));
    assert_eq!(body_paint(Some(&d), "d"), None);
    assert_eq!(body_paint(None, "a"), None);
}

#[test]
fn a_painted_body_keeps_its_materials_finish_and_a_slot_alone_wears_the_plain_one() {
    let d = doc(json!({"bodyMaterial": {"b": "m-carpaint"}, "bodyColors": {"b": 0, "c": 1}}));
    let worn = material::finishes(&d);
    let b = shown(Some(&d), &worn, "b").unwrap();
    assert_eq!((b.base_color, b.coat_weight), (0xe8e8e8, worn["b"].coat_weight));
    assert_eq!(shown(Some(&d), &worn, "c"), Some(Finish::plain(0x202020)));
    assert_eq!(shown(Some(&d), &worn, "e"), None);
    let rows = material::per_body(Some(&d), ["c", "b", "e"].into_iter());
    assert_eq!(
        rows.iter().map(|f| f.as_ref().map(|f| f.base_color)).collect::<Vec<_>>(),
        [Some(0x202020), Some(0xe8e8e8), None]
    );
}

#[test]
fn fundacad_1_palettes_read_as_store_ts_reads_them() {
    assert_eq!(palette(None), DEFAULT_PALETTE);
    assert_eq!(palette(Some(&doc(json!({"palette": []})))), DEFAULT_PALETTE);
    let d = doc(json!({
        "palette": [
            {"name": "PLA red", "color": "#F00", "material": "PLA"},
            {"name": "unreadable", "color": "nope"},
            "junk",
            {"name": "Teal", "color": "#00807f"},
            {"name": "past the defaults"},
        ],
        "bodyColors": {"a": 0, "b": 1, "c": 2, "d": 3, "e": 4, "f": 5, "g": -1, "h": 1.5, "i": "1"},
    }));
    assert_eq!(palette(Some(&d)), [0xff0000, 0x202020, 0xd23b30, 0x00807f, SLOT_FALLBACK]);
    let got: Vec<_> = ["a", "b", "c", "d", "e", "f", "g", "h", "i"].iter().map(|b| slot_paint(Some(&d), b)).collect();
    assert_eq!(
        got,
        [Some(0xff0000), Some(0x202020), Some(0xd23b30), Some(0x00807f), Some(SLOT_FALLBACK), None, None, None, None]
    );
}

#[test]
fn the_stress_cap_takes_the_analysed_bodys_paint_as_linear_light() {
    let d = doc(json!({"bodyColors": {"a": 0}}));
    let [r, g, b] = linear(body_paint(Some(&d), "a")).unwrap();
    let [lr, lg, lb, _] = super::super::look::linear(0xe8e8e8, 1.0);
    assert_eq!([r, g, b], [lr, lg, lb]);
    assert!(r < 0.9 && r > 0.7);
    assert_eq!(linear(body_paint(Some(&d), "b")), None);
}
