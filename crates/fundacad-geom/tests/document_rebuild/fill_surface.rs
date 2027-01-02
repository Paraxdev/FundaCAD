//! A patch closes a perimeter and leaves the picked body untouched, unless it joins it.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::features::blend::ops::contact_jumps;
use fundacad_geom::heartbeat;
use fundacad_geom::kernel::{self, Kind};
use fundacad_geom::opencascade::primitives::{Shape, ShapeType};
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Instant;

fn cube() -> Value {
    json!({"id": "block", "type": "box", "length": 10, "width": 10, "height": 10})
}

fn picks(points: &[[i32; 3]]) -> Vec<Value> {
    points.iter().map(|p| json!({"kind":"edge","body":"body1","by":"nearest","point":p})).collect()
}

fn build(mut features: Vec<Value>, edges: Vec<Value>) -> Rebuild {
    features.push(json!({"id":"patch", "type":"fillSurface", "edges":edges}));
    rebuild(features)
}

fn rebuild(features: Vec<Value>) -> Rebuild {
    let doc = json!({"parameters":{}, "features":features});
    let typed: CadDocument = serde_json::from_value(doc.clone()).unwrap();
    builder::rebuild(&typed, &doc, &NoWatch).expect("not cancelled")
}

fn check_patch(r: &Rebuild, area: f64, edges: usize) {
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    assert!(!r.diagnostics.iter().any(|d| d["code"] == "notSolid"), "{:?}", r.diagnostics);
    assert_eq!(r.bodies.len(), 2);
    let source = &r.bodies[0].shape;
    assert_eq!(kernel::count(source, Kind::Solid), 1);
    let patch = &r.bodies[1].shape;
    assert_eq!(kernel::count(patch, Kind::Solid), 0);
    assert_eq!(kernel::count(patch, Kind::Face), 1);
    assert_eq!(kernel::count(patch, Kind::Edge), edges);
    assert!((patch.surface_area() - area).abs() < 1e-6);
    let originals = kernel::subshapes(source, Kind::Edge);
    for e in kernel::subshapes(patch, Kind::Edge) {
        assert!(!originals.iter().any(|o| o.is_same(&e)));
    }
}

const TOP: [[i32; 3]; 4] = [[0, 5, 5], [0, -5, 5], [5, 0, 5], [-5, 0, 5]];

#[test]
fn unordered_edges_make_an_independent_planar_patch() {
    let r = build(vec![cube()], picks(&TOP));
    check_patch(&r, 100., 4);
    assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Face), 6);
}

#[test]
fn a_single_circular_edge_caps_a_hole_without_plugging_it() {
    let bore = json!({"id":"bore", "type":"cylinder", "height":12, "radius":2, "operation":"cut", "targets":["body1"]});
    let r = build(vec![cube(), bore], picks(&[[0, 2, 5]]));
    let area = std::f64::consts::PI * 4.;
    check_patch(&r, area, 1);
    assert!((kernel::volume_precise(&r.bodies[0].shape) - (1000. - area * 10.)).abs() < 1e-5);
}

#[test]
fn automatic_extrude_targets_leave_the_patch_intact() {
    // The r2 tool crosses the top patch and extends 1 mm past each side of the cube.
    let area = std::f64::consts::PI * 4.0;
    for (operation, expected) in
        [("cut", 1000.0 - 10.0 * area), ("join", 1000.0 + 2.0 * area), ("intersect", 10.0 * area)]
    {
        let r = rebuild(vec![
            cube(),
            json!({"id":"patch", "type":"fillSurface", "edges":picks(&TOP)}),
            json!({"id":"sk", "type":"sketch", "plane":{"origin":[0,0,-6],"normal":[0,0,1],"xdir":[1,0,0]},
                   "entities":[{"id":"c","type":"circle","radius":2}]}),
            json!({"id":"post", "type":"extrude", "sketch":"sk", "distance":12, "operation":operation}),
        ]);
        assert!(r.errors.is_empty(), "{operation}: {:?}", r.errors);
        assert_eq!(r.bodies.len(), 2);
        // Joining can reorder bodies and assign a new id to the combined solid.
        let solid = &r.bodies.iter().find(|b| b.id != "body2").expect("solid").shape;
        let patch = &r.bodies.iter().find(|b| b.id == "body2").expect("patch").shape;
        assert_eq!(kernel::count(solid, Kind::Solid), 1);
        assert!((kernel::volume_precise(solid) - expected).abs() < 1e-5, "{operation}");
        assert_eq!(kernel::count(patch, Kind::Face), 1);
        assert_eq!(kernel::count(patch, Kind::Edge), 4);
        assert!((patch.surface_area() - 100.0).abs() < 1e-6);
    }
}

