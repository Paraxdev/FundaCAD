//! A wall with no room for a hollow leaves the body whole, which the build says.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use serde_json::json;

#[test]
fn a_wall_that_leaves_no_hollow_is_noted() {
    for (wall, volume, noted) in [(9.0, 30.0 * 24.0 * 20.0 - 12.0 * 6.0 * 11.0, false), (40.0, 14400.0, true)] {
        let raw = json!({"parameters": {}, "features": [
            {"id": "bx", "type": "box", "length": 30, "width": 24, "height": 20},
            {"id": "mv", "type": "move", "bodies": ["body1"], "dx": 6.5, "dy": -31.0, "dz": 4.0},
            {"id": "sh", "type": "shell", "thickness": wall,
             "faces": [{"kind": "face", "by": "nearest", "point": [6.5, -31.0, 14.0], "body": "body1"}]},
        ]});
        let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
        let r = builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled");
        assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
        let got = kernel::volume_precise(&r.bodies[0].shape);
        assert!((got - volume).abs() < 1e-3, "a wall of {wall} leaves {got} mm3");
        let said = r.diagnostics.iter().any(|d| d["feature_id"] == "sh" && d["kind"] == "shell");
        assert_eq!(said, noted, "a wall of {wall}: {:?}", r.diagnostics);
    }
}
