//! The 3D Printing Toolbox's tools for printed cases, every size against a volume worked out by hand.
//! Needs `python scripts/build-plugin-wasm.py FundaCAD.PrintToolbox` first, else every case is skipped with a note.
#![cfg(feature = "plugins")]

use std::f64::consts::PI;
use std::path::Path;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, BoolKind, Kind};
use opencascade::primitives::Shape;
use serde_json::{json, Value};

fn component_built() -> bool {
    fundacad_geom::plugins::load();
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.PrintToolbox/geometry.wasm");
    if !p.is_file() {
        eprintln!("skipped: build the component with scripts/build-plugin-wasm.py");
    }
    p.is_file()
}

/// The frame a case is drawn in, so one case can also stand turned in space.
#[derive(Clone, Copy)]
struct At {
    o: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    n: [f64; 3],
}

const FLAT: At = At { o: [0.; 3], x: [1., 0., 0.], y: [0., 1., 0.], n: [0., 0., 1.] };

fn tilted() -> At {
    let (s, c) = (30f64.to_radians().sin(), 30f64.to_radians().cos());
    // Turned about X, then about Z.
    let turn = |v: [f64; 3]| {
        let v = [v[0], v[1] * c - v[2] * s, v[1] * s + v[2] * c];
        [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
    };
    At { o: [13., -7., 21.], x: turn(FLAT.x), y: turn(FLAT.y), n: turn(FLAT.n) }
}

impl At {
    fn p(&self, x: f64, y: f64, z: f64) -> [f64; 3] {
        std::array::from_fn(|i| self.o[i] + x * self.x[i] + y * self.y[i] + z * self.n[i])
    }

    fn face(&self, body: &str, x: f64, y: f64, z: f64) -> Value {
        json!({"kind": "face", "by": "nearest", "point": self.p(x, y, z), "body": body})
    }

    fn solid(&self, id: &str, z: f64, h: Value, outline: Vec<Value>, operation: &str, target: &str) -> Vec<Value> {
        let mut e = json!({"id": id, "type": "extrude", "sketch": format!("s{id}"), "distance": h,
                           "operation": operation});
        if !target.is_empty() {
            e["targets"] = json!([target]);
        }
        vec![
            json!({"id": format!("s{id}"), "type": "sketch",
                   "plane": {"origin": self.p(0., 0., z), "normal": self.n, "xdir": self.x}, "entities": outline}),
            e,
        ]
    }
}

fn rect(w: f64, h: f64) -> Vec<Value> {
    vec![json!({"type": "rectangle", "width": w, "height": h, "x": 0, "y": 0})]
}

fn rounded(w: f64, h: f64, r: f64) -> Vec<Value> {
    let (a, b, k) = (w / 2., h / 2., r * (1. - 0.5f64.sqrt()));
    let line = |x1: f64, y1: f64, x2: f64, y2: f64| json!({"type": "line", "x1": x1, "y1": y1, "x2": x2, "y2": y2});
    let arc = |x1: f64, y1: f64, x2: f64, y2: f64, mx: f64, my: f64| json!({"type": "arc", "x1": x1, "y1": y1, "x2": x2, "y2": y2, "mx": mx, "my": my});
    vec![
        line(-a + r, -b, a - r, -b),
        arc(a - r, -b, a, -b + r, a - k, -b + k),
        line(a, -b + r, a, b - r),
        arc(a, b - r, a - r, b, a - k, b - k),
        line(a - r, b, -a + r, b),
        arc(-a + r, b, -a, b - r, -a + k, b - k),
        line(-a, b - r, -a, -b + r),
        arc(-a, -b + r, -a + r, -b, -a + k, -b + k),
    ]
}

fn poly(p: &[[f64; 2]]) -> Vec<Value> {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            json!({"type": "line", "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]})
        })
        .collect()
}

/// A box 20 high with a floor of 2 as body1.
fn shell(at: At, outer: Vec<Value>, inner: Vec<Value>) -> Vec<Value> {
    let mut f = at.solid("box", 0., json!(20), outer, "new", "");
    f.extend(at.solid("cavity", 2., json!(18), inner, "cut", "body1"));
    f
}

/// A flat lid on it as body2.
fn plate(at: At, outer: Vec<Value>, thick: f64) -> Vec<Value> {
    at.solid("lid", 20., json!(thick), outer, "new", "")
}

fn build(features: Vec<Value>) -> Rebuild {
    build_with(json!({}), features)
}

fn build_with(parameters: Value, features: Vec<Value>) -> Rebuild {
    let doc = json!({"parameters": parameters, "features": features});
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("parses");
    builder::rebuild(&typed, &doc, &NoWatch).expect("not cancelled")
}

fn volumes(r: &Rebuild) -> Vec<f64> {
    r.bodies.iter().map(|b| kernel::volume(&b.shape)).collect()
}

/// The change of each body's volume by one step, the parts still two whole solids that share no space.
fn change(before: Vec<Value>, step: Value) -> (Vec<f64>, Rebuild) {
    let old = build(before.clone());
    assert!(old.errors.is_empty(), "{:?}", old.errors);
    let mut f = before;
    f.push(step);
    let new = build(f);
    assert!(new.errors.is_empty(), "{:?}", new.errors);
    assert_eq!(old.bodies.len(), new.bodies.len());
    for b in &new.bodies {
        assert!(opencascade_sys::plugin_ops::po_is_valid(b.shape.raw()));
        assert_eq!(kernel::count(&b.shape, Kind::Solid), 1);
    }
    assert!(overlap(&new) < 1e-3, "the parts share {} mm3", overlap(&new));
    (volumes(&new).iter().zip(volumes(&old)).map(|(a, b)| a - b).collect(), new)
}

fn overlap(r: &Rebuild) -> f64 {
    shared(&r.bodies[0].shape, &r.bodies[1].shape)
}

fn shared(a: &Shape, b: &Shape) -> f64 {
    kernel::boolean_op(a, &[b], BoolKind::Common).map_or(0., |s| kernel::volume(&s).abs())
}

/// Why the step was refused, both bodies as they were.
fn refusal(before: Vec<Value>, step: Value) -> String {
    let old = volumes(&build(before.clone()));
    let mut f = before;
    f.push(step);
    let new = build(f);
    assert_eq!(new.errors.len(), 1, "{:?}", new.errors);
    for (a, b) in volumes(&new).iter().zip(&old) {
        assert!((a - b).abs() < 1e-6, "a refused step changed a body");
    }
    new.errors[0].message.clone()
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 0.02 + b.abs() * 1e-4, "{a} is not {b}");
}