#[test]
fn invalid_perimeters_leave_the_source_alone() {
    let mut branch = picks(&TOP);
    branch.extend(picks(&[[5, 5, 0]]));
    let mut repeated = picks(&TOP);
    repeated.push(repeated[0].clone());
    let mut disjoint = picks(&TOP);
    disjoint.extend(picks(&TOP.map(|[x, y, _]| [x, y, -5])));
    for edges in [Vec::new(), picks(&TOP[..3]), branch, repeated, disjoint] {
        let r = build(vec![cube()], edges);
        assert_eq!(r.bodies.len(), 1);
        assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Face), 6);
        assert_eq!(r.errors.len(), 1);
        assert!(r.errors[0].message.contains("Surface Patch"), "{}", r.errors[0].message);
    }
}

#[test]
fn separate_bodies_cannot_supply_one_patch() {
    let mut other = cube();
    other["id"] = json!("second");
    other["operation"] = json!("new");
    let mut edges = picks(&TOP);
    edges[0]["body"] = json!("body2");
    let r = build(vec![cube(), other], edges);
    assert_eq!(r.bodies.len(), 2);
    assert_eq!(r.errors.len(), 1);
    assert!(r.errors[0].message.contains("one body"));
}

fn patch(edges: Vec<Value>, more: Value) -> Value {
    let mut f = json!({"id": "patch", "type": "fillSurface", "edges": edges});
    f.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    f
}

fn notes<'a>(r: &'a Rebuild, code: &str) -> Vec<&'a str> {
    r.diagnostics.iter().filter(|d| d["code"] == code).filter_map(|d| d["reason"].as_str()).collect()
}

#[test]
fn a_loop_that_is_not_flat_gets_a_bent_patch_through_every_edge() {
    let skew = [[0, 5, 5], [5, 0, -5], [-5, 0, 5], [0, -5, -5], [-5, -5, 0], [5, 5, 0]];
    let r = build(vec![cube()], picks(&skew));
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!((r.bodies.len(), kernel::count(&r.bodies[0].shape, Kind::Face)), (2, 6));
    let patch = &r.bodies[1].shape;
    assert_eq!((kernel::count(patch, Kind::Face), kernel::count(patch, Kind::Solid)), (1, 0));
    for p in skew {
        let off = kernel::distance_to_point(patch, p.map(f64::from)).unwrap();
        assert!(off < 1e-3, "{p:?} is {off} off");
    }
    // Seen along the cube's diagonal the loop is a flat hexagon of 173 mm2, the cube's own faces inside it have 300.
    let area = patch.surface_area();
    assert!(area > 174.0 && area < 220.0, "{area}");
    assert!(notes(&r, "patchMisses").is_empty(), "touch asks for nothing else");
}

