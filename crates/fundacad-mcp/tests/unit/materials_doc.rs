//! Material edits on the document map, checked against what the Render workspace would write for the same edit.

use fundacad_core::material_library::{retired, shipped};
use fundacad_mcp::materials_doc::*;
use fundacad_mcp::mesh::MeshBody;
use fundacad_mcp::model::{new_document, Doc};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn args(v: Value) -> serde_json::Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn ids(doc: &Doc) -> Vec<String> {
    library(doc).iter().map(|m| m["id"].as_str().unwrap().to_string()).collect()
}

fn find(doc: &Doc, id: &str) -> Value {
    library(doc).into_iter().find(|m| m["id"] == id).map(Value::Object).unwrap_or(Value::Null)
}

/// `count` unit squares stacked up from `z`, one face each.
fn flat_faces(id: &str, count: u32, z: f32) -> MeshBody {
    let mut positions = vec![];
    let mut indices = vec![];
    for n in 0..count {
        let at = z + 5.0 * n as f32;
        positions.extend([0.0, 0.0, at, 1.0, 0.0, at, 1.0, 1.0, at, 0.0, 1.0, at]);
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| i + 4 * n));
    }
    MeshBody {
        info: json!({"id": id, "faceCount": count}).as_object().unwrap().clone(),
        positions,
        indices,
        face_ids: (0..count).flat_map(|n| [n, n]).collect(),
        edges: vec![],
    }
}

