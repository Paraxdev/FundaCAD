use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use fundacad_isolated_test::isolated_test as test;
use fundacad_protocol::JobResult;
use serde_json::{json, Map, Value};

use super::searching;
use crate::builder::{NoWatch, Watch};
use crate::cache::RebuildCache;
use crate::jobs::{blend_fit_result, rebuild_result_cached};

struct Draft;

impl Watch for Draft {
    fn draft(&self) -> bool {
        true
    }
}

/// Cancels at the second look, so the search has begun.
struct Stopped(Cell<u32>);

impl Watch for Stopped {
    fn cancelled(&self) -> bool {
        self.0.set(self.0.get() + 1);
        self.0.get() > 1
    }
}

/// A slanted L plate whose `kind` of `size` does not fit, and a box of width `w` after it.
fn doc(blend: &str, kind: &str, size: f64, w: f64) -> Value {
    let top = [(0.0, 0.0), (30.0, 0.0), (30.0, 10.0), (12.0, 10.0), (12.0, 24.0), (0.0, 24.0)];
    let turned: Vec<(f64, f64)> =
        top.iter().map(|&(x, y)| (7.0 + 0.8 * x - 0.6 * y, -3.0 + 0.6 * x + 0.8 * y)).collect();
    let lines: Vec<Value> = (0..turned.len())
        .map(|i| {
            let (a, b) = (turned[i], turned[(i + 1) % turned.len()]);
            json!({"type": "line", "id": format!("l{i}"), "x1": a.0, "y1": a.1, "x2": b.0, "y2": b.1})
        })
        .collect();
    let field = if kind == "fillet" { "radius" } else { "distance" };
    let mut raw = json!({"parameters": {}, "features": [
        {"id": "sk", "type": "sketch", "plane": {"origin": [2, -1, 3], "normal": [0, 0, 1], "xdir": [1, 0, 0]},
            "entities": lines},
        {"id": "ex", "type": "extrude", "sketch": "sk", "distance": 10, "operation": "new",
            "regions": [[9.2, -2.6, 3.0]]},
        {"id": blend, "type": kind, "edges": {"kind": "edge", "by": "all", "body": "body1"}},
        {"id": "after", "type": "box", "width": w, "depth": 3, "height": 4},
    ]});
    raw["features"][2][field] = json!(size);
    raw
}

fn build(cache: &mut RebuildCache, raw: &Value, watch: &dyn Watch) -> Map<String, Value> {
    match rebuild_result_cached(raw, 0.1, &Map::new(), watch, cache) {
        JobResult::Mesh(m) => m.fields,
        _ => panic!("the rebuild gave no mesh"),
    }
}

fn error(fields: &Map<String, Value>) -> Value {
    fields["featureErrors"][0].clone()
}

fn fit(cache: &mut RebuildCache, raw: &Value, id: &str, watch: &dyn Watch) -> Map<String, Value> {
    let mut req = Map::new();
    req.insert("document".into(), raw.clone());
    req.insert("feature".into(), json!(id));
    match blend_fit_result(&req, watch, cache) {
        JobResult::Json(m) => m,
        _ => panic!("the search gave no answer"),
    }
}

#[test]
fn a_draft_refuses_without_a_size_and_the_full_build_fills_it_in_everywhere() {
    for (kind, size) in [("chamfer", 5.0), ("fillet", 14.0)] {
        let id = format!("later-{kind}");
        let raw = doc(&id, kind, size, 2.0);
        let mut cache = RebuildCache::new(None);
        let first = build(&mut cache, &raw, &Draft);
        let quick = error(&first);
        assert_eq!((&first["draft"], &quick["searching"], &quick["code"]), (&json!(true), &json!(true), &Value::Null));
        let said = quick["message"].as_str().unwrap();
        assert!(!said.contains("fits up to") && !said.contains("ANY") && !said.contains("any size"), "{said}");
        assert!(!said.contains("smaller"), "too large is not known yet: {said}");

        let full = build(&mut cache, &raw, &NoWatch);
        let found = error(&full);
        assert_eq!((full.get("draft"), found.get("searching")), (None, None));
        let whole = build(&mut RebuildCache::new(None), &raw, &NoWatch);
        assert_eq!(found["message"], error(&whole)["message"]);
        assert!(found["message"].as_str().unwrap().contains("It fits up to "), "{found}");

        // The next draft resumes from a snapshot after the blend, which holds the refusal as found.
        let next = build(&mut cache, &doc(&id, kind, size, 2.5), &Draft);
        assert_eq!((next.get("draft"), &error(&next)["message"]), (None, &found["message"]));
    }
}