/// A ball of radius 10 cut flat at z 6, on a slant and off the origin, and the middle of the cut.
fn dome() -> (Vec<Value>, Value) {
    let ball = json!({"id": "ball", "type": "sphere", "radius": 10});
    let slab = json!({"id": "slab", "type": "box", "length": 40, "width": 40, "height": 20, "operation": "new"});
    let up = json!({"id": "up", "type": "move", "bodies": ["body2"], "dx": 0, "dy": 0, "dz": 16});
    let cut = json!({"id": "cut", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body2"]});
    (vec![ball, slab, up, cut], json!({"kind": "edge", "body": "body1", "by": "nearest", "point": [8, 0, 6]}))
}

#[test]
fn a_smooth_patch_runs_on_from_the_face_around_the_loop() {
    // On the ball, 1 mm past the rim: how far a patch is off there tells how it left the rim.
    let past = {
        let a = 8f64.atan2(6.0) - 0.1;
        [10.0 * a.sin(), 0.0, 10.0 * a.cos()]
    };
    let mut off = Vec::new();
    for continuity in ["touch", "tangent", "curvature"] {
        let (mut features, rim) = dome();
        features.push(patch(vec![rim], json!({"continuity": continuity})));
        let r = rebuild(features);
        assert!(r.errors.is_empty(), "{continuity}: {:?}", r.errors);
        assert_eq!(r.bodies.len(), 2);
        assert!(notes(&r, "patchMisses").is_empty(), "{continuity}: {:?}", r.diagnostics);
        let patch = &r.bodies[1].shape;
        off.push(kernel::distance_to_point(patch, past).unwrap());
        let top = kernel::bbox(patch).unwrap()[5];
        assert!(if continuity == "touch" { (top - 6.0).abs() < 1e-4 } else { top > 8.0 && top < 13.0 }, "{top}");
    }
    assert!(off[0] > 0.7 && off[1] < 0.15 && off[2] < off[1] / 2.0, "{off:?}");
}

#[test]
fn a_smooth_patch_rises_from_an_upright_wall() {
    let post = json!({"id": "post", "type": "cylinder", "radius": 10, "height": 20});
    let rim = json!({"kind": "edge", "body": "body1", "by": "nearest", "point": [10, 0, 10]});
    let r = rebuild(vec![post, patch(vec![rim], json!({"continuity": "tangent"}))]);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(notes(&r, "patchMisses").is_empty(), "{:?}", r.diagnostics);
    let top = kernel::bbox(&r.bodies[1].shape).unwrap()[5];
    assert!(top > 13.0 && top < 25.0, "{top}");
}

/// A cup of creased sides without a lid, `[x, y, z]` its size, standing on z 0 off the origin.
fn cup() -> Value {
    let corners = [[3, 4], [23, 4], [23, 14], [3, 14]];
    let points: Vec<[i32; 3]> = [0, 8].iter().flat_map(|z| corners.map(|[x, y]| [x, y, *z])).collect();
    let mut creases = Vec::new();
    for k in 0..4 {
        creases.extend([[k, (k + 1) % 4], [k + 4, (k + 1) % 4 + 4], [k, k + 4]]);
    }
    json!({"id": "cup", "type": "freeform", "points": points, "creases": creases, "result": "surface",
        "faces": [[3, 2, 1, 0], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]]})
}

const RIM: [[i32; 3]; 4] = [[13, 4, 8], [23, 9, 8], [13, 14, 8], [3, 9, 8]];

#[test]
fn a_patch_that_joins_the_open_body_makes_it_a_solid() {
    let r = rebuild(vec![cup(), patch(picks(&RIM), json!({"join": true}))]);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!((r.bodies.len(), r.bodies[0].id.as_str()), (1, "body1"));
    let solid = &r.bodies[0].shape;
    assert_eq!((kernel::count(solid, Kind::Solid), kernel::count(solid, Kind::Face)), (1, 6));
    assert!((kernel::volume_precise(solid) - 1600.0).abs() < 1e-3, "{}", kernel::volume_precise(solid));
    assert_eq!(kernel::open_edge_count(solid), 0);

    let r = rebuild(vec![cup(), patch(picks(&RIM), json!({}))]);
    assert_eq!(r.bodies.len(), 2, "it stays apart unless asked");
    assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Solid), 0);
}