#[test]
fn a_missing_or_empty_library_reads_as_the_shipped_one_and_rows_are_repaired() {
    let mut doc = new_document();
    let shipped_ids: Vec<String> = shipped().iter().map(|m| m["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids(&doc), shipped_ids);
    doc.insert("materials".into(), json!([]));
    assert_eq!(ids(&doc), shipped_ids);
    doc.insert("materials".into(), json!([{"color": "#f00", "roughness": 3}, {"name": "no colour"}]));
    assert_eq!(
        Value::Object(library(&doc)[0].clone()),
        json!({"id": "m-material-1", "name": "m-material-1", "color": "#ff0000", "roughness": 1})
    );
    assert_eq!(library(&doc).len(), 1);
}

#[test]
fn creating_appends_to_the_library_like_add_material() {
    let mut doc = new_document();
    let out = set(&mut doc, &args(json!({"name": "Blue anodised", "metalness": 0.8}))).unwrap();
    assert!(out.created);
    assert_eq!(out.id, "m-blue-anodised");
    assert_eq!(
        Value::Object(out.material),
        json!({"id": "m-blue-anodised", "name": "Blue anodised", "color": "#9aa7b4", "metalness": 0.8})
    );
    let lib = doc["materials"].as_array().unwrap();
    assert_eq!(lib.len(), shipped().len() + 1, "the shipped rows are kept in front of it");
    let again = set(&mut doc, &args(json!({"name": "Blue anodised", "color": "#2050c0"}))).unwrap();
    assert_eq!(again.id, "m-blue-anodised-2");
    let unnamed = set(&mut doc, &args(json!({"id": "m-mine"}))).unwrap();
    assert_eq!((unnamed.id.as_str(), unnamed.material["name"].as_str()), ("m-mine", Some("Material")));
}

#[test]
fn from_copies_a_shipped_or_document_material_under_a_fresh_name() {
    let mut doc = new_document();
    let out = set(&mut doc, &args(json!({"from": "glass", "attenuationColor": "#2a8f6a"}))).unwrap();
    assert_eq!(out.id, "m-glass-clear-2");
    assert_eq!(out.material["name"], "Glass, clear 2");
    assert_eq!((&out.material["transmissionWeight"], &out.material["group"]), (&json!(1), &json!("glass")));
    assert_eq!(out.material["attenuationColor"], "#2a8f6a");
    assert!(set(&mut doc, &args(json!({"from": "m-nothing"}))).unwrap_err().0.contains("m-nothing"));
}

#[test]
fn an_edit_keeps_the_other_fields_and_null_goes_back_to_the_default() {
    let mut doc = new_document();
    let before = ids(&doc);
    let edit = json!({"id": "paint-gloss-red", "roughness": 0.2, "clearcoat": null, "flakes": 0.6});
    let out = set(&mut doc, &args(edit)).unwrap();
    assert!(!out.created);
    assert_eq!(
        find(&doc, "paint-gloss-red"),
        json!({"id": "paint-gloss-red", "name": "Gloss paint, red", "color": "#a51321", "group": "paint", "metalness": 0,
            "roughness": 0.2, "flakes": 0.6})
    );
    let renamed = set(&mut doc, &args(json!({"id": "paint-gloss-red", "name": "Paint"}))).unwrap();
    assert_eq!(renamed.material["name"], "Paint");
    assert_eq!(ids(&doc), before, "an edit stays where it was");
}

#[test]
fn from_on_an_existing_material_resets_its_look_but_keeps_its_id_and_name() {
    let mut doc = new_document();
    let out = set(&mut doc, &args(json!({"id": "oak", "from": "chrome"}))).unwrap();
    assert_eq!(
        Value::Object(out.material),
        json!({"id": "oak", "name": "Oak", "color": "#e8ecf0", "group": "metal", "metalness": 1, "roughness": 0.03})
    );
}

#[test]
fn out_of_range_numbers_are_clamped_and_said() {
    let mut doc = new_document();
    let out = set(&mut doc, &args(json!({"name": "Hot", "roughness": 1.5, "ior": 0.5}))).unwrap();
    assert_eq!(out.material["roughness"], json!(1));
    assert_eq!(out.material["ior"], json!(1));
    assert!(out.notes.iter().any(|n| n.contains("roughness") && n.contains("1.5")), "{:?}", out.notes);
    assert!(out.notes.iter().any(|n| n.contains("ior")), "{:?}", out.notes);
}

#[test]
fn the_finer_lobes_are_stored_and_what_is_at_its_default_leaves_the_entry() {
    let mut doc = new_document();
    let out = set(
        &mut doc,
        &args(json!({
            "id": "m-velvet", "name": "Velvet", "color": "#802040", "metalness": 0, "sheen": 0.7, "sheenRoughness": 0.8,
            "sheenColor": "#ffd0e0", "anisotropyRotation": 200, "clearcoatIor": 1.5, "transmissionWeight": 0,
            "thinWalled": true, "castsLight": true, "subsurfaceRadius": [1, 0.5, 0.001]
        })),
    )
    .unwrap();
    assert_eq!(
        Value::Object(out.material),
        json!({
            "id": "m-velvet", "name": "Velvet", "color": "#802040", "metalness": 0, "sheen": 0.7,
            "sheenColor": "#ffd0e0", "anisotropyRotation": 180, "transmissionWeight": 0, "thinWalled": true,
            "subsurfaceRadius": [1, 0.5, 0.01]
        })
    );
    for key in ["anisotropyRotation", "subsurfaceRadius"] {
        assert!(out.notes.iter().any(|n| n.contains(key)), "{key}: {:?}", out.notes);
    }
}

#[test]
fn an_older_reach_past_the_panel_survives_an_edit_of_something_else() {
    let mut doc = new_document();
    let reach = json!([2.0, 0.5, 0.3]);
    let first = set(
        &mut doc,
        &args(json!({"id": "a", "name": "A", "color": "#fff", "subsurfaceRadius": reach,
            "subsurfaceScale": 50})),
    )
    .unwrap();
    assert!(first.notes.is_empty(), "{:?}", first.notes);
    let out = set(&mut doc, &args(json!({"id": "a", "roughness": 0.2}))).unwrap();
    assert_eq!(out.material["subsurfaceRadius"], json!([2, 0.5, 0.3]));
    assert_eq!(out.material["subsurfaceScale"], json!(50));
}

#[test]
fn typos_and_wrong_kinds_are_refused_before_anything_is_written() {
    let mut doc = new_document();
    let cases = [
        (json!({"name": "A", "rougness": 0.3}), "rougness"),
        (json!({"name": "A", "color": "red"}), "color"),
        (json!({"name": "A", "metalness": "high"}), "metalness"),
        (json!({"name": "A", "castsLight": "no"}), "castsLight"),
        (json!({"name": "A", "thinWalled": 1}), "thinWalled"),
        (json!({"name": "A", "subsurfaceRadius": [1, 0.5]}), "subsurfaceRadius"),
        (json!({"name": "A", "specularColor": 12}), "specularColor"),
        (json!({"name": "  "}), "name"),
        (json!({"id": "steel", "color": null}), "color"),
        (json!({"name": "A", "surface": {"kind": "plaid", "scale": 1, "amount": 0.5}}), "surface"),
        (json!({"name": "A", "surfaceGraph": {"nodes": [], "output": "out"}}), "surfaceGraph"),
    ];
    for (a, word) in cases {
        let e = set(&mut doc, &args(a.clone())).unwrap_err().0;
        assert!(e.contains(word), "{a}: {e}");
    }
    assert!(!doc.contains_key("materials"));
}

#[test]
fn a_surface_and_a_graph_are_stored_in_the_node_editor_form_and_repairs_are_said() {
    let mut doc = new_document();
    let graph = json!({
        "nodes": [
            {"id": "n1", "type": "noise", "params": {"scale": 4}, "x": 10, "y": 20},
            {"id": "n2", "type": "sparkle"},
            {"id": "out", "type": "output", "in": {"roughness": "n1"}}
        ],
        "output": "out"
    });
    let surface = json!({"kind": "brushed", "scale": 2, "amount": 1.4, "angle": 45});
    let out = set(&mut doc, &args(json!({"name": "Brushed", "surface": surface, "surfaceGraph": graph}))).unwrap();
    assert_eq!(out.material["surface"], json!({"kind": "brushed", "scale": 2, "amount": 1, "angle": 45}));
    assert_eq!(out.material["surfaceGraph"]["nodes"].as_array().unwrap().len(), 2);
    assert!(out.notes.iter().any(|n| n.contains("surface")), "{:?}", out.notes);
    assert!(out.notes.iter().any(|n| n.contains("n2")), "{:?}", out.notes);
}

#[test]
fn assigning_writes_the_overlays_and_the_library_and_clearing_takes_them_back_out() {
    let mut doc = new_document();
    doc.insert("facePrints".into(), json!({"body1#2": {"area": 1}, "body2#0": {"area": 2}}));
    assign(&mut doc, Some("steel"), &["body1".into()], &[("body1".into(), 2), ("body1".into(), 5)]).unwrap();
    assert_eq!(doc["bodyMaterial"], json!({"body1": "steel"}));
    assert_eq!(doc["faceMaterials"], json!({"body1#2": "steel", "body1#5": "steel"}));
    assert_eq!(doc["facePrints"], json!({"body2#0": {"area": 2}}), "a rewritten face resolves by its index");
    assert_eq!(doc["materials"].as_array().unwrap().len(), shipped().len(), "worn, so the library is saved");
    let worn = uses(&doc);
    assert_eq!(worn["steel"].bodies, vec!["body1".to_string()]);
    assert_eq!(worn["steel"].faces, vec![("body1".to_string(), 2), ("body1".to_string(), 5)]);
    assert!(assign(&mut doc, Some("m-none"), &["body1".into()], &[]).unwrap_err().0.contains("m-none"));
    assign(&mut doc, None, &["body1".into()], &[("body1".into(), 2), ("body1".into(), 5)]).unwrap();
    for key in ["bodyMaterial", "faceMaterials", "materials"] {
        assert!(!doc.contains_key(key), "{key} is gone once nothing wears the shipped library");
    }
}

#[test]
fn the_set_of_an_earlier_release_gives_way_to_the_shipped_one_as_in_the_app() {
    let mut doc = new_document();
    let mut old = retired()[..22].to_vec();
    old[0]["name"] = json!("Aluminium");
    doc.insert("materials".into(), Value::Array(old));
    doc.insert("bodyMaterial".into(), json!({"body1": "m-wood"}));
    let got = ids(&doc);
    assert_eq!((got[0].as_str(), got.len()), ("m-wood", shipped().len() + 1), "what is worn stays");
    assign(&mut doc, Some("oak"), &["body1".into()], &[]).unwrap();
    assert_eq!(doc["materialsSet"], json!(5));
    assert!(ids(&doc).contains(&"m-wood".to_string()), "it was in the library that was written");
}

#[test]
fn the_built_in_materials_are_in_the_form_an_edit_writes() {
    for m in shipped().iter().chain(retired()) {
        assert_eq!(fundacad_mcp::materials::normalize_material(m, 0).map(Value::Object).as_ref(), Some(m));
    }
}

#[test]
fn a_material_goes_to_a_group_and_leaves_it() {
    let mut doc = new_document();
    set(&mut doc, &args(json!({"id": "m-a", "name": "A", "group": " Handles "}))).unwrap();
    assert_eq!(find(&doc, "m-a")["group"], "Handles");
    assert!(set(&mut doc, &args(json!({"id": "m-a", "group": 4}))).unwrap_err().0.contains("group"));
    set(&mut doc, &args(json!({"id": "m-a", "group": null}))).unwrap();
    assert!(find(&doc, "m-a").get("group").is_none());
}

#[test]
fn removing_drops_every_use_and_its_prints() {
    let mut doc = new_document();
    set(&mut doc, &args(json!({"id": "m-mine", "color": "#123456"}))).unwrap();
    assign(&mut doc, Some("m-mine"), &["body1".into(), "body2".into()], &[("body3".into(), 1)]).unwrap();
    assign(&mut doc, Some("steel"), &["body4".into()], &[]).unwrap();
    doc.insert("facePrints".into(), json!({"body3#1": {"area": 1}}));
    let gone = remove(&mut doc, &["m-mine".into()]).unwrap();
    assert_eq!(gone.bodies, vec!["body1".to_string(), "body2".to_string()]);
    assert_eq!(gone.faces, vec![("body3".to_string(), 1)]);
    assert_eq!(doc["bodyMaterial"], json!({"body4": "steel"}));
    assert!(!doc.contains_key("faceMaterials") && !doc.contains_key("facePrints"));
    assert!(!ids(&doc).contains(&"m-mine".to_string()));
    assert!(remove(&mut doc, &["m-mine".into()]).unwrap_err().0.contains("m-mine"));
}

#[test]
fn a_graph_the_shader_could_not_compile_is_refused() {
    let out = |wires: Value| json!({"id": "o", "type": "output", "in": wires});
    let noise = json!({"id": "n", "type": "noise"});
    let ramp = json!({"id": "r", "type": "ramp", "in": {"t": "n"}});
    let cases = [
        (json!({"nodes": [noise, out(json!({"roughness": "gone"}))], "output": "o"}), "gone"),
        (json!({"nodes": [noise, ramp, out(json!({"roughness": "r"}))], "output": "o"}), "a color"),
        (json!({"nodes": [noise, out(json!({"color": "n"}))], "output": "o"}), "a number"),
        (json!({"nodes": [noise, out(json!({"glow": "n"}))], "output": "o"}), "glow"),
        (
            json!({"nodes": [{"id": "n", "type": "mix", "in": {"a": "o"}}, out(json!({"bump": "n"}))], "output": "o"}),
            "output",
        ),
        (
            json!({"nodes": [{"id": "a", "type": "mix", "in": {"a": "b"}}, {"id": "b", "type": "mix", "in": {"a": "a"}},
                             out(json!({"bump": "a"}))], "output": "o"}),
            "loop",
        ),
        (json!({"nodes": [noise, noise, out(json!({"bump": "n"}))], "output": "o"}), "twice"),
        (
            json!({"nodes": [{"id": "a-b", "type": "noise"}, {"id": "a_b", "type": "noise"}, out(json!({"bump": "a-b"}))],
                   "output": "o"}),
            "twice",
        ),
        (json!({"nodes": [noise], "output": "n"}), "output"),
        (
            json!({"nodes": [{"id": "r", "type": "ramp", "params": {"colorA": "red"}}, out(json!({"color": "r"}))],
                   "output": "o"}),
            "colorA",
        ),
        (
            json!({"nodes": [{"id": "r", "type": "colorramp", "params": {"stops": "black to white"}},
                             out(json!({"color": "r"}))], "output": "o"}),
            "stops",
        ),
    ];
    for (graph, word) in cases {
        let mut doc = new_document();
        let e = set(&mut doc, &args(json!({"name": "A", "surfaceGraph": graph.clone()}))).unwrap_err().0;
        assert!(e.contains(word), "{graph}: {e}");
    }
    let good = json!({"nodes": [
        {"id": "n", "type": "noise", "params": {"scale": 3}},
        {"id": "r", "type": "colorramp", "params": {"stops": "0:#102030;1:#a0b0c0"}, "in": {"t": "n"}},
        {"id": "o", "type": "output", "in": {"roughness": "n", "color": "r"}, "params": {"colorAmount": 0.5}}
    ], "output": "o"});
    let mut doc = new_document();
    set(&mut doc, &args(json!({"name": "A", "surfaceGraph": good}))).unwrap();
}

#[test]
fn every_input_of_the_material_node_takes_a_wire_of_its_kind() {
    let wired = |port: &str, src: &str| {
        let graph = json!({"nodes": [
            {"id": "v", "type": "noise"},
            {"id": "c", "type": "rgb", "params": {"color": "#a51321"}},
            {"id": "m", "type": "principled", "in": {port: src}},
            {"id": "o", "type": "output", "in": {"surface": "m"}}
        ], "output": "o"});
        set(&mut new_document(), &args(json!({"name": "A", "surfaceGraph": graph}))).is_ok()
    };
    for port in ["transmission", "ior", "dispersion", "tintDepth", "subsurface", "coat"] {
        assert!(wired(port, "v") && !wired(port, "c"), "{port} takes a number");
    }
    for port in ["tint", "subsurfaceRadius"] {
        assert!(wired(port, "c") && !wired(port, "v"), "{port} takes a colour");
    }
    assert!(wired("emission", "v") && wired("emission", "c"), "a strength or the light itself");
}

#[test]
fn a_node_editor_graph_with_the_principled_bsdf_is_kept_whole() {
    let graph = json!({"nodes": [
        {"id": "bsdf", "type": "principled", "x": 0, "y": 0, "in": {"roughness": "v", "baseColor": "c", "normal": "b"}},
        {"id": "out", "type": "output", "x": 300, "y": 0, "in": {"surface": "bsdf"}},
        {"id": "v", "type": "value", "params": {"value": 0.2}, "x": -200, "y": 0, "muted": true},
        {"id": "c", "type": "rgb", "params": {"color": "#a51321"}, "x": -200, "y": 100},
        {"id": "b", "type": "bump", "x": -200, "y": 200}
    ], "output": "out"});
    let mut doc = new_document();
    let out = set(&mut doc, &args(json!({"name": "A", "surfaceGraph": graph}))).unwrap();
    assert_eq!(out.material["surfaceGraph"]["nodes"].as_array().unwrap().len(), 5);
    assert_eq!(out.material["surfaceGraph"]["nodes"][2]["muted"], json!(true));
    let wrong = json!({"nodes": [
        {"id": "bsdf", "type": "principled", "in": {"roughness": "c"}},
        {"id": "c", "type": "rgb"},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"});
    let e = set(&mut doc, &args(json!({"name": "B", "surfaceGraph": wrong}))).unwrap_err().0;
    assert!(e.contains("takes a number"), "{e}");
}

#[test]
fn the_list_shows_what_is_made_or_worn_and_names_the_shipped_rest() {
    let mut doc = new_document();
    let list = |doc: &Doc| fundacad_mcp::materials_doc::list(doc, &[]).unwrap();
    let text = list(&doc);
    assert!(text.len() < 4000, "{} bytes", text.len());
    assert!(text.contains("metal: aluminum, aluminum-brushed, "), "{text}");
    assert!(text.contains("no materials of its own"), "{text}");
    set(&mut doc, &args(json!({"id": "m-mine", "color": "#123456", "emissive": 0.5}))).unwrap();
    assign(&mut doc, Some("m-mine"), &["body1".into()], &[("body2".into(), 3)]).unwrap();
    doc.insert("bodyMaterial".into(), json!({"body1": "m-mine", "body9": "m-lost"}));
    let text = list(&doc);
    assert!(text.contains(r##""id":"m-mine","name":"Material","color":"#123456","emissive":0.5"##), "{text}");
    assert!(text.contains("body1") && text.contains("body2 F3"), "{text}");
    assert!(text.contains("m-lost"), "a body wearing a missing material is pointed out: {text}");
    assign(&mut doc, Some("chrome"), &["body3".into()], &[]).unwrap();
    remove(&mut doc, &["gold".into()]).unwrap();
    let text = list(&doc);
    assert!(text.contains(r##""metalness":1,"roughness":0.03} worn by bodies body3"##), "{text}");
    assert!(text.ends_with("to copy with `from`:\nmetal: gold"), "{text}");
    let one = fundacad_mcp::materials_doc::list(&doc, &["gold".into()]).unwrap();
    assert!(one.starts_with(r##"{"id":"gold","##) && one.contains("surfaceGraph"), "{one}");
    assert!(fundacad_mcp::materials_doc::list(&doc, &["nope".into()]).unwrap_err().0.contains("nope"));
}

#[test]
fn a_face_lost_in_a_rebuild_paints_nothing_and_the_list_says_so() {
    let mesh = flat_faces("body1", 2, 0.0);
    let here = fundacad_mcp::face_prints::body_prints(&mesh)[0].clone();
    let gone = fundacad_mcp::face_prints::body_prints(&flat_faces("body1", 3, 50.0))[1].clone();
    let mut d = new_document();
    d.insert("materials".into(), json!([{"id": "m-a", "color": "#102030"}, {"id": "m-b", "color": "#fff"}]));
    d.insert("faceMaterials".into(), json!({"body1#1": "m-a", "body1#0": "m-b", "body1#9": "m-b", "body2#0": "m-a"}));
    d.insert("facePrints".into(), json!({"body1#1": gone, "body1#0": here}));
    let mesh = [mesh];

    let got = paint(&d, &mesh);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got["body1"].faces, BTreeMap::from([(0, [255, 255, 255])]), "F1 is another face by now");
    assert_eq!(
        lost_faces_note(&d, &mesh).as_deref(),
        Some(
            "On no face since a rebuild, so drawn nowhere: body1 F1 (m-a), body1 F9 (m-b), body2 F0 (m-a). Those numbers may name other faces now. material_assign can put a material on the face again, or clear the old number."
        )
    );

    let mut held = d.clone();
    held.insert("suppressed".into(), json!(["f1"]));
    assert_eq!(lost_faces_note(&held, &mesh), None, "numbers mean nothing while the timeline is not whole");

    d.insert("faceMaterials".into(), json!({"body1#0": "m-b"}));
    assert_eq!(lost_faces_note(&d, &mesh), None);
}

#[test]
fn saved_face_numbers_from_before_the_last_build_are_called_out() {
    let mut d = new_document();
    assert_eq!(unbuilt_faces_note(&d), None, "no face wears anything");
    d.insert("faceMaterials".into(), json!({"body1#1": "m-a"}));
    assert_eq!(
        unbuilt_faces_note(&d).as_deref(),
        Some(
            "The document has not been built since it last changed, so these face numbers may name other faces. After `build` they are current, and this list names any that are on no face."
        )
    );
    d.insert("rollback".into(), json!("f1"));
    assert_eq!(unbuilt_faces_note(&d), None, "a build does not move them while the timeline is not whole");
}

#[test]
fn a_face_moves_to_its_new_number_unless_the_timeline_is_not_whole() {
    let quad = |z: f32| [0.0, 0.0, z, 1.0, 0.0, z, 1.0, 1.0, z, 0.0, 1.0, z];
    let mesh = MeshBody {
        info: json!({"id": "body1", "faceCount": 2}).as_object().unwrap().clone(),
        positions: [quad(0.0), quad(5.0)].concat(),
        indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
        face_ids: vec![0, 0, 1, 1],
        edges: vec![],
    };
    let lower = fundacad_mcp::face_prints::body_prints(&mesh)[0].clone();
    let doc = |extra: Value| {
        let mut d = json!({"faceMaterials": {"body1#1": "m-a"}, "facePrints": {"body1#1": lower}});
        d.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        d.as_object().unwrap().clone()
    };

    let mut whole = doc(json!({}));
    let mesh = std::sync::Arc::new(vec![mesh]);
    fundacad_mcp::face_prints::Looks::of(&whole).follow(&mut whole, &mesh, &json!({}));
    assert_eq!(whole["faceMaterials"], json!({"body1#0": "m-a"}));
    assert_eq!(whole["facePrints"], json!({"body1#0": lower}));

    for off in [json!({"rollback": 1}), json!({"suppressed": ["f1"]})] {
        let mut held = doc(off);
        fundacad_mcp::face_prints::Looks::of(&held).follow(&mut held, &mesh, &json!({}));
        assert_eq!(held["faceMaterials"], json!({"body1#1": "m-a"}));
    }
}

#[test]
fn the_live_edit_says_what_a_material_edit_changed_and_nothing_else() {
    let mut before = new_document();
    let m_a = json!({"id": "m-a", "name": "A", "color": "#111111"});
    before.insert("materials".into(), json!([m_a]));
    before.insert("bodyMaterial".into(), json!({"body1": "m-a", "body2": "m-a"}));
    before.insert("faceMaterials".into(), json!({"body1#1": "m-a", "body1#2": "m-a"}));
    before.insert("facePrints".into(), json!({"body1#1": {"p": [1]}, "body1#2": {"p": [2]}}));

    assert_eq!(live_edit(&before, &before), json!({"kind": "materials"}));

    let mut after = before.clone();
    after.insert("features".into(), json!([{"id": "other"}]));
    after.insert("bodyMaterial".into(), json!({"body1": "m-a", "body3": "m-a"}));
    after.insert("faceMaterials".into(), json!({"body1#1": "m-a", "body1#5": "m-a"}));
    after.insert("facePrints".into(), json!({"body1#1": {"p": [9]}, "body1#5": {"p": [5]}}));
    assert_eq!(
        live_edit(&before, &after),
        json!({"kind": "materials",
        "bodies": {"body2": null, "body3": "m-a"},
        "faces": [
            {"body": "body1", "face": 1, "material": "m-a", "print": {"p": [9]}},
            {"body": "body1", "face": 2, "material": null},
            {"body": "body1", "face": 5, "material": "m-a", "print": {"p": [5]}},
        ]})
    );

    let mut edited = before.clone();
    set(&mut edited, &args(json!({"id": "m-a", "roughness": 0.5}))).unwrap();
    let edit = live_edit(&before, &edited);
    assert_eq!(edit["library"], Value::Array(library(&edited).into_iter().map(Value::Object).collect()));
    assert!(edit.get("bodies").is_none() && edit.get("faces").is_none(), "{edit}");

    // The shipped library stands in for a missing one, so writing it down is no change.
    let mut bare = new_document();
    let plain = bare.clone();
    assign(&mut bare, None, &["body1".to_string()], &[]).unwrap();
    assert_eq!(live_edit(&plain, &bare), json!({"kind": "materials"}));
}

#[test]
fn the_paint_for_view_reads_the_assignments_and_skips_what_it_cannot_place() {
    let mut d = new_document();
    d.insert(
        "materials".into(),
        json!([{"id": "m-a", "name": "A", "color": "#102030"}, {"id": "m-b", "color": "#fff"}]),
    );
    d.insert("bodyMaterial".into(), json!({"body1": "m-a", "body2": "m-gone"}));
    d.insert("faceMaterials".into(), json!({"body1#2": "m-b", "body3#0": "m-a", "nonsense": "m-a"}));
    let mesh = [flat_faces("body1", 3, 0.0), flat_faces("body3", 1, 0.0)];
    let got = paint(&d, &mesh);
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got["body1"].body, Some([16, 32, 48]));
    assert_eq!(got["body1"].faces.get(&2), Some(&[255, 255, 255]));
    assert_eq!((got["body3"].body, got["body3"].faces.get(&0)), (None, Some(&[16, 32, 48])));

    // Under a rollback the numbers belong to another build than the one drawn.
    d.insert("rollback".into(), json!(1));
    let held = paint(&d, &mesh);
    assert_eq!(held["body1"].body, Some([16, 32, 48]));
    assert!(held["body1"].faces.is_empty() && !held.contains_key("body3"), "{held:?}");
}

#[test]
fn wear_and_the_edge_nodes_are_stored_and_wrong_ones_are_said() {
    let mut doc = new_document();
    let graph = |port: &str| {
        json!({"nodes": [
            {"id": "n", "type": "noise"},
            {"id": "e", "type": "edge", "params": {"side": "inner", "width": 2}, "in": {port: "n"}},
            {"id": "a", "type": "occlusion", "params": {"reach": 8}},
            {"id": "m", "type": "mix", "in": {"a": "e", "b": "a"}},
            {"id": "o", "type": "output", "in": {"roughness": "m"}}
        ], "output": "o"})
    };
    let wear = json!({"name": "Worn", "color": "#3f6b52", "wearAmount": 1.4, "wearWidth": 1, "wearColor": "#8F959B",
        "dirtAmount": 0.3, "surfaceGraph": graph("breakup")});
    let out = set(&mut doc, &args(wear)).unwrap();
    assert_eq!(out.material["surfaceGraph"]["nodes"].as_array().unwrap().len(), 5);
    assert!(out.notes.iter().any(|n| n.contains("wearAmount")), "{:?}", out.notes);
    let m = &out.material;
    assert_eq!((&m["wearAmount"], &m["wearColor"], &m["dirtAmount"]), (&json!(1), &json!("#8f959b"), &json!(0.3)));
    assert!(m.get("wearWidth").is_none(), "a value at its default is left out");
    let e = set(&mut doc, &args(json!({"name": "B", "surfaceGraph": graph("height")}))).unwrap_err().0;
    assert!(e.contains("height"), "{e}");
}

fn pictured(params: Value, links: Value) -> Result<(), String> {
    let graph = json!({"nodes": [
        {"id": "pic", "type": "picture", "params": params},
        {"id": "b", "type": "bump", "in": {"height": "pic:value"}},
        {"id": "m", "type": "principled", "in": links},
        {"id": "o", "type": "output", "in": {"surface": "m"}}
    ], "output": "o"});
    let got = set(&mut new_document(), &args(json!({"name": "Brick", "surfaceGraph": graph})));
    got.map(|_| ()).map_err(|e| e.to_string())
}

#[test]
fn a_wire_names_an_output_of_a_picture() {
    let hash = "0123456789abcdef0123456789abcdef";
    pictured(json!({"image": hash}), json!({"baseColor": "pic", "roughness": "pic:alpha", "normal": "b"})).unwrap();
    pictured(json!({"image": hash, "use": "asNormal"}), json!({"normal": "pic:normal"})).unwrap();
    // As the app's add menu makes one, before a file is chosen.
    pictured(json!({}), json!({"baseColor": "pic"})).unwrap();
    for (params, links, word) in [
        (json!({"image": hash}), json!({"normal": "pic:normal"}), "does not give"),
        (json!({"image": hash}), json!({"roughness": "pic"}), "takes a number"),
        (json!({"image": hash}), json!({"roughness": "gone:alpha"}), "not a node"),
        (json!({"image": hash, "projection": "cube"}), json!({}), "box, flat"),
        (json!({"image": 7}), json!({"baseColor": "pic"}), "path"),
    ] {
        let why = pictured(params, links).unwrap_err();
        assert!(why.contains(word), "{word}: {why}");
    }
}

#[test]
fn the_vector_nodes_and_the_switch_take_what_the_app_wires() {
    let made = |nodes: Value, input: &str, from: &str| {
        let mut all = nodes.as_array().unwrap().clone();
        all.push(json!({"id": "b", "type": "bump"}));
        all.push(json!({"id": "m", "type": "principled", "in": {input: from}}));
        all.push(json!({"id": "o", "type": "output", "in": {"surface": "m"}}));
        let graph = json!({"nodes": all, "output": "o"});
        let got = set(&mut new_document(), &args(json!({"name": "Bent", "surfaceGraph": graph})));
        got.map(|_| ()).map_err(|e| e.to_string())
    };
    let place = json!({"id": "p", "type": "position"});
    let bent = json!([
        place,
        {"id": "n", "type": "noise", "in": {"position": "p:body"}},
        {"id": "s", "type": "vectormath", "params": {"op": "scale", "t": 5}, "in": {"a": "n"}},
        {"id": "a", "type": "vectormath", "in": {"a": "p", "b": "s"}},
        {"id": "t", "type": "mapping", "in": {"position": "a"}, "params": {"turnZ": 1}},
        {"id": "w", "type": "wave", "in": {"position": "t"}},
        {"id": "l", "type": "split", "in": {"vector": "a"}},
        {"id": "c", "type": "combine", "in": {"x": "w", "y": "l:z"}},
        {"id": "x", "type": "switch", "in": {"pick": "w", "i1": "c:color"},
         "params": {"kind": "asColor", "count": 2, "i2Color": "#ff0000"}}
    ]);
    made(bent, "baseColor", "x").unwrap();
    made(json!([{"id": "d", "type": "direction"}]), "normal", "d:view").unwrap();
    for (nodes, input, from, word) in [
        (json!([place]), "baseColor", "p:nowhere", "does not give"),
        (json!([{"id": "w", "type": "wave", "in": {"position": "b"}}]), "roughness", "w", "takes a vector"),
        (json!([{"id": "v", "type": "vectormath", "params": {"op": "divide"}}]), "baseColor", "v", "takes op as"),
        (json!([{"id": "s", "type": "switch", "in": {"i7": "b"}}]), "roughness", "s", "no input i7"),
        (json!([{"id": "s", "type": "switch", "in": {"i1": "b"}}]), "roughness", "s", "takes a"),
    ] {
        let why = made(nodes, input, from).unwrap_err();
        assert!(why.contains(word), "{word}: {why}");
    }
}

fn mixed_of(id: &str, a: &str, b: &str) -> serde_json::Map<String, Value> {
    let library = |id: &str, m: &str| json!({"id": id, "type": "librarymaterial", "params": {"material": m}});
    let graph = json!({"nodes": [
        library("la", a),
        library("lb", b),
        {"id": "n", "type": "noise"},
        {"id": "x", "type": "mixmaterials", "in": {"a": "la", "b": "lb", "t": "n"}},
        {"id": "o", "type": "output", "in": {"surface": "x"}}
    ], "output": "o"});
    args(json!({"id": id, "name": id, "surfaceGraph": graph}))
}

#[test]
fn a_mix_brings_in_materials_of_the_document_but_never_itself() {
    let mut doc = new_document();
    set(&mut doc, &mixed_of("m-worn", "steel", "rubber")).unwrap();
    set(&mut doc, &mixed_of("m-outer", "m-worn", "gold")).unwrap();
    for (id, a, word) in [
        ("m-worn", "m-worn", "itself"),
        ("m-worn", "m-outer", "itself"),
        ("m-new", "m-nowhere", "not in this document"),
        ("m-new", "", "needs material"),
    ] {
        let before = doc.clone();
        let why = set(&mut doc, &mixed_of(id, a, "steel")).unwrap_err().0;
        assert!(why.contains(word), "{why}");
        assert_eq!(doc, before);
    }
    let bad = json!({"nodes": [
        {"id": "n", "type": "noise"},
        {"id": "x", "type": "mixmaterials", "in": {"a": "n"}},
        {"id": "o", "type": "output", "in": {"surface": "x"}}
    ], "output": "o"});
    let why = set(&mut doc, &args(json!({"name": "A", "surfaceGraph": bad}))).unwrap_err().0;
    assert!(why.contains("takes a shader"), "{why}");
}

#[test]
fn a_removed_material_stays_as_the_last_look_where_it_was_brought_in() {
    let mut doc = new_document();
    set(&mut doc, &mixed_of("m-worn", "steel", "rubber")).unwrap();
    set(&mut doc, &mixed_of("m-outer", "m-worn", "gold")).unwrap();
    remove(&mut doc, &["m-worn".into(), "steel".into()]).unwrap();
    let outer = find(&doc, "m-outer");
    let kept = &outer["surfaceGraph"]["nodes"][0]["params"]["last"];
    assert_eq!((&kept["id"], &kept["color"]), (&json!("m-worn"), &json!("#9aa7b4")));
    let inner = &kept["surfaceGraph"]["nodes"];
    assert_eq!(inner[0]["params"]["last"]["id"], "steel");
    assert_eq!(inner[1]["params"].get("last"), None, "rubber is still there");
    assert_eq!(outer["surfaceGraph"]["nodes"][1]["params"].get("last"), None);
    set(&mut doc, &args(json!({"id": "m-outer", "roughness": 0.2}))).unwrap();
}

#[test]
fn the_maths_and_color_nodes_take_their_wires_choices_and_points() {
    let made = |node: Value| {
        let number = matches!(node["type"].as_str(), Some("math" | "remap"));
        let into = if number { "roughness" } else { "baseColor" };
        let graph = json!({"nodes": [
            {"id": "n", "type": "noise"},
            node,
            {"id": "m", "type": "principled", "in": {into: "v"}},
            {"id": "o", "type": "output", "in": {"surface": "m"}}
        ], "output": "o"});
        let got = set(&mut new_document(), &args(json!({"name": "Toned", "surfaceGraph": graph})));
        got.map(|_| ()).map_err(|e| e.to_string())
    };
    for good in [
        json!({"id": "v", "type": "math", "in": {"a": "n", "soft": "n"}, "params": {"op": "smoothmin", "clamp": "clamped"}}),
        json!({"id": "v", "type": "remap", "in": {"value": "n", "toMax": "n"}, "params": {"kind": "stepped"}}),
        json!({"id": "v", "type": "blend", "in": {"a": "n", "b": "n", "t": "n"}, "params": {"mode": "softlight"}}),
        json!({"id": "v", "type": "huesat", "in": {"color": "n", "hue": "n"}}),
        json!({"id": "v", "type": "curve", "in": {"color": "n"}, "params": {"points": "0:0.1;0.35:0.8;1:0.9"}}),
    ] {
        made(good.clone()).unwrap_or_else(|e| panic!("{good}: {e}"));
    }
    for (bad, word) in [
        (json!({"id": "v", "type": "math", "params": {"op": "exp"}}), "takes op as"),
        (json!({"id": "v", "type": "math", "params": {"clamp": "yes"}}), "takes clamp as"),
        (json!({"id": "v", "type": "remap", "params": {"kind": "cubic"}}), "takes kind as"),
        (json!({"id": "v", "type": "blend", "params": {"mode": "burn"}}), "takes mode as"),
        (json!({"id": "v", "type": "invert", "in": {"fac": "n"}}), "no input fac"),
        (json!({"id": "v", "type": "curve", "params": {"points": "0:0"}}), "needs points"),
        (json!({"id": "v", "type": "curve", "params": {"points": "0:0;1:2"}}), "needs points"),
        (json!({"id": "v", "type": "curve", "params": {"points": [[0, 0], [1, 1]]}}), "needs points"),
    ] {
        let why = made(bad.clone()).unwrap_err();
        assert!(why.contains(word), "{bad}: {why}");
    }
}

#[test]
fn the_pattern_nodes_take_a_place_and_give_a_number_beside_their_color() {
    let made = |node: Value, input: &str, output: &str| {
        let graph = json!({"nodes": [
            {"id": "n", "type": "noise"},
            {"id": "at", "type": "position"},
            {"id": "b", "type": "bump", "in": {"height": if input == "height" { output } else { "n" }}},
            node,
            {"id": "m", "type": "principled", "in": {if input == "height" { "roughness" } else { input }: if input == "height" { "n" } else { output }}},
            {"id": "o", "type": "output", "in": {"surface": "m"}}
        ], "output": "o"});
        let got = set(&mut new_document(), &args(json!({"name": "Laid", "surfaceGraph": graph})));
        got.map(|_| ()).map_err(|e| e.to_string())
    };
    let kinds = [
        "brick",
        "tiles",
        "checker",
        "dots",
        "fade",
        "wood",
        "solidwood",
        "strands",
        "marble",
        "whitenoise",
        "flakes",
        "weave",
        "chips",
    ];
    for kind in kinds {
        let node = json!({"id": "v", "type": kind, "in": {"position": "at:body"}});
        let color = matches!(kind, "brick" | "tiles" | "checker" | "wood" | "solidwood" | "marble" | "weave" | "chips");
        made(node, if color { "baseColor" } else { "roughness" }, "v").unwrap_or_else(|e| panic!("{kind}: {e}"));
    }
    for (kind, output, input) in [
        ("brick", "random", "roughness"),
        ("tiles", "joint", "metallic"),
        ("tiles", "value", "height"),
        ("checker", "value", "roughness"),
        ("dots", "random", "roughness"),
        ("voronoi", "random", "roughness"),
        ("wood", "value", "height"),
        ("solidwood", "height", "height"),
        ("solidwood", "turn", "anisotropyRotation"),
        ("strands", "joint", "roughness"),
        ("marble", "value", "roughness"),
        ("whitenoise", "color", "baseColor"),
        ("flakes", "normal", "normal"),
        ("flakes", "unseen", "roughness"),
        ("weave", "turn", "anisotropyRotation"),
        ("weave", "warp", "metallic"),
        ("weave", "normal", "normal"),
        ("chips", "cover", "metallic"),
        ("chips", "value", "height"),
        ("bodyrandom", "size", "baseColor"),
        ("position", "window", "baseColor"),
        ("direction", "reflection", "baseColor"),
        ("camera", "depth", "roughness"),
        ("camera", "direction", "baseColor"),
        ("near", "distance", "roughness"),
        ("near", "toward", "baseColor"),
    ] {
        made(json!({"id": "v", "type": kind}), input, &format!("v:{output}")).unwrap_or_else(|e| panic!("{kind}: {e}"));
    }
    made(json!({"id": "v", "type": "bodyrandom"}), "roughness", "v").unwrap();
    made(json!({"id": "v", "type": "camera"}), "roughness", "v").unwrap();
    made(json!({"id": "v", "type": "near", "params": {"reach": 5}}), "roughness", "v").unwrap();
    made(json!({"id": "v", "type": "projection", "params": {"projection": "fromView"}}), "baseColor", "v").unwrap();
    for (bad, input, output, word) in [
        (json!({"id": "v", "type": "tiles", "params": {"shape": "octagon"}}), "baseColor", "v", "takes shape as"),
        (json!({"id": "v", "type": "wood", "params": {"axis": "alongW"}}), "baseColor", "v", "takes axis as"),
        (json!({"id": "v", "type": "weave", "params": {"weave": "knit"}}), "baseColor", "v", "takes weave as"),
        (json!({"id": "v", "type": "chips"}), "roughness", "v:warp", "does not give"),
        (json!({"id": "v", "type": "bodyrandom", "in": {"position": "at"}}), "roughness", "v", "no input position"),
        (json!({"id": "v", "type": "wood"}), "roughness", "v:joint", "does not give"),
        (json!({"id": "v", "type": "solidwood"}), "roughness", "v:joint", "does not give"),
        (json!({"id": "v", "type": "strands", "params": {"stack": "across"}}), "roughness", "v", "takes stack as"),
        (json!({"id": "v", "type": "camera"}), "roughness", "v:window", "does not give"),
        (
            json!({"id": "v", "type": "projection", "params": {"projection": "camera"}}),
            "baseColor",
            "v",
            "takes projection as",
        ),
        (json!({"id": "v", "type": "tiles", "in": {"position": "b"}}), "baseColor", "v", "takes a vector"),
    ] {
        let why = made(bad.clone(), input, output).unwrap_err();
        assert!(why.contains(word), "{bad}: {why}");
    }
}

#[test]
fn layers_nest_and_take_surfaces_only() {
    let made = |cover: Value, top: &str| {
        let graph = json!({"nodes": [
            {"id": "f", "type": "flakes"},
            {"id": "c", "type": "rgb"},
            {"id": "m", "type": "principled", "in": {"normal": "f:normal", "coatRoughness": "f", "coatThickness": "f"}},
            {"id": "s", "type": "surface", "params": {"metallic": 1}, "in": {"baseColor": "c"}},
            {"id": "u", "type": "surface"},
            {"id": "in", "type": "layer", "in": {"top": "s", "base": "u", "cover": "f"}, "params": {"depth": 0.05}},
            {"id": "l", "type": "layer", "in": {"top": top, "base": "in", "cover": cover}},
            {"id": "o", "type": "output", "in": {"surface": "l"}}
        ], "output": "o"});
        let got = set(&mut new_document(), &args(json!({"name": "Paint", "surfaceGraph": graph})));
        got.map(|_| ()).map_err(|e| e.to_string())
    };
    made(json!("f"), "m").unwrap();
    let why = made(json!("f"), "c").unwrap_err();
    assert!(why.contains("takes a shader"), "{why}");
    let why = made(json!("c"), "m").unwrap_err();
    assert!(why.contains("takes a number"), "{why}");
}

#[test]
fn a_script_node_is_wired_by_the_names_in_its_script() {
    const CODE: &str = "shader S(float width = 1, int on = 1 [[ string widget = \"checkBox\" ]], color tint = 1,
        point at = 0, output color c = 0, output float h = 0, output vector way = 0) { c = tint * width; h = P[0]; }";
    let made = |node: Value, input: &str, from: &str| {
        let graph = json!({"nodes": [
            {"id": "n", "type": "noise"},
            {"id": "c", "type": "rgb"},
            {"id": "at", "type": "position"},
            node,
            {"id": "m", "type": "principled", "in": {input: from}},
            {"id": "o", "type": "output", "in": {"surface": "m"}}
        ], "output": "o"});
        let got = set(&mut new_document(), &args(json!({"name": "Written", "surfaceGraph": graph})));
        got.map(|s| s.notes.join(" ")).map_err(|e| e.to_string())
    };
    let node = |params: Value, wires: Value| {
        let mut p = params;
        p["code"] = json!(CODE);
        json!({"id": "s", "type": "script", "params": p, "in": wires})
    };
    let bare = json!({"id": "s", "type": "script"});
    assert_eq!(made(bare.clone(), "baseColor", "s").unwrap(), "");
    assert_eq!(made(bare, "roughness", "s:value").unwrap(), "");
    let set_all = json!({"width": 2, "on": 0, "tintColor": "#a51321", "unit": 5});
    let wired = json!({"width": "n", "tint": "c", "at": "at:body"});
    assert_eq!(made(node(set_all, wired), "baseColor", "s:c").unwrap(), "");
    made(node(json!({}), json!({})), "roughness", "s:h").unwrap();
    made(node(json!({}), json!({})), "normal", "s:way").unwrap();
    let note = made(node(json!({"wide": 2}), json!({})), "baseColor", "s").unwrap();
    assert!(note.contains("no wide to set") && note.contains("width, on, tintColor"), "{note}");
    let rounds = |n: i32, wires: Value| {
        let code = "shader S(int n = 2, output color c = 0) { for (int i = 0; i < n; i++) c += 0.1 * P[0]; }";
        json!({"id": "s", "type": "script", "params": {"code": code, "n": n}, "in": wires})
    };
    assert_eq!(made(rounds(4, json!({})), "baseColor", "s").unwrap(), "");
    let note = made(rounds(4, json!({"n": "n"})), "baseColor", "s").unwrap();
    assert!(note.contains("The script of s is not drawn as it is wired, line 1"), "{note}");
    for (params, wires, from, word) in [
        (json!({"width": "wide"}), json!({}), "s", "takes width as a number"),
        (json!({"tintColor": 3.5}), json!({}), "s", "needs tintColor as a color"),
        (json!({"unit": 0}), json!({}), "s", "takes unit as"),
        (json!({}), json!({"wide": "n"}), "s", "no input wide"),
        (json!({}), json!({"on": "n"}), "s", "no input on"),
        (json!({}), json!({"at": "s"}), "s", "loop"),
        (json!({}), json!({}), "s:d", "does not give"),
    ] {
        let why = made(node(params, wires), "baseColor", from).unwrap_err();
        assert!(why.contains(word), "{word}: {why}");
    }
    let bad = json!({"id": "s", "type": "script", "params": {"code": "shader S(output color c = 0)\n{ c = no; }"}});
    let why = made(bad, "baseColor", "s").unwrap_err();
    assert!(why.contains("line 2: no is not declared"), "{why}");
}

#[test]
fn a_displacement_goes_into_the_material_alone() {
    let made = |nodes: Value| {
        let mut list = nodes.as_array().unwrap().clone();
        list.push(json!({"id": "n", "type": "noise"}));
        list.push(json!({"id": "c", "type": "rgb"}));
        list.push(json!({"id": "at", "type": "position"}));
        list.push(json!({"id": "o", "type": "output", "in": {"surface": "m"}}));
        let graph = json!({"nodes": list, "output": "o"});
        let got = set(&mut new_document(), &args(json!({"name": "Raised", "surfaceGraph": graph})));
        got.map(|_| ()).map_err(|e| e.to_string())
    };
    let moved = |from: &str| json!({"id": "m", "type": "principled", "in": {"displacement": from}});
    let node =
        json!({"id": "d", "type": "displacement", "in": {"height": "n", "middle": "n"}, "params": {"strength": 2}});
    made(json!([node, moved("d")])).unwrap();
    made(json!([moved("n")])).unwrap();
    made(json!([moved("c")])).unwrap();
    made(json!([node, {"id": "r", "type": "reroute", "in": {"in": "d"}}, moved("r")])).unwrap();
    made(json!([{"id": "r", "type": "reroute", "params": {"carries": "asHeight"}}, moved("r")])).unwrap();
    for (bad, word) in [
        (json!([node, {"id": "m", "type": "principled", "in": {"normal": "d"}}]), "takes a normal"),
        (json!([node, {"id": "m", "type": "principled", "in": {"roughness": "d"}}]), "takes a number"),
        (json!([moved("at")]), "takes a displacement"),
        (json!([{"id": "d", "type": "displacement", "in": {"scale": "n"}}, moved("d")]), "no input scale"),
    ] {
        let why = made(bad.clone()).unwrap_err();
        assert!(why.contains(word), "{bad}: {why}");
    }
}

#[test]
fn a_reroute_passes_any_wire_on_and_the_editors_groups_and_names_are_kept() {
    let graph = |nodes: Value, frames: Value| {
        let mut list = nodes.as_array().unwrap().clone();
        list.push(json!({"id": "out", "type": "output", "in": {"surface": "r"}}));
        list.push(json!({"id": "r", "type": "reroute", "in": {"in": "m"}}));
        args(json!({"id": "steel", "surfaceGraph": {"nodes": list, "output": "out", "frames": frames}}))
    };
    let nodes = json!([
        {"id": "m", "type": "principled", "in": {"baseColor": "b", "roughness": "b"}},
        {"id": "a", "type": "reroute", "in": {"in": "n"}, "label": "  Grain\n"},
        {"id": "b", "type": "reroute", "in": {"in": "a"}, "params": {"wires": "asName"}},
        {"id": "n", "type": "position"}]);
    let frames = json!([
        {"id": "f", "name": "Pattern", "nodes": ["n", "a", "m", "gone"], "folded": true},
        {"id": "f", "nodes": ["a", "b"]}, {"nodes": ["n"]}, 4]);
    let mut doc = new_document();
    set(&mut doc, &graph(nodes, frames)).unwrap();
    let kept = &find(&doc, "steel")["surfaceGraph"];
    let want = json!([
        {"id": "f", "name": "Pattern", "nodes": ["n", "a"], "folded": true}, {"id": "frame1", "nodes": ["b"]}]);
    assert_eq!(kept["frames"], want);
    let named: Vec<&Value> = kept["nodes"].as_array().unwrap().iter().filter(|n| n["label"] == "Grain").collect();
    assert_eq!(named.len(), 1);

    let refused = [
        (json!([{"id": "m", "type": "noise"}]), "takes a shader"),
        (json!([{"id": "m", "type": "reroute", "params": {"carries": "asShade"}}]), "takes carries as"),
        (json!([{"id": "m", "type": "reroute", "in": {"in": "r"}}]), "loop"),
    ];
    for (nodes, why) in refused {
        let e = set(&mut doc, &graph(nodes, json!([]))).unwrap_err().to_string();
        assert!(e.contains(why), "{e} for {why}");
    }
    let bare = json!([{"id": "m", "type": "principled"}]);
    set(&mut doc, &graph(bare, json!([]))).unwrap();
    assert!(find(&doc, "steel")["surfaceGraph"].get("frames").is_none());
}
