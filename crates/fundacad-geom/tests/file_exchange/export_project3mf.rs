//! The `3mf-project` export end to end: a document's bodies as one object each, with the palette and body colours
//! of the request.

use std::io::Read;

use fundacad_isolated_test::isolated_test as test;

use fundacad_geom::builder::NoWatch;
use fundacad_protocol::JobResult;
use serde_json::{json, Map, Value};

fn entry(path: &std::path::Path, name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

#[test]
fn two_bodies_export_as_two_coloured_objects() {
    let doc = json!({
        "parameters": {},
        "features": [
            {"id": "f1", "type": "box", "length": 30, "width": 20, "height": 4, "name": "Plate"},
            {"id": "f2", "type": "box", "length": 5, "width": 5, "height": 5, "name": "Peg", "operation": "new"}
        ],
        "bodyIds": {"f1:0": "body1", "f2:0": "body2"},
        "bodyNames": {"body2": "Peg & co"}
    });
    let dir = std::env::temp_dir().join(format!("fundacad-export-project-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("p.3mf");
    let mut req: Map<String, Value> = json!({
        "format": "3mf-project",
        "path": path.to_string_lossy(),
        "palette": [{"name": "Red", "color": "#ff0000"}, {"name": "Blue", "color": "#0000ff", "material": "PETG"}],
        "bodyColors": {"body2": 1},
        "settings": {"printer_model": "Other", "nozzle_diameter": ["0.4"]},
        "mesh": {"unit": "in"}
    })
    .as_object()
    .unwrap()
    .clone();
    req.insert("document".into(), doc);
    match fundacad_geom::export::export_result(&req, &NoWatch) {
        JobResult::Json(m) => assert!(m.get("error").is_none(), "{m:?}"),
        _ => panic!("export did not answer with JSON"),
    }
    let model = entry(&path, "3D/3dmodel.model");
    assert_eq!(model.matches("<object id=").count(), 2);
    assert!(model.contains("<object id=\"2\" type=\"model\" name=\"Plate\" pid=\"1\" pindex=\"0\">"), "{model:.400}");
    assert!(model.contains("<object id=\"3\" type=\"model\" name=\"Peg &amp; co\" pid=\"1\" pindex=\"1\">"));
    assert!(model.contains("unit=\"millimeter\"") && model.contains("displaycolor=\"#0000FFFF\""));
    assert_eq!(model.matches("<item objectid=").count(), 2);
    let cfg = entry(&path, "Metadata/model_settings.config");
    assert!(cfg.contains("<metadata key=\"name\" value=\"Plate\"/>\n    <metadata key=\"extruder\" value=\"1\"/>"));
    assert!(
        cfg.contains("<metadata key=\"name\" value=\"Peg &amp; co\"/>\n    <metadata key=\"extruder\" value=\"2\"/>")
    );
    let proj: Value = serde_json::from_str(&entry(&path, "Metadata/project_settings.config")).unwrap();
    assert_eq!(proj["filament_colour"], json!(["#FF0000", "#0000FF"]));
    assert_eq!(proj["filament_type"], json!(["PLA", "PETG"]));
    assert_eq!(proj["printer_model"], "Other");
    assert_eq!(proj["printer_variant"], "0.4");
    assert_eq!(proj["nozzle_diameter"], json!(["0.4"]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn step_and_glb_carry_the_names_the_bodies_were_given() {
    let doc = json!({
        "parameters": {},
        "features": [
            {"id": "f1", "type": "box", "length": 30, "width": 20, "height": 4, "name": "Plate"},
            {"id": "f2", "type": "box", "length": 5, "width": 5, "height": 5, "name": "Peg", "operation": "new"}
        ],
        "bodyIds": {"f1:0": "body1", "f2:0": "body2"},
        "bodyNames": {"body2": "Lid"}
    });
    let dir = std::env::temp_dir().join(format!("fundacad-export-names-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let export = |file: &str, format: &str, more: Value| {
        let path = dir.join(file);
        let mut req = more.as_object().unwrap().clone();
        req.insert("format".into(), json!(format));
        req.insert("path".into(), json!(path.to_string_lossy()));
        req.insert("document".into(), doc.clone());
        match fundacad_geom::export::export_result(&req, &NoWatch) {
            JobResult::Json(m) => assert!(m.get("error").is_none(), "{m:?}"),
            _ => panic!("export did not answer with JSON"),
        }
        path
    };
    let names = |path: &std::path::Path| -> Vec<String> {
        let back = opencascade::xcaf::read_step_assembly(path).unwrap();
        back.nodes.into_iter().map(|n| n.name).collect()
    };
    assert_eq!(names(&export("all.step", "step", json!({}))), ["all", "Plate", "Lid"]);
    assert_eq!(names(&export("one.step", "step", json!({"body": "body2"}))), ["Lid"]);
    export("each.step", "step", json!({"separate": true}));
    assert_eq!(names(&dir.join("each").join("Lid.step")), ["Lid"]);
    let glb = std::fs::read(export("all.glb", "glb", json!({}))).unwrap();
    let text = String::from_utf8_lossy(&glb);
    assert!(text.contains("\"Lid\"") && text.contains("\"Plate\"") && !text.contains("\"Peg\""));
    let _ = std::fs::remove_dir_all(&dir);
}
