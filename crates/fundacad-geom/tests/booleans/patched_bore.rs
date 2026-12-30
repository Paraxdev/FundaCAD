//! A bore whose wall is two patches of one cylinder, as many imported parts have. The view offers it as one face, so
//! it hands Thicken and Delete Face both patches, one of them alone does half the work or none.

use base64::Engine;
use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::{faces::face_bands, kernel};
use fundacad_isolated_test::isolated_test as test;
use opencascade::primitives::Shape;
use serde_json::{json, Value};

fn plate() -> Shape {
    let rod = kernel::make_cylinder(5.0, 30.0).expect("rod");
    let half = kernel::translated(&kernel::make_box(40.0, 20.0, 40.0).expect("half"), [0.0, 10.0, 0.0]).expect("moved");
    let front = rod.intersect(&half).shape;
    let back = rod.subtract(&half).shape;
    kernel::make_box(40.0, 40.0, 10.0).expect("plate").subtract(&front).shape.subtract(&back).shape
}

fn brep(s: &Shape) -> String {
    let path = std::env::temp_dir().join(format!("fundacad-patched-{}.brep", std::process::id()));
    s.write_brep_text(&path).expect("written");
    let text = std::fs::read_to_string(&path).expect("read");
    let _ = std::fs::remove_file(&path);
    let from = text.find("CASCADE").expect("the header");
    base64::engine::general_purpose::STANDARD.encode(&text[from..])
}

fn after(data: &str, step: Value) -> f64 {
    let doc = json!({"parameters": {}, "features": [
        {"id": "imp", "type": "import", "name": "plate", "format": "step", "brep": data}, step]});
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("document parses");
    let r = builder::rebuild(&typed, &doc, &NoWatch).expect("not cancelled");
    r.bodies.iter().map(|b| kernel::volume(&b.shape)).sum()
}

#[test]
fn both_patches_of_a_bore_thicken_and_heal_as_one_wall() {
    let plate = plate();
    assert_eq!(face_bands(&plate).iter().map(Vec::len).collect::<Vec<_>>(), [2]);
    let data = brep(&plate);
    let at = |y: f64| json!({"kind": "face", "by": "nearest", "point": [0, y, 1], "body": "body1"});
    let both = json!([at(5.0), at(-5.0)]);
    let healed = after(&data, json!({"id": "f", "type": "deleteFace", "face": both, "body": "body1"}));
    assert!((healed - 16000.0).abs() < 1e-3, "{healed}");
    let thicken =
        json!({"id": "f", "type": "thicken", "faces": both, "thickness": 1, "operation": "join", "body": "body1"});
    let lined = after(&data, thicken);
    let want = 16000.0 - std::f64::consts::PI * 16.0 * 10.0;
    assert!((lined - want).abs() < 1e-2, "{lined} instead of {want}");
}