#[test]
fn each_edge_meets_its_face_its_own_way_and_a_miss_is_named() {
    // A long round post: smooth on the end wall at x 15 alone, the patch rises there and not at the other end.
    let line = |id: &str, y: i32| json!({"type": "line", "id": id, "x1": -10, "y1": y, "x2": 10, "y2": y});
    let arc = |id: &str, x: i32| json!({"type": "arc", "id": id, "x1": x, "y1": 5, "x2": x, "y2": -5, "mx": x * 3 / 2, "my": 0});
    let entities = [line("a", 5), line("b", -5), arc("c", 10), arc("d", -10)];
    let sketch = json!({"id": "s", "type": "sketch", "plane": "XY", "entities": entities});
    let post = json!({"id": "post", "type": "extrude", "sketch": "s", "distance": 8, "operation": "new"});
    let rim = picks(&[[15, 0, 8], [-15, 0, 8], [0, 5, 8], [0, -5, 8]]);
    let r = rebuild(vec![sketch, post, patch(rim.clone(), json!({"tangent": rim[..1]}))]);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let near = |x: f64| kernel::distance_to_point(&r.bodies[1].shape, [x, 0.0, 8.0]).unwrap();
    assert!(near(12.0) > 3.0 * near(-12.0) && near(12.0) > 0.8, "{} {}", near(12.0), near(-12.0));

    // Two walls that meet at a corner ask for two directions there.
    let r = rebuild(vec![cup(), patch(picks(&RIM), json!({"continuity": "tangent"}))]);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let missed = notes(&r, "patchMisses");
    assert!(!missed.is_empty() && missed[0].contains("degrees, at the edge near ("), "{missed:?}");
    for d in r.diagnostics.iter().filter(|d| d["code"] == "patchMisses") {
        assert!(d["slopeOff"].as_f64().unwrap() > 0.5, "{d}");
        let on =
            |p: &[i32; 3]| (0..3).all(|i| (d["edge"]["point"][i].as_f64().unwrap() - f64::from(p[i])).abs() < 1e-6);
        assert!(d["edge"]["body"] == "body1" && RIM.iter().any(on), "{d}");
    }
}

#[test]
fn a_patch_that_cannot_be_made_says_why() {
    let said = |features: Vec<Value>| {
        let r = rebuild(features);
        assert_eq!(r.bodies.len(), 1);
        r.errors[0].message.clone()
    };
    let rim = |more: Value| said(vec![cup(), patch(picks(&RIM), more)]);
    let message = said(vec![cube(), patch(picks(&TOP), json!({"join": true}))]);
    assert!(message.contains("already has a face on both sides"), "{message}");
    for (more, words) in [
        (json!({"tangent": picks(&[[13, 4, 0]])}), "not part of the loop"),
        (json!({"tangent": picks(&RIM[..1]), "touch": picks(&RIM[..2])}), "picked for two"),
        (json!({"continuity": "smooth"}), "\"smooth\" is no way to meet a face"),
    ] {
        let got = rim(more.clone());
        assert!(got.contains(words), "{more}: {got}");
    }
}

/// Every edge of `shape` with a face on one side only.
fn open_edges(shape: &Shape) -> Vec<Value> {
    let beside = shape.ancestor_map(ShapeType::Edge, ShapeType::Face);
    let open = kernel::subshapes(shape, Kind::Edge).into_iter().filter(|e| beside.ancestors(e).len() == 1);
    open.map(|e| {
        let (_, [a, b]) = kernel::edge_eval(&e, 0.0).unwrap();
        let (mid, _) = kernel::edge_eval(&e, (a + b) / 2.0).unwrap();
        json!({"kind": "edge", "body": "body1", "by": "nearest", "point": mid})
    })
    .collect()
}

