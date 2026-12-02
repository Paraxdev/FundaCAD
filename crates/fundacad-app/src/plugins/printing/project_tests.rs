use super::*;

fn doc(v: Value) -> Doc {
    v.as_object().cloned().unwrap()
}

#[test]
fn palette_slots_and_materials_both_become_filaments() {
    let d = doc(json!({
        "palette": [
            {"name": "Body", "color": "#e8e8e8", "material": "PLA"},
            {"name": "Gasket", "color": "#202020", "material": "TPU"},
        ],
        "bodyColors": {"body1": 1},
        "materials": [{"id": "m1", "name": "Signal red", "color": "#d23b30"}],
        "bodyMaterial": {"body2": "m1", "body3": "m1"},
    }));
    let (palette, colors) = filaments(Some(&d), &["body1", "body2", "body3", "body4"]);
    assert_eq!(
        palette,
        json!([
            {"name": "Gasket", "color": "#202020", "material": "TPU"},
            {"name": "Signal red", "color": "#D23B30"},
            {"name": "Body", "color": "#E8E8E8", "material": "PLA"},
        ])
    );
    assert_eq!(colors, json!({"body1": 0, "body2": 1, "body3": 1, "body4": 2}));
}

#[test]
fn a_slot_wins_over_the_material_as_in_the_view() {
    let d = doc(json!({
        "palette": [{"color": "#3050c8"}],
        "bodyColors": {"body1": 0},
        "materials": [{"id": "m1", "name": "Red", "color": "#ff0000"}],
        "bodyMaterial": {"body1": "m1"},
    }));
    let (palette, colors) = filaments(Some(&d), &["body1"]);
    assert_eq!(palette, json!([{"name": "Filament 1", "color": "#3050C8"}]));
    assert_eq!(colors, json!({"body1": 0}));
}

#[test]
fn a_document_without_slots_or_materials_sends_its_palette_as_it_is() {
    let d = doc(json!({"palette": [{"name": "A", "color": "#111111"}]}));
    assert_eq!(filaments(Some(&d), &["body1"]), (json!([{"name": "A", "color": "#111111"}]), json!({})));
    assert_eq!(filaments(Some(&doc(json!({}))), &["body1"]), (json!([]), json!({})));
    assert_eq!(filaments(None, &["body1"]), (json!([]), json!({})));
}

#[test]
fn past_eight_colours_a_body_takes_the_nearest_filament() {
    let mats: Vec<Value> =
        (0..9).map(|i| json!({"id": format!("m{i}"), "color": format!("#{:02x}0000", i * 30)})).collect();
    let assign: Map<String, Value> = (0..9).map(|i| (format!("body{i}"), json!(format!("m{i}")))).collect();
    let d = doc(json!({"materials": mats, "bodyMaterial": assign}));
    let ids: Vec<String> = (0..9).map(|i| format!("body{i}")).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (palette, colors) = filaments(Some(&d), &refs);
    assert_eq!(palette.as_array().unwrap().len(), MAX_FILAMENTS);
    assert_eq!(colors["body8"], json!(7), "0xF0 red lands on 0xD2 red");
}