fn advice(r: &Rebuild) -> Vec<String> {
    r.diagnostics.iter().filter_map(|d| d["reason"].as_str().map(str::to_owned)).collect()
}

fn lip(at: At, extra: Value) -> Value {
    let mut s = json!({"id": "lip", "type": "lipGroove",
                       "faces": [at.face("body1", 31., 0., 20.), at.face("body2", 31., 0., 20.)]});
    s.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    s
}

fn plain_box(at: At, lid: f64) -> Vec<Value> {
    let mut f = shell(at, rect(64., 44.), rect(60., 40.));
    f.extend(plate(at, rect(64., 44.), lid));
    f
}

#[test]
fn a_lip_adds_its_ring_and_the_groove_takes_the_same_ring_with_its_clearance() {
    if !component_built() {
        return;
    }
    // Wall 2, clearance 0.2: a lip of 0.9. (61.8 * 41.8 - 60 * 40) * 2, and (62.2 * 42.2 - 59.6 * 39.6) * 2.2.
    for at in [FLAT, tilted()] {
        let (d, r) = change(plain_box(at, 4.), lip(at, json!({})));
        near(d[0], 366.48);
        near(d[1], -582.296);
        assert!(advice(&r).iter().all(|a| !a.contains("Lip")), "{:?}", advice(&r));
    }
    // Typed sizes: 0.8 wide, 3 high, 0.1 clearance, 0.5 below it.
    let (d, _) =
        change(plain_box(FLAT, 5.), lip(FLAT, json!({"width": 0.8, "height": 3, "clearance": 0.1, "endGap": 0.5})));
    near(d[0], (61.6 * 41.6 - 2400.) * 3.);
    near(d[1], -(61.8 * 41.8 - 59.8 * 39.8) * 3.5);
}