/// A round bowl off the origin whose rim rises and falls by `wave`.
fn bowl(sides: usize, wave: f64, flare: f64) -> Value {
    let mut points = vec![[7.0, -3.0, 0.0]];
    for (r, z, w) in [(6.0, 0.0, 0.0), (10.0, 6.0, 0.3), (10.0 * flare, 14.0, 1.0)] {
        for k in 0..sides {
            let a = k as f64 * std::f64::consts::TAU / sides as f64;
            let up = if k % 2 == 0 { wave } else { -wave };
            points.push([7.0 + r * a.cos(), -3.0 + r * a.sin(), z + w * up]);
        }
    }
    let at = |ring: usize, k: usize| 1 + ring * sides + k % sides;
    let mut faces: Vec<Vec<usize>> = (0..sides).map(|k| vec![0, at(0, k + 1), at(0, k)]).collect();
    for ring in 0..2 {
        faces.extend((0..sides).map(|k| vec![at(ring, k), at(ring, k + 1), at(ring + 1, k + 1), at(ring + 1, k)]));
    }
    json!({"id": "bowl", "type": "freeform", "points": points, "result": "surface", "faces": faces})
}

/// A separate measure across every edge of the solid, so neither the patch's own numbers nor the kernel's are trusted.
#[test]
fn a_patch_over_a_rising_rim_leaves_every_wall_as_asked_and_never_folds_back() {
    for (wave, flare) in [(4.0, 1.0), (2.0, 1.5)] {
        let rim = open_edges(&rebuild(vec![bowl(4, wave, flare)]).bodies[0].shape);
        assert_eq!(rim.len(), 8);
        let made = |continuity: &str| {
            let (r, slopes) = kernel::noting_patch_slopes(|| {
                rebuild(vec![bowl(4, wave, flare), patch(rim.clone(), json!({"continuity": continuity, "join": true}))])
            });
            assert!(r.errors.is_empty(), "{continuity}: {:?}", r.errors);
            assert_eq!((r.bodies.len(), kernel::count(&r.bodies[0].shape, Kind::Solid)), (1, 1));
            let jumps = contact_jumps(&r.bodies[0].shape, 10.0, 5.0).unwrap();
            if continuity != "touch" {
                assert_eq!(slopes.len(), rim.len());
                let peak = slopes.into_iter().fold(0.0, f64::max).to_degrees();
                let crease = jumps.crease_deg;
                eprintln!("wave {wave}, flare {flare}, {continuity}, engine {peak:.6}°, contact_jumps {crease:.6}°");
                assert!((peak - crease).abs() <= 0.02, "{continuity}, engine {peak}°, {jumps:?}");
            }
            assert!(jumps.valid, "{continuity}");
            (jumps, notes(&r, "patchMisses").len())
        };
        // A patch that only touches is a crease at the rim, so every smooth contact is one of the bowl's own.
        let (bowl, _) = made("touch");
        let (tangent, missed) = made("tangent");
        assert_eq!(missed == 0, tangent.crease_deg < 0.1 && tangent.contacts == bowl.contacts + 8, "{tangent:?}");
        let (curved, missed) = made("curvature");
        assert_eq!((missed, curved.contacts), (0, bowl.contacts + 8), "{curved:?}");
        assert!(curved.crease_deg < 0.1 && curved.curvature < bowl.curvature + 0.01, "{curved:?}");
        assert!(tangent.curvature > curved.curvature + 0.1, "{tangent:?}");
    }
}

/// The engine ends a job that shows no life for a minute, and a dozen curvature edges can take longer on a slow PC.
#[test(alone)]
fn a_slow_patch_shows_it_is_alive() {
    let rim = open_edges(&rebuild(vec![bowl(5, 4.0, 1.0)]).bodies[0].shape);
    let beats = Arc::new(Mutex::new(vec![Instant::now()]));
    let seen = beats.clone();
    let _beat = heartbeat::install(Some(Arc::new(move || seen.lock().unwrap().push(Instant::now()))));
    let r = rebuild(vec![bowl(5, 4.0, 1.0), patch(rim, json!({"continuity": "curvature"}))]);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let mut beats = beats.lock().unwrap().clone();
    beats.push(Instant::now());
    let silence = beats.windows(2).map(|w| w[1] - w[0]).max().unwrap();
    let whole = beats[beats.len() - 1] - beats[0];
    assert!(silence < whole / 2, "{silence:?} of {whole:?}");
}
