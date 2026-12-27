//! A patch closes a perimeter visually and leaves the picked body untouched.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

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
    let skew = picks(&[[0, 5, 5], [-5, 0, 5], [-5, -5, 0], [0, -5, -5], [5, 0, -5], [5, 5, 0]]);
    for edges in [Vec::new(), picks(&TOP[..3]), branch, repeated, disjoint, skew] {
        let r = build(vec![cube()], edges);
        assert_eq!(r.bodies.len(), 1);
        assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Face), 6);
        assert_eq!(r.errors.len(), 1);
        assert!(r.errors[0].message.contains("Planar Patch"), "{}", r.errors[0].message);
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