#[test]
fn a_lid_with_a_cavity_gets_a_groove_open_to_the_inside() {
    if !component_built() {
        return;
    }
    let mut f = shell(FLAT, rect(64., 44.), rect(60., 40.));
    f.extend(plate(FLAT, rect(64., 44.), 10.));
    f.extend(FLAT.solid("room", 20., json!(7), rect(60., 40.), "cut", "body2"));
    let (d, r) = change(f.clone(), lip(FLAT, json!({})));
    near(d[0], 366.48);
    near(d[1], -(62.2 * 42.2 - 2400.) * 2.2);
    let faces = |i: usize| kernel::count(&r.bodies[i].shape, Kind::Face);
    // 5 outside, 5 inside, the rim, and the lip's outer 4 sides with its top: its inner side runs on in the wall.
    assert_eq!(faces(0), 5 + 5 + 1 + 4 + 1);
    assert_eq!(faces(1), 5 + 5 + 1 + 4 + 1);

    // The other way round the lid gets the lip.
    let mut step = lip(FLAT, json!({}));
    step["faces"].as_array_mut().unwrap().reverse();
    let (d, _) = change(f, step);
    near(d[1], 366.48);
    near(d[0], -494.648);
}

#[test]
fn a_flat_lid_picked_first_carries_the_lip() {
    if !component_built() {
        return;
    }
    let mut step = lip(FLAT, json!({}));
    step["faces"].as_array_mut().unwrap().reverse();
    let (d, _) = change(plain_box(FLAT, 4.), step);
    near(d[1], 366.48);
    near(d[0], -494.648);
}

#[test]
fn a_lip_follows_rounded_corners_round_boxes_and_inner_corners() {
    if !component_built() {
        return;
    }
    let area = |w: f64, h: f64, r: f64| w * h - (4. - PI) * r * r;
    for r in [5., 0.3] {
        let mut f = shell(FLAT, rounded(64., 44., r + 2.), rounded(60., 40., r));
        f.extend(plate(FLAT, rounded(64., 44., r + 2.), 4.));
        let (d, _) = change(f, lip(FLAT, json!({})));
        near(d[0], (area(61.8, 41.8, r + 0.9) - area(60., 40., r)) * 2.);
        let inner = if r > 0.2 { r - 0.2 } else { 0. };
        near(d[1], -(area(62.2, 42.2, r + 1.1) - area(59.6, 39.6, inner)) * 2.2);
    }

    let circle = |r: f64| vec![json!({"type": "circle", "radius": r, "x": 0, "y": 0})];
    let mut f = shell(FLAT, circle(32.), circle(30.));
    f.extend(plate(FLAT, circle(32.), 4.));
    let (d, _) = change(f, lip(FLAT, json!({})));
    near(d[0], PI * (30.9f64.powi(2) - 900.) * 2.);
    near(d[1], -PI * (31.1f64.powi(2) - 29.8f64.powi(2)) * 2.2);

    // An L of 200 by 150 with legs 60 wide, wall 3: a lip of 1.4. The ring of an L is its perimeter times the width
    // and the four squares its corners leave over: 5 outward corners less 1 inward.
    let ell = |g: f64| {
        poly(&[[-g, -g], [200. + g, -g], [200. + g, 60. + g], [60. + g, 60. + g], [60. + g, 150. + g], [-g, 150. + g]])
    };
    let mut f = shell(FLAT, ell(0.), ell(-3.));
    f.extend(plate(FLAT, ell(0.), 4.));
    let mut step = lip(FLAT, json!({}));
    step["faces"] = json!([FLAT.face("body1", 100., 1., 20.), FLAT.face("body2", 100., 1., 20.)]);
    let (d, _) = change(f, step);
    let around = 2. * (194. + 144.);
    near(d[0], (around * 1.4 + 4. * 1.4 * 1.4) * 2.);
    let ring = |a: f64| around * a + 4. * a * a;
    near(d[1], -(ring(1.6) - ring(-0.2)) * 2.2);
}