#[test]
fn a_search_of_its_own_finds_what_a_full_build_says() {
    let raw = doc("own-search", "chamfer", 5.0, 2.0);
    let mut cache = RebuildCache::new(None);
    build(&mut cache, &raw, &Draft);
    let stopped = match blend_fit_result(
        json!({"document": raw, "feature": "own-search"}).as_object().unwrap(),
        &Stopped(Cell::new(0)),
        &mut cache,
    ) {
        JobResult::Json(m) => m,
        _ => panic!("a stopped search gave no answer"),
    };
    assert_eq!(Value::Object(stopped), json!({"error": {"message": "cancelled"}}));
    let found = fit(&mut cache, &raw, "own-search", &NoWatch);
    let whole = build(&mut RebuildCache::new(None), &raw, &NoWatch);
    assert_eq!(found["refusal"]["message"], error(&whole)["message"]);
    assert_eq!(fit(&mut cache, &doc("own-search", "chamfer", 2.0, 2.0), "own-search", &NoWatch), Map::new());
    assert_eq!(fit(&mut cache, &raw, "gone", &NoWatch), Map::new());
}

/// Counts the signs of life a build gives.
struct Beating(Arc<AtomicUsize>);

impl Watch for Beating {
    fn heartbeat(&self) -> Option<crate::heartbeat::Beat> {
        let n = self.0.clone();
        Some(Arc::new(move || {
            n.fetch_add(1, Ordering::Relaxed);
        }))
    }
}

#[test]
fn a_search_shows_life_at_every_feature_it_replays() {
    let beats = |id: &str, boxes: usize| {
        let mut raw = doc(id, "chamfer", 5.0, 2.0);
        let list = raw["features"].as_array_mut().unwrap();
        for i in 0..boxes {
            let b = json!({"id": format!("b{i}"), "type": "box", "width": 2, "depth": 3, "height": 4, "x": 90 + 7 * i});
            list.insert(2, b);
        }
        let n = Arc::new(AtomicUsize::new(0));
        let found = fit(&mut RebuildCache::new(None), &raw, id, &Beating(n.clone()));
        assert!(found.contains_key("refusal"), "{found:?}");
        n.load(Ordering::Relaxed)
    };
    let (few, many) = (beats("beats-few", 0), beats("beats-many", 40));
    assert!(many >= few + 40, "{few} beats, {many} with 40 more features");
}

#[test]
fn a_cache_reset_tries_a_refused_blend_again() {
    let id = "reset-held";
    let raw = doc(id, "chamfer", 5.0, 2.0);
    let mut cache = RebuildCache::new(None);
    for drop_all in [RebuildCache::reset, |c: &mut RebuildCache| c.purge(&doc("reset-held", "chamfer", 5.0, 2.0))] {
        build(&mut cache, &raw, &NoWatch);
        assert!(super::HELD.lock().unwrap().iter().any(|h| h.key.contains(id)));
        drop_all(&mut cache);
        assert!(!super::HELD.lock().unwrap().iter().any(|h| h.key.contains(id)));
    }
}

#[test]
fn a_held_refusal_answers_a_draft_in_full() {
    let raw = doc("held-refusal", "chamfer", 5.0, 2.0);
    let whole = build(&mut RebuildCache::new(None), &raw, &NoWatch);
    let again = build(&mut RebuildCache::new(None), &raw, &Draft);
    assert_eq!((again.get("draft"), &error(&again)["message"]), (None, &error(&whole)["message"]));
}

#[test]
fn a_search_left_out_inside_another_is_its_own() {
    let ((inner, now), outer) = searching(true, || (searching(true, super::owe), searching(false, super::owe)));
    assert_eq!((inner, now, outer), ((true, true), (false, false), false));
    assert!(searching(true, || searching(false, || ()).1 || super::owe()).1);
}
