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

/// The top is slanted, so nothing faces straight up any more and the shell would come out sealed.
#[test]
fn a_shell_whose_opening_is_gone_is_refused() {
    let build = |dir: [f64; 3]| {
        let line = |a: [f64; 2], b: [f64; 2]| json!({"type": "line", "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]});
        let raw = json!({"parameters": {}, "features": [
            {"id": "sk", "type": "sketch", "plane": "XZ", "entities": [
                line([0.0, 0.0], [30.0, 0.0]), line([30.0, 0.0], [30.0, 20.0]),
                line([30.0, 20.0], [0.0, 12.0]), line([0.0, 12.0], [0.0, 0.0])]},
            {"id": "ex", "type": "extrude", "sketch": "sk", "distance": 24, "operation": "new"},
            {"id": "sh", "type": "shell", "thickness": 2, "faces": [{"kind": "face", "by": "normal", "dir": dir}]},
        ]});
        let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
        builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
    };
    let r = build([0.0, 0.0, 1.0]);
    let said: Vec<_> = r.errors.iter().map(|e| (e.feature_id.as_deref(), e.message.as_str())).collect();
    assert!(said.len() == 1 && said[0].0 == Some("sh") && said[0].1.contains("not found"), "{said:?}");
    let whole = 30.0 * 16.0 * 24.0;
    assert!((kernel::volume_precise(&r.bodies[0].shape).abs() - whole).abs() < 1e-3);
    let r = build([1.0, 0.0, 0.0]);
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    assert!(kernel::volume_precise(&r.bodies[0].shape).abs() < 0.5 * whole);
}
