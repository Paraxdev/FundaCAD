//! The order of a Move's three turns, which saved documents depend on.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use serde_json::json;

#[test]
fn a_move_turns_about_z_first_then_y_then_x() {
    let doc = json!({ "parameters": {}, "features": [
        { "id": "b", "type": "box", "length": 1, "width": 1, "height": 1 },
        { "id": "up", "type": "move", "dz": 10 },
        { "id": "turn", "type": "move", "ry": 90, "rz": 90 },
    ]});
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("document parses");
    let r = builder::rebuild(&typed, &doc, &NoWatch).expect("not cancelled");
    assert!(r.errors.is_empty());
    let b = kernel::bbox(&r.bodies[0].shape).expect("body has a box");
    let mid = [(b[0] + b[3]) / 2.0, (b[1] + b[4]) / 2.0, (b[2] + b[5]) / 2.0];
    assert!((mid[0] - 10.0).abs() < 1e-3 && mid[1].abs() < 1e-3 && mid[2].abs() < 1e-3, "{mid:?}");
}
