use std::io::{Cursor, Read};

use serde_json::{json, Value};

use super::*;

const TRI_A: [f64; 9] = [0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 10.0, 0.0];
const TRI_B: [f64; 9] = [0.0, 0.0, 5.0, 20.0, 0.0, 5.0, 0.0, 20.5, 5.0];
const IDX: [u32; 3] = [0, 1, 2];

fn entries(bytes: &[u8]) -> Vec<(String, String)> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            assert_eq!(f.compression(), zip::CompressionMethod::Deflated);
            let mut s = String::new();
            f.read_to_string(&mut s).unwrap();
            (f.name().unwrap().into_owned(), s)
        })
        .collect()
}

fn entry<'a>(all: &'a [(String, String)], name: &str) -> &'a str {
    &all.iter().find(|(n, _)| n == name).unwrap().1
}

fn two_bodies<'a>() -> [ProjectBody<'a>; 2] {
    [
        ProjectBody { positions: &TRI_A, indices: &IDX, name: "A & <B>", slot: 1 },
        ProjectBody { positions: &TRI_B, indices: &IDX, name: "", slot: 0 },
    ]
}

fn palette() -> Vec<Slot> {
    sanitize_palette(&[json!({"name": "Red", "color": "#ff0000", "material": "PETG"}), json!({"color": "00ff00"})])
}

const MODEL_HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\" xmlns:m=\"http://schemas.microsoft.com/3dmanufacturing/material/2015/02\" xmlns:BambuStudio=\"http://schemas.bambulab.com/package/2021\">\n <metadata name=\"Application\">FundaCAD</metadata>\n <metadata name=\"BambuStudio:3mfVersion\">1</metadata>\n <resources>";
const MESH_A: &str = "<mesh><vertices><vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"10\" y=\"0\" z=\"0\"/><vertex x=\"0\" y=\"10\" z=\"0\"/></vertices><triangles><triangle v1=\"0\" v2=\"1\" v3=\"2\"/></triangles></mesh>";
const MESH_B: &str = "<mesh><vertices><vertex x=\"0\" y=\"0\" z=\"5\"/><vertex x=\"20\" y=\"0\" z=\"5\"/><vertex x=\"0\" y=\"20.5\" z=\"5\"/></vertices><triangles><triangle v1=\"0\" v2=\"1\" v3=\"2\"/></triangles></mesh>";
const ITEMS: &str = "<item objectid=\"2\" transform=\"1 0 0 0 1 0 0 0 1 125 124.75 -0\" printable=\"1\"/><item objectid=\"3\" transform=\"1 0 0 0 1 0 0 0 1 125 124.75 -0\" printable=\"1\"/>";

/// The bytes of every entry as FundaCAD 1's `write_project_3mf` formats them for the same input, its format strings
/// filled in by hand.
#[test]
fn matches_fundacad_1_golden() {
    let bytes = write_project_bytes(&two_bodies(), &palette(), &base_settings()).unwrap();
    let all = entries(&bytes);
    let names: Vec<&str> = all.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "[Content_Types].xml",
            "_rels/.rels",
            "3D/3dmodel.model",
            "Metadata/model_settings.config",
            "Metadata/project_settings.config"
        ]
    );
    assert_eq!(entry(&all, "[Content_Types].xml"), super::super::threemf::CONTENT_TYPES);
    assert_eq!(entry(&all, "_rels/.rels"), super::super::threemf::RELS);
    let model = format!(
        "{MODEL_HEAD}<m:basematerials id=\"1\"><m:base name=\"Red\" displaycolor=\"#FF0000FF\"/><m:base name=\"Filament 2\" displaycolor=\"#00FF00FF\"/></m:basematerials><object id=\"2\" type=\"model\" name=\"A &amp; &lt;B&gt;\" pid=\"1\" pindex=\"1\">{MESH_A}</object><object id=\"3\" type=\"model\" name=\"Body2\" pid=\"1\" pindex=\"0\">{MESH_B}</object></resources>\n <build>{ITEMS}</build>\n</model>"
    );
    assert_eq!(entry(&all, "3D/3dmodel.model"), model);
    let cfg = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n  <object id=\"2\">\n    <metadata key=\"name\" value=\"A &amp; &lt;B&gt;\"/>\n    <metadata key=\"extruder\" value=\"2\"/>\n    <part id=\"1\" subtype=\"normal_part\">\n      <metadata key=\"name\" value=\"A &amp; &lt;B&gt;\"/>\n    </part>\n  </object>\n  <object id=\"3\">\n    <metadata key=\"name\" value=\"Body2\"/>\n    <metadata key=\"extruder\" value=\"1\"/>\n    <part id=\"1\" subtype=\"normal_part\">\n      <metadata key=\"name\" value=\"Body2\"/>\n    </part>\n  </object>\n</config>";
    assert_eq!(entry(&all, "Metadata/model_settings.config"), cfg);
    let proj = "{\n \"filament_colour\": [\n  \"#FF0000\",\n  \"#00FF00\"\n ],\n \"filament_type\": [\n  \"PETG\",\n  \"PLA\"\n ],\n \"printer_model\": \"Snapmaker U1\",\n \"printer_variant\": \"0.4\",\n \"version\": \"2.4.0.0\"\n}";
    assert_eq!(entry(&all, "Metadata/project_settings.config"), proj);
}

