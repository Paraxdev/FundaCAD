use glam::{DVec2, DVec3, Vec3};
use serde_json::json;

use super::*;

/// A face plane off the origin with its X turned 30 degrees about a tilted normal.
fn plane() -> Plane {
    let n = DVec3::new(0.2, -0.3, 1.0).normalize();
    let a = 30f64.to_radians();
    let x = DVec3::new(a.cos(), a.sin(), 0.0);
    let u = (x - n * x.dot(n)).normalize();
    Plane { origin: DVec3::new(3.5, -2.25, 7.0), u, v: n.cross(u), n }
}

fn world(pl: &Plane, pts: &[(f64, f64)]) -> Vec<Vec3> {
    pts.iter().map(|&(x, y)| pl.to_3d(DVec2::new(x, y)).as_vec3()).collect()
}

/// The face's boundary, a 20 by 10 rectangle with one rounded corner, plus a side edge leaving the face and an edge
/// on a parallel face 2 mm below.
fn box_lines(pl: &Plane) -> Vec<Vec<Vec3>> {
    let arc: Vec<(f64, f64)> = (0..=8)
        .map(|i| (i as f64) * 90f64.to_radians() / 8.0)
        .map(|t| (16.0 + 4.0 * t.cos(), 6.0 + 4.0 * t.sin()))
        .collect();
    let mut side = world(pl, &[(0.0, 0.0)]);
    side.push(side[0] - pl.n.as_vec3() * 5.0);
    let below: Vec<Vec3> =
        world(pl, &[(0.0, 0.0), (20.0, 0.0)]).into_iter().map(|q| q - pl.n.as_vec3() * 2.0).collect();
    vec![
        world(pl, &[(0.0, 0.0), (20.0, 0.0)]),
        world(pl, &[(20.0, 0.0), (20.0, 6.0)]),
        world(pl, &arc),
        world(pl, &[(16.0, 10.0), (0.0, 10.0)]),
        world(pl, &[(0.0, 10.0), (0.0, 0.0)]),
        side,
        below,
    ]
}

fn edges(pl: &Plane, lines: &[Vec<Vec3>], mesh: bool) -> Vec<PlaneEdge> {
    plane_edges([BodyEdges { id: "b1", lines, mesh }], pl, 60.0)
}

#[test]
fn only_the_edges_lying_in_the_plane_are_the_outline() {
    let pl = plane();
    let found = edges(&pl, &box_lines(&pl), false);
    assert_eq!(found.len(), 5, "the side edge and the face below are left out");
    assert!(found.iter().all(|e| e.body == "b1"));
    let first = &found[0].poly;
    assert!(first[0].distance(DVec2::ZERO) < 1e-4 && first[1].distance(DVec2::new(20.0, 0.0)) < 1e-4);
    assert_eq!(found[2].poly.len(), 9, "the rounded corner keeps its samples");
}

#[test]
fn a_datum_plane_cutting_through_the_body_outlines_nothing() {
    let pl = plane();
    let lines = box_lines(&pl);
    let mid = Plane { origin: pl.origin - pl.n * 1.0, ..pl };
    assert!(edges(&mid, &lines, false).is_empty());
}

#[test]
fn a_mesh_imports_straight_facet_sides_are_left_out_and_its_curves_kept() {
    let pl = plane();
    let found = edges(&pl, &box_lines(&pl), true);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].poly.len(), 9);
    let doc = json!({"features": [
        {"id": "i1", "type": "import", "format": "STL"},
        {"id": "i2", "type": "import", "format": "step"}
    ]});
    let mesh = mesh_imports(doc.as_object().unwrap());
    assert!(mesh.skip_facets("i1", 5));
    assert!(!mesh.skip_facets("i2", 5));
}

#[test]
fn converted_mesh_solids_have_projectable_edges_and_sketch_snaps() {
    let doc = json!({"features": [
        {"id": "st", "type": "import", "format": "STL", "solid": true},
        {"id": "ob", "type": "import", "format": "obj", "solid": true},
        {"id": "ref", "type": "import", "format": "stl", "solid": true, "scan": true},
        {"id": "open", "type": "import", "format": "obj", "solid": false},
        {"id": "other", "type": "import", "format": "ply", "solid": true}
    ]});
    let imports = mesh_imports(doc.as_object().unwrap());
    let pl = plane();
    let lines = box_lines(&pl);
    for owner in ["st", "ob"] {
        let found = edges(&pl, &lines, imports.skip_facets(owner, lines.len()));
        assert_eq!(found, edges(&pl, &lines, false));
        assert_eq!(pick_plane_edge(&found, DVec2::new(8.0, 0.3), 0.5), Some(0));
        assert!(face_anchors(&found)
            .iter()
            .any(|a| a.label == Some(Name::EdgeMidpoint) && a.p.distance(DVec2::new(10.0, 0.0)) < 1e-4));
        assert!(!imports.skip_facets(owner, 1024));
        assert!(imports.skip_facets(owner, 1025));
    }
    for owner in ["ref", "open", "other"] {
        assert!(imports.skip_facets(owner, lines.len()));
    }
}

