//! A section normal to a slanted path. The section, path, and pick all use world millimeters.
use std::f64::consts::PI;

use fundacad_core::{schema::Feature, CadDocument};
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use serde_json::json;

fn sweep(point: Option<[f64; 3]>, length: f64) -> Rebuild {
    let mut feature = json!({"id":"sw","type":"sweep","profile":"section","path":"path","operation":"new"});
    if let Some(p) = point {
        feature["region"] = json!(p);
    }
    let raw = json!({"version":6,"parameters":{},"features":[
        {"id":"section","type":"sketch","plane":{"origin":[13,-7,4],"normal":[0,-0.6,0.8],"xdir":[1,0,0]},
         "entities":[{"id":"outer","type":"circle","radius":5},{"id":"inner","type":"circle","radius":2}]},
        {"id":"path","type":"sketch","plane":{"origin":[13,-7,4],"normal":[0,-0.8,-0.6],"xdir":[1,0,0]},
         "entities":[{"id":"line","type":"line","x1":0,"y1":0,"x2":0,"y2":length}]},
        feature
    ]});
    let doc: CadDocument = serde_json::from_value(raw).unwrap();
    assert!(matches!(doc.feature("sw"), Some(Feature::Sweep(_))));
    let saved = serde_json::to_value(&doc).unwrap();
    assert_eq!(saved["features"][2], feature);
    let reopened: CadDocument = serde_json::from_value(saved.clone()).unwrap();
    builder::rebuild(&reopened, &saved, &NoWatch).expect("not cancelled")
}

#[test]
fn sweep_preserves_the_disk_ring_or_legacy_whole_sketch_after_reopening() {
    for (point, area) in [(Some([13.5, -7.0, 4.0]), 4.0), (Some([16.5, -7.0, 4.0]), 21.0), (None, 25.0)] {
        for length in [12.5, 23.75] {
            let r = sweep(point, length);
            assert!(r.errors.is_empty(), "{:?}", r.errors);
            let volume: f64 = r.bodies.iter().map(|b| kernel::volume_precise(&b.shape)).sum();
            let expected = area * PI * length;
            assert!((volume - expected).abs() < 1e-4, "{point:?} got {volume}, expected {expected}");
            if point.is_some() {
                assert_eq!(r.bodies.len(), 1);
                assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Solid), 1);
            }
        }
    }
}

#[test]
fn sweep_tolerates_rounded_world_points_but_refuses_a_missing_area() {
    let r = sweep(Some([16.5, -7.00004, 4.00003]), 12.5);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.bodies.len(), 1);
    assert!((kernel::volume_precise(&r.bodies[0].shape) - 21.0 * PI * 12.5).abs() < 1e-4);
    for p in [[22.0, -7.0, 4.0], [16.5, -7.0, 5.0]] {
        let r = sweep(Some(p), 12.5);
        assert!(r.bodies.is_empty());
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].feature_id.as_deref(), Some("sw"));
        assert!(r.errors[0].message.contains("selected sweep area"), "{:?}", r.errors);
    }
}