fn count(hay: &str, needle: &str) -> usize {
    hay.matches(needle).count()
}

#[test]
fn objects_colours_extruders_and_build_items() {
    let bytes = write_project_bytes(&two_bodies(), &palette(), &base_settings()).unwrap();
    let all = entries(&bytes);
    let model = entry(&all, "3D/3dmodel.model");
    assert_eq!(count(model, "<object id="), 2);
    assert_eq!(count(model, "<m:base "), 2);
    assert_eq!(count(model, "<item objectid="), 2);
    assert!(model.contains("displaycolor=\"#FF0000FF\"") && model.contains("displaycolor=\"#00FF00FF\""));
    let cfg = entry(&all, "Metadata/model_settings.config");
    let extruders: Vec<&str> =
        cfg.match_indices("key=\"extruder\" value=\"").map(|(i, m)| &cfg[i + m.len()..i + m.len() + 1]).collect();
    assert_eq!(extruders, ["2", "1"]);
}

#[test]
fn without_a_palette_every_body_is_extruder_one_and_uncoloured() {
    let bodies = two_bodies();
    let all = entries(&write_project_bytes(&bodies, &[], &base_settings()).unwrap());
    let model = entry(&all, "3D/3dmodel.model");
    assert!(!model.contains("basematerials") && !model.contains("pindex"));
    assert!(model.contains("<object id=\"2\" type=\"model\" name=\"A &amp; &lt;B&gt;\">"));
    let cfg = entry(&all, "Metadata/model_settings.config");
    assert_eq!(count(cfg, "key=\"extruder\" value=\"1\""), 2);
    let proj = entry(&all, "Metadata/project_settings.config");
    assert_eq!(
        proj,
        "{\n \"printer_model\": \"Snapmaker U1\",\n \"printer_variant\": \"0.4\",\n \"version\": \"2.4.0.0\"\n}"
    );
}

#[test]
fn a_slot_past_the_palette_prints_with_the_first() {
    let bodies = [ProjectBody { positions: &TRI_A, indices: &IDX, name: "x", slot: 7 }];
    let all = entries(&write_project_bytes(&bodies, &palette(), &[]).unwrap());
    assert!(entry(&all, "3D/3dmodel.model").contains("pindex=\"0\""));
    assert!(entry(&all, "Metadata/model_settings.config").contains("key=\"extruder\" value=\"1\""));
}

#[test]
fn settings_override_in_place_and_add_after() {
    let mut s = base_settings();
    set_setting(&mut s, "printer_variant", json!("0.6"));
    set_setting(&mut s, "filament_colour", json!(["#000000"]));
    set_setting(&mut s, "nozzle", json!(["0.6", 1.5, 2]));
    let text = project_settings(&palette(), &s);
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["printer_variant"], "0.6");
    assert_eq!(v["filament_colour"], json!(["#000000"]));
    assert!(text.starts_with("{\n \"filament_colour\": [\n  \"#000000\"\n ],\n \"filament_type\""));
    assert!(text.ends_with("\"nozzle\": [\n  \"0.6\",\n  1.5,\n  2\n ]\n}"));
}

#[test]
fn palette_is_clamped_and_normalised() {
    let raw: Vec<Value> = (0..10).map(|i| json!({"color": format!("#abcdef{i}{i}"), "material": " "})).collect();
    let p = sanitize_palette(&raw);
    assert_eq!(p.len(), MAX_SLOTS);
    assert_eq!(p[0], Slot { name: "Filament 1".into(), color: "#ABCDEF".into(), material: None });
    assert_eq!(norm_color(Some(&json!("nope"))), "#808080");
    assert_eq!(norm_color(None), "#808080");
    assert_eq!(norm_color(Some(&json!("#12ab3C"))), "#12AB3C");
    let long = "n".repeat(300);
    assert_eq!(sanitize_palette(&[json!({ "name": long })])[0].name.len(), 100);
}

#[test]
fn slot_of_reads_body_colours() {
    let m = json!({"a": 1, "b": 5, "c": -1, "d": "1", "e": null}).as_object().unwrap().clone();
    assert_eq!(slot_of(&m, "a", 2), 1);
    assert_eq!(slot_of(&m, "b", 2), 0);
    assert_eq!(slot_of(&m, "c", 2), 0);
    assert_eq!(slot_of(&m, "d", 2), 1);
    assert_eq!(slot_of(&m, "e", 2), 0);
    assert_eq!(slot_of(&m, "missing", 2), 0);
}

#[test]
fn quoteattr_is_pythons() {
    assert_eq!(quoteattr("a\"b"), "'a\"b'");
    assert_eq!(quoteattr("a\"b'c"), "\"a&quot;b'c\"");
    assert_eq!(quoteattr("t\tn\n"), "\"t&#9;n&#10;\"");
}

#[test]
fn no_bodies_is_an_error() {
    assert!(write_project_bytes(&[], &palette(), &[]).is_err());
}