#[test]
fn the_probe_is_the_middle_segments_midpoint_and_the_source_names_it() {
    let pts = [Vec3::new(1.0, 2.0, 3.0), Vec3::new(5.0, 2.0, 3.0)];
    assert_eq!(probe_point(&pts), Some([3.0, 2.0, 3.0]));
    let three = [Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 4.0, 0.0)];
    assert_eq!(probe_point(&three), Some([2.0, 2.0, 0.0]));
    assert_eq!(probe_point(&[]), None);
    let e = PlaneEdge { body: "b1".into(), probe: [3.0, 2.0, 3.0], poly: Vec::new() };
    assert_eq!(
        e.source(),
        json!({"kind": "edge", "body": "b1", "sel": {"kind": "edge", "by": "nearest", "point": [3.0, 2.0, 3.0]}})
    );
}

#[test]
fn a_pick_finds_the_nearest_edge_and_the_chain_walks_its_loop_clicked_first() {
    let pl = plane();
    let found = edges(&pl, &box_lines(&pl), false);
    assert_eq!(pick_plane_edge(&found, DVec2::new(8.0, 0.3), 0.5), Some(0));
    assert_eq!(pick_plane_edge(&found, DVec2::new(8.0, 3.0), 0.5), None);
    let chain = plane_edge_chain(&found, 3, EDGE_JOIN_TOL);
    assert_eq!(chain[0], 3);
    let mut sorted = chain.clone();
    sorted.sort();
    assert_eq!(sorted, [0, 1, 2, 3, 4]);
}

#[test]
fn a_closed_edge_is_its_own_chain_and_a_junction_answers_with_the_clicked_edge() {
    let ring: Vec<DVec2> =
        (0..=12).map(|i| i as f64 * 30f64.to_radians()).map(|t| DVec2::new(t.cos(), t.sin()) * 3.0).collect();
    let e = |poly: Vec<DVec2>| PlaneEdge { body: "b1".into(), probe: [0.0; 3], poly };
    let lines = vec![
        e(ring),
        e(vec![DVec2::new(10.0, 0.0), DVec2::new(20.0, 0.0)]),
        e(vec![DVec2::new(20.0, 0.0), DVec2::new(20.0, 10.0)]),
        e(vec![DVec2::new(20.0, 0.0), DVec2::new(30.0, 0.0)]),
    ];
    assert_eq!(plane_edge_chain(&lines, 0, EDGE_JOIN_TOL), [0]);
    assert_eq!(plane_edge_chain(&lines, 1, EDGE_JOIN_TOL), [1]);
}

#[test]
fn the_face_and_hole_have_area_centers_but_only_open_edges_have_corners_and_middles() {
    let pl = plane();
    let lines = vec![
        world(&pl, &[(3., 1.), (4., 1.), (9., 1.)]),
        world(&pl, &[(6., 10.), (9., 1.)]),
        world(&pl, &[(6., 10.), (3., 1.)]),
        world(&pl, &[(5., 3.), (5.5, 3.5), (6., 3.), (5.5, 2.5), (5., 3.)]),
    ];
    let anchors = face_anchors(&edges(&pl, &lines, false));
    assert_eq!(anchors.len(), 8);
    let at = |x, y, label, priority| {
        assert!(anchors.iter().any(|c| c.p.distance(DVec2::new(x, y)) < 1e-5
            && c.label == Some(label)
            && c.priority == priority
            && c.r.is_none()));
    };
    for (x, y) in [(3., 1.), (9., 1.), (6., 10.)] {
        at(x, y, Name::FaceCorner, 76);
    }
    for (x, y) in [(6., 1.), (7.5, 5.5), (4.5, 5.5)] {
        at(x, y, Name::EdgeMidpoint, 72);
    }
    at(6., 4., Name::FaceCenter, 70);
    at(5.5, 3., Name::FaceCenter, 70);
}

