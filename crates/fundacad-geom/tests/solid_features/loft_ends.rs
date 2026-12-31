//! A loft held at its ends, measured against the cubic each corner of the outline follows between two profiles.

use std::f64::consts::PI;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

const HIGH: f64 = 30.0;

fn rect(w: f64, h: f64) -> Value {
    let p = [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y)| (x / 2.0, y / 2.0));
    (0..4)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % 4]);
            json!({"type": "line", "id": format!("l{i}"), "x1": a.0, "y1": a.1, "x2": b.0, "y2": b.1})
        })
        .collect()
}

fn circles(radii: &[f64]) -> Value {
    radii.iter().map(|r| json!({"type": "circle", "id": format!("c{r}"), "x": 0, "y": 0, "radius": r})).collect()
}

/// A profile on a slanted plane off the origin, `up` along its normal.
fn sketch(id: &str, up: f64, entities: Value) -> Value {
    json!({"id": id, "type": "sketch", "entities": entities,
           "plane": {"origin": [13.0, -7.0 - 0.6 * up, 4.0 + 0.8 * up], "normal": [0, -0.6, 0.8], "xdir": [1, 0, 0]}})
}

/// A slab whose top the first profile lies on, then the loft as its own body.
fn build(first: Value, second: Value, more: Value) -> Rebuild {
    let mut loft = json!({"id": "w", "type": "loft", "operation": "new",
        "profiles": [{"sketch": "a", "region": [13.0, -7.0, 4.0]}, {"sketch": "b", "region": [13.0, -25.0, 28.0]}]});
    if first[0]["type"] == "circle" && first.as_array().unwrap().len() == 2 {
        // Within the ring, 9 off the middle along X.
        loft["profiles"][0]["region"][0] = json!(22.0);
        loft["profiles"][1]["region"][0] = json!(22.0);
    }
    loft.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let raw = json!({"version": 10, "parameters": {"half": 0.5}, "bodyIds": {}, "features": [
        sketch("base", 0.0, rect(80.0, 70.0)),
        {"id": "slab", "type": "extrude", "sketch": "base", "distance": -6, "operation": "new"},
        sketch("a", 0.0, first), sketch("b", HIGH, second), loft,
    ]});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    assert_eq!(serde_json::to_value(&doc).unwrap(), raw, "the document survives a save");
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

fn volume(r: &Rebuild) -> f64 {
    let said: Vec<_> = r.errors.iter().map(|e| &e.message).collect();
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(r.bodies.len(), 2);
    assert_eq!(kernel::count(&r.bodies[1].shape, Kind::Solid), 1);
    kernel::volume_precise(&r.bodies[1].shape)
}

/// One coordinate from `a` to `b`, leaving at the slope `m` or, unheld, without a bend, as (value, slope) at `t`.
fn cubic(a: f64, b: f64, m: [Option<f64>; 2]) -> impl Fn(f64) -> (f64, f64) {
    let d = b - a;
    let (m0, m1) = match m {
        [Some(p), Some(q)] => (p, q),
        [Some(p), None] => (p, (3.0 * d - p) / 2.0),
        [None, Some(q)] => ((3.0 * d - q) / 2.0, q),
        [None, None] => (d, d),
    };
    let (c2, c3) = (3.0 * d - 2.0 * m0 - m1, m0 + m1 - 2.0 * d);
    move |t| (a + t * (m0 + t * (c2 + t * c3)), m0 + t * (2.0 * c2 + t * 3.0 * c3))
}

fn integral(f: impl Fn(f64) -> f64) -> f64 {
    let n = 2000;
    (0..n).map(|i| f((i as f64 + 0.5) / n as f64)).sum::<f64>() / n as f64
}

fn close(got: f64, want: f64) {
    assert!((got - want).abs() < want.abs() * 2e-5, "got {got}, want {want}");
}

#[test]
fn a_straight_end_leaves_square_to_its_profile() {
    for (more, up, side) in [
        (json!({"start": "straight", "end": "straight"}), [Some(HIGH), Some(HIGH)], [Some(0.0), Some(0.0)]),
        (json!({"start": "straight", "startStrength": "half"}), [Some(HIGH / 2.0), None], [Some(0.0), None]),
        (json!({"start": "free", "end": "straight", "endStrength": 1.5}), [None, Some(HIGH * 1.5)], [None, Some(0.0)]),
    ] {
        let (z, w, h) = (cubic(0.0, HIGH, up), cubic(24.0, 10.0, side), cubic(16.0, 12.0, side));
        let want = integral(|t| w(t).0 * h(t).0 * z(t).1);
        close(volume(&build(rect(24.0, 16.0), rect(10.0, 12.0), more)), want);
    }
}

#[test]
fn a_tangent_end_curves_in_over_its_face() {
    let pull = 0.5 * HIGH;
    let (z, w, h) = (
        cubic(0.0, HIGH, [Some(0.0), None]),
        cubic(24.0, 10.0, [Some(-2.0 * pull), None]),
        cubic(16.0, 12.0, [Some(-2.0 * pull), None]),
    );
    let more = json!({"start": "tangent", "startStrength": 0.5});
    close(volume(&build(rect(24.0, 16.0), rect(10.0, 12.0), more)), integral(|t| w(t).0 * h(t).0 * z(t).1));
    // A ring grows into its hole as it narrows outside.
    let (z, r, hole) = (
        cubic(0.0, HIGH, [Some(0.0), Some(HIGH)]),
        cubic(12.0, 11.0, [Some(-0.1 * HIGH), Some(0.0)]),
        cubic(6.0, 5.0, [Some(0.1 * HIGH), Some(0.0)]),
    );
    let more = json!({"start": "tangent", "startStrength": 0.1, "end": "straight"});
    let want = integral(|t| PI * (r(t).0.powi(2) - hole(t).0.powi(2)) * z(t).1);
    close(volume(&build(circles(&[12.0, 6.0]), circles(&[11.0, 5.0]), more)), want);
}

#[test]
fn a_circle_meets_a_rectangle_and_leaves_flat() {
    let r =
        build(rect(24.0, 16.0), circles(&[6.0]), json!({"start": "tangent", "startStrength": 0.3, "end": "straight"}));
    let v = volume(&r);
    assert!(v > PI * 36.0 * HIGH * 0.8 && v < 24.0 * 16.0 * HIGH, "{v}");
    // Joined to the slab the tangent skin makes one solid that is as big as both.
    let joined = build(
        rect(24.0, 16.0),
        circles(&[6.0]),
        json!({"start": "tangent", "startStrength": 0.3, "end": "straight", "operation": "join", "targets": ["body1"]}),
    );
    assert!(joined.errors.is_empty(), "{:?}", joined.errors);
    assert_eq!(joined.bodies.len(), 1);
    close(kernel::volume_precise(&joined.bodies[0].shape), v + 80.0 * 70.0 * 6.0);
}

#[test]
fn free_ends_are_the_plain_loft() {
    // The frustum of two similar rectangles, with flat sides.
    let (a, b) = (24.0 * 16.0, 12.0 * 8.0f64);
    let want = HIGH / 3.0 * (a + b + (a * b).sqrt());
    for more in [json!({}), json!({"start": "free", "startStrength": 3, "end": "free"})] {
        let r = build(rect(24.0, 16.0), rect(12.0, 8.0), more);
        close(volume(&r), want);
        assert!(kernel::subshapes(&r.bodies[1].shape, Kind::Face)
            .iter()
            .all(|f| kernel::face_plane_normal(f).is_some()));
    }
}

#[test]
fn an_end_that_cannot_be_held_says_why() {
    let (a, b) = (|| rect(24.0, 16.0), || rect(10.0, 12.0));
    for (first, more, words) in [
        (a(), json!({"end": "tangent"}), "the end profile does not lie on a flat face"),
        (a(), json!({"start": "tangent", "startStrength": 6}), "folds over itself"),
        (a(), json!({"start": "straight", "startStrength": 9}), "folds over itself"),
        (a(), json!({"start": "straight", "startStrength": 0}), "startStrength must be greater than 0"),
        (a(), json!({"end": "sideways"}), "end must be free, straight or tangent (got sideways)"),
    ] {
        let r = build(first, b(), more);
        assert_eq!(r.bodies.len(), 1, "{words}");
        assert!(r.errors.len() == 1 && r.errors[0].message.contains(words), "{words}: {:?}", r.errors);
    }
}
