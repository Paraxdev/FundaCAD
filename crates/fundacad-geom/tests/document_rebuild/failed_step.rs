//! A step that fails leaves every body as the steps above it made them.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use serde_json::json;

/// A cut through a plate and the block that stands on it. Its copy takes the rest of the block, which is refused.
#[test]
fn a_pattern_that_fails_on_its_second_body_leaves_the_first_alone() {
    let raw = json!({"parameters": {}, "features": [
        {"id": "plate", "type": "box", "length": 80, "width": 80, "height": 10},
        {"id": "block", "type": "box", "length": 10, "width": 10, "height": 10, "operation": "new"},
        {"id": "place", "type": "move", "bodies": ["body2"], "dx": -25, "dz": 12},
        {"id": "sk", "type": "sketch", "plane": {"origin": [0, 0, 20], "normal": [0, 0, 1], "xdir": [1, 0, 0]},
         "entities": [{"type": "rectangle", "width": 8, "height": 12, "x": -28, "y": 0, "angle": 0}]},
        {"id": "slot", "type": "extrude", "sketch": "sk", "distance": -30, "operation": "cut",
         "targets": ["body1", "body2"]},
        {"id": "row", "type": "patternLinear", "count": 2, "spacing": 8, "axis": "X", "features": ["slot"]},
    ]});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    let r = builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled");
    let said: Vec<_> = r.errors.iter().map(|e| (e.feature_id.as_deref(), e.message.as_str())).collect();
    assert_eq!(said, [(Some("row"), "Pattern: the copies would remove the whole body")]);
    let volumes: Vec<f64> = r.bodies.iter().map(|b| kernel::volume_precise(&b.shape).abs()).collect();
    let want = [64000.0 - 8.0 * 12.0 * 10.0, 1000.0 - 6.0 * 10.0 * 10.0];
    assert_eq!(volumes.len(), 2);
    assert!(volumes.iter().zip(want).all(|(v, w)| (v - w).abs() < 1e-3), "{volumes:?}, not {want:?}");
}