#[test]
fn a_sampled_edge_chains_from_either_end_and_snaps_halfway_along_the_curve() {
    let pl = plane();
    let lines = vec![
        world(&pl, &[(4., 7.), (7., 11.), (7., 11.), (7., 20.)]),
        world(&pl, &[(13., 15.), (7., 20.)]),
        world(&pl, &[(4., 7.), (13., 15.)]),
    ];
    let found = edges(&pl, &lines, false);
    let mut walk = plane_edge_chain(&found, 0, EDGE_JOIN_TOL);
    walk.sort();
    assert_eq!(walk, [0, 1, 2]);
    let anchors = face_anchors(&found);
    assert_eq!(anchors.len(), 7);
    assert!(anchors.iter().any(|c| c.label == Some(Name::EdgeMidpoint) && c.p.distance(DVec2::new(7., 13.)) < 1e-5));
    assert!(anchors.iter().all(|c| c.p.distance(DVec2::new(7., 11.)) > 1e-5));
}

#[test]
fn open_paths_flat_seams_and_invalid_samples_have_no_center() {
    let pl = plane();
    let lines = vec![
        world(&pl, &[(4., 7.), (7., 11.), (7., 20.)]),
        world(&pl, &[(8., 6.), (12., 10.), (8., 6.)]),
        world(&pl, &[(8., 6.), (8., 6.)]),
        world(&pl, &[(2., 4.), (f64::NAN, 1.)]),
    ];
    let anchors = face_anchors(&edges(&pl, &lines, false));
    assert_eq!(anchors.iter().map(|c| c.kind).collect::<Vec<_>>(), [Kind::Endpoint, Kind::Endpoint, Kind::Midpoint]);
}

#[test]
fn pointer_tab_and_drag_reach_face_anchors_without_creating_relations() {
    use crate::sketch::{add_sketch, point_entry::Field, snap::Snap, Editor, Tool};
    let mut doc = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut doc, json!("XY")).unwrap();
    let mut e = Editor::open(&doc, "sketch1").unwrap();
    e.plane = plane();
    e.entities = vec![json!({"id":"p1","type":"point","x":32,"y":14})];
    e.resolve(false);
    let a = DVec2::new(3., 5.);
    let b = DVec2::new(17., 11.);
    let mid = (a + b) / 2.;
    e.face_anchors = face_anchors(&[PlaneEdge { body: "b1".into(), probe: [0.; 3], poly: vec![a, b] }]);
    e.arm(Tool::Line);
    let raw = mid + DVec2::new(0.12, -0.15);
    e.hover(raw, 10.);
    let expected = Snap { kind: Kind::Midpoint, label: Some(Name::EdgeMidpoint), ..Snap::free(mid) };
    assert_eq!(e.cursor.as_ref(), Some(&expected));
    assert!(e.arrow_key(Field::X, 1., true, false));
    assert!(e.tab_key(false));
    assert_eq!(e.cursor.as_ref(), Some(&expected));
    e.arm(Tool::Select);
    assert!(!e.drag_start(a, 0.1));
    assert!(e.drag_start(DVec2::new(32., 14.), 0.1));
    e.drag_snapped(raw, 10., false);
    assert_eq!(e.cursor.as_ref(), Some(&expected));
    e.drag_snapped(raw, 10., true);
    assert_eq!(e.cursor, Some(Snap::free(raw)));
    assert!(e.constraints.is_empty());
}

#[test]
fn touching_outlines_keep_their_centers_even_with_a_spur_and_a_closed_hole() {
    let pl = plane();
    let lines = vec![
        world(&pl, &[(9., 3.), (6., 12.)]),
        world(&pl, &[(3., 3.), (1., 9.)]),
        world(&pl, &[(9., 3.), (3., 3.)]),
        world(&pl, &[(3., 3.), (6., 12.)]),
        world(&pl, &[(3., 3.), (3., -3.)]),
        world(&pl, &[(3., 3.), (-3., 3.)]),
        world(&pl, &[(3., -3.), (-3., 3.)]),
        world(&pl, &[(5., 5.), (6., 6.), (7., 5.), (6., 4.), (5., 5.)]),
    ];
    let mut found = edges(&pl, &lines, false);
    for _ in 0..2 {
        let centers: Vec<_> =
            face_anchors(&found).into_iter().filter(|c| c.kind == Kind::Center).map(|c| c.p).collect();
        assert_eq!(centers.len(), 3);
        for p in [DVec2::new(6., 6.), DVec2::new(1., 1.), DVec2::new(6., 5.)] {
            assert!(centers.iter().any(|q| q.distance(p) < 1e-5));
        }
        found.reverse();
    }
}