#[test]
fn a_lip_follows_the_wall_when_a_parameter_makes_it_thicker() {
    if !component_built() {
        return;
    }
    let features = |step: bool| {
        let wide = |w: f64, h: f64| vec![json!({"type": "rectangle", "width": w, "height": h, "x": 0, "y": 0})];
        let mut f = shell(
            FLAT,
            wide(64., 44.),
            vec![json!({"type": "rectangle", "width": "inW", "height": "inD", "x": 0, "y": 0})],
        );
        f.extend(plate(FLAT, wide(64., 44.), 4.));
        if step {
            f.push(lip(FLAT, json!({})));
        }
        f
    };
    for (wall, width) in [(2., 0.9), (3., 1.4)] {
        let p = json!({"inW": 64. - 2. * wall, "inD": 44. - 2. * wall});
        let (old, new) = (build_with(p.clone(), features(false)), build_with(p, features(true)));
        assert!(new.errors.is_empty(), "{:?}", new.errors);
        let (w, h) = (64. - 2. * wall, 44. - 2. * wall);
        near(volumes(&new)[0] - volumes(&old)[0], ((w + 2. * width) * (h + 2. * width) - w * h) * 2.);
    }
}

#[test]
fn a_lip_that_cannot_be_made_says_why_and_changes_nothing() {
    if !component_built() {
        return;
    }
    let m = refusal(plain_box(FLAT, 2.), lip(FLAT, json!({})));
    assert!(m.contains("is 2 mm thick, a lip of 2 mm needs 3 mm"), "{m}");

    let m = refusal(plain_box(FLAT, 4.), lip(FLAT, json!({"width": 1.5})));
    assert!(m.contains("the wall is 2 mm thick, a lip of 1.5 mm with 0.2 mm clearance needs 2.1 mm"), "{m}");

    let m = refusal(plain_box(FLAT, 4.), lip(FLAT, json!({"height": 0})));
    assert!(m.contains("the lip height must be greater than 0"), "{m}");

    let mut apart = shell(FLAT, rect(64., 44.), rect(60., 40.));
    apart.extend(FLAT.solid("lid", 25., json!(4), rect(64., 44.), "new", ""));
    let mut step = lip(FLAT, json!({}));
    step["faces"][1] = FLAT.face("body2", 0., 0., 25.);
    let m = refusal(apart, step);
    assert!(m.contains("the two rims are 5 mm apart"), "{m}");

    let mut beside = shell(FLAT, rect(64., 44.), rect(60., 40.));
    beside.extend(FLAT.solid(
        "lid",
        20.,
        json!(4),
        vec![json!({"type": "rectangle", "width": 64, "height": 44, "x": 80, "y": 0})],
        "new",
        "",
    ));
    let mut step = lip(FLAT, json!({}));
    step["faces"][1] = FLAT.face("body2", 80., 0., 20.);
    let m = refusal(beside, step);
    assert!(m.contains("do not lie on each other"), "{m}");

    // A notch through the front wall opens the rim.
    let mut open = plain_box(FLAT, 4.);
    open.extend(FLAT.solid(
        "notch",
        10.,
        json!(10),
        vec![json!({"type": "rectangle", "width": 10, "height": 6, "x": 0, "y": -21})],
        "cut",
        "body1",
    ));
    let m = refusal(open, lip(FLAT, json!({})));
    assert!(m.contains("not closed all the way round"), "{m}");

    let wave = |k: f64| vec![json!({"type": "ellipse", "rx": 30. * k, "ry": 20. * k, "x": 0, "y": 0})];
    let mut oval = shell(FLAT, wave(1.1), wave(1.));
    oval.extend(plate(FLAT, wave(1.1), 4.));
    let m = refusal(oval, lip(FLAT, json!({})));
    assert!(m.contains("straight lines and round arcs"), "{m}");

    let mut one = lip(FLAT, json!({}));
    one["faces"] = json!([FLAT.face("body1", 31., 0., 20.)]);
    let m = refusal(plain_box(FLAT, 4.), one);
    assert!(m.contains("pick the rim that gets the lip, then the rim"), "{m}");

    let mut same = lip(FLAT, json!({}));
    same["faces"] = json!([FLAT.face("body1", 31., 0., 20.), FLAT.face("body1", 0., 0., 2.)]);
    let m = refusal(plain_box(FLAT, 4.), same);
    assert!(m.contains("both faces are on"), "{m}");
}

#[test]
fn a_thin_wall_left_beside_the_groove_is_said() {
    if !component_built() {
        return;
    }
    let (_, r) = change(plain_box(FLAT, 4.), lip(FLAT, json!({"width": 1.2})));
    assert!(advice(&r).iter().any(|a| a.contains("0.6 mm of wall is left outside the groove")), "{:?}", advice(&r));
}
