//! A build stopped half way leaves the features it finished to the next one, and nothing a cancel cut short.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{Cancelled, Rebuild, Watch};
use fundacad_geom::cache::RebuildCache;
use fundacad_geom::cancel;
use fundacad_geom::kernel::{self, BoolKind};
use fundacad_isolated_test::isolated_test as test;
use fundacad_protocol::CancelToken;
use serde_json::{json, Value};

/// Cancels as feature `at` starts.
struct StopAt(usize, CancelToken);

impl Watch for StopAt {
    fn feature_started(&self, index: usize) {
        if index == self.0 {
            self.1.cancel();
        }
    }
    fn cancelled(&self) -> bool {
        self.1.is_cancelled()
    }
    fn cancel_token(&self) -> Option<CancelToken> {
        Some(self.1.clone())
    }
}

fn doc(radius: f64) -> Value {
    json!({"features": [
        {"id": "f1", "type": "box", "length": 37, "width": 23, "height": 9, "operation": "new"},
        {"id": "f2", "type": "move", "x": 41, "y": 13, "z": 5, "rx": 20, "ry": 35},
        {"id": "f3", "type": "sphere", "radius": radius, "operation": "new"},
        {"id": "f4", "type": "move", "bodies": ["body2"], "x": 44, "y": 12, "z": 9},
        {"id": "f5", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body2"]},
    ]})
}

fn rebuild(cache: &mut RebuildCache, raw: &Value, stop: usize) -> Result<Rebuild, Cancelled> {
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    cache.rebuild(&doc, raw, &StopAt(stop, CancelToken::default()))
}

fn measured(r: &Rebuild) -> Vec<(String, f64, [f64; 6])> {
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    r.bodies.iter().map(|b| (b.id.clone(), b.shape.volume(), kernel::bbox(&b.shape).unwrap())).collect()
}

#[test]
fn a_build_goes_on_from_what_a_cancelled_one_finished() {
    let raw = doc(6.25);
    let cold = measured(&rebuild(&mut RebuildCache::new(None), &raw, 9).expect("not cancelled"));
    assert_eq!(cold.len(), 1);

    let mut cache = RebuildCache::new(None);
    rebuild(&mut cache, &doc(4.0), 9).expect("not cancelled");
    assert!(rebuild(&mut cache, &raw, 4).is_err());
    assert_eq!(cache.stats.replayed, [2, 3], "the sphere differs, the subtract was stopped");
    assert!(rebuild(&mut cache, &raw, 4).is_err(), "one that finished nothing takes nothing away");
    for replayed in [&[4][..], &[]] {
        let r = rebuild(&mut cache, &raw, 9).expect("not cancelled");
        assert_eq!((&cache.stats.replayed[..], measured(&r)), (replayed, cold.clone()));
    }
}

#[test]
fn a_kernel_call_asked_to_stop_gives_no_result_and_the_next_one_is_whole() {
    let body = kernel::make_box(37.0, 23.0, 9.0).unwrap();
    let tool = kernel::translated(&kernel::make_sphere(6.0).unwrap(), [31.0, 5.0, 8.0]).unwrap();
    let whole = kernel::serial_bool(&body, &[&tool], BoolKind::Cut).unwrap().volume();
    let token = CancelToken::default();
    {
        let _guard = cancel::install(Some(token.clone()));
        assert_eq!(kernel::serial_bool(&body, &[&tool], BoolKind::Cut).unwrap().volume(), whole);
        token.cancel();
        assert!(kernel::serial_bool(&body, &[&tool], BoolKind::Cut).is_err());
    }
    assert_eq!(kernel::serial_bool(&body, &[&tool], BoolKind::Cut).unwrap().volume(), whole);
}
