//! A flat face ringed by fillets or chamfers moves as a direct edit: the blends come off, the face is pushed and
//! the same blends go back on, so they follow the face at the size they had.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use opencascade::primitives::{Shape, SurfaceType};
use serde_json::{json, Value};

const SIDE: f64 = 20.0;
const TOP: f64 = SIDE / 2.0;

fn top_edges() -> Vec<Value> {
    [[0.0, TOP], [0.0, -TOP], [TOP, 0.0], [-TOP, 0.0]]
        .iter()
        .map(|[x, y]| json!({"kind": "edge", "by": "nearest", "point": [x, y, TOP]}))
        .collect()
}

fn cube_with(blend: Value) -> Vec<Value> {
    vec![json!({"id": "cube", "type": "box", "length": SIDE, "width": SIDE, "height": SIDE}), blend]
}

fn filleted(r: f64) -> Vec<Value> {
    cube_with(json!({"id": "round", "type": "fillet", "radius": r, "edges": top_edges()}))
}

fn chamfered(d: f64) -> Vec<Value> {
    cube_with(json!({"id": "bevel", "type": "chamfer", "distance": d, "edges": top_edges()}))
}

/// The press-pull a drag on the top face adds, its face tracked as the viewport writes it.
fn dragged(mut features: Vec<Value>, distance: f64) -> Value {
    features.push(json!({"id": "pp1", "type": "press-pull",
        "face": {"kind": "face", "by": "tracked", "point": [1.0, 1.0, TOP], "normal": [0.0, 0.0, 1.0]},
        "distance": distance, "operation": if distance < 0.0 { "cut" } else { "join" }, "body": "body1",
        "keepBlends": true}));
    json!({"parameters": {}, "features": features})
}

fn build(raw: &Value) -> Shape {
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    let r: Rebuild = builder::rebuild(&doc, raw, &NoWatch).expect("not cancelled");
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let shape = r.bodies[0].shape.clone();
    assert!(shape.is_valid().unwrap_or(false), "the body is valid");
    assert_eq!(kernel::count(&shape, Kind::Solid), 1);
    shape
}

/// The faces a blend left: curved ones, or flat ones square to no axis.
fn blend_faces(shape: &Shape) -> Vec<Shape> {
    kernel::subshapes(shape, Kind::Face)
        .into_iter()
        .filter(|f| {
            let face = f.as_face().expect("a face");
            if face.surface_type() != SurfaceType::Plane {
                return true;
            }
            let n = kernel::face_normal_mid(f).expect("a normal");
            n.iter().filter(|c| c.abs() > 1e-6).count() > 1
        })
        .collect()
}

/// Each blend face's height, from the top of the body down, and their total area.
fn blend_profile(shape: &Shape) -> (Vec<(f64, f64)>, f64) {
    let faces = blend_faces(shape);
    let spans = faces
        .iter()
        .map(|f| {
            let b = kernel::bbox(f).expect("a box");
            (b[5], b[5] - b[2])
        })
        .collect();
    (spans, faces.iter().map(kernel::area).sum())
}

fn check_follows(features: Vec<Value>, size: f64, d: f64) {
    let before = build(&json!({"parameters": {}, "features": features.clone()}));
    let after = build(&dragged(features, d));
    let (b0, b1) = (kernel::bbox(&before).unwrap(), kernel::bbox(&after).unwrap());
    assert!((b1[5] - (TOP + d)).abs() < 1e-6, "top at {}", b1[5]);
    for i in [0, 1, 3, 4] {
        assert!((b1[i] - b0[i]).abs() < 1e-6, "the sides stay: {b0:?} to {b1:?}");
    }
    let grown = kernel::volume(&after) - kernel::volume(&before);
    assert!((grown - SIDE * SIDE * d).abs() < 1e-3, "the whole section moves: {grown}");
    let ((spans0, area0), (spans1, area1)) = (blend_profile(&before), blend_profile(&after));
    assert_eq!(spans0.len(), spans1.len(), "as many blend faces");
    assert!((area0 - area1).abs() < 1e-4, "the blends keep their area: {area0} to {area1}");
    for (top, span) in spans1 {
        assert!((top - (TOP + d)).abs() < 1e-6, "a blend stayed behind at {top}");
        assert!((span - size).abs() < 1e-6, "a blend {span} high, not {size}");
    }
}

#[test]
fn pulling_a_filleted_face_carries_the_fillets_at_their_radius() {
    check_follows(filleted(2.0), 2.0, 5.0);
}

#[test]
fn pushing_a_filleted_face_in_carries_the_fillets_down() {
    check_follows(filleted(2.0), 2.0, -6.0);
}

#[test]
fn pulling_a_chamfered_face_keeps_the_chamfer_size() {
    check_follows(chamfered(1.5), 1.5, 4.0);
}

/// The push is a feature: the cube grown upstream regenerates it with the fillets still following.
#[test]
fn the_push_regenerates_after_an_upstream_edit() {
    let mut features = filleted(2.0);
    features[0]["height"] = json!("h");
    let mut raw = dragged(features, 5.0);
    for h in [SIDE, 24.0] {
        raw["parameters"] = json!({"h": h});
        let shape = build(&raw);
        let top = kernel::bbox(&shape).unwrap()[5];
        assert!((top - (h / 2.0 + 5.0)).abs() < 1e-6, "{h}: top at {top}");
        let (spans, _) = blend_profile(&shape);
        assert!(spans.iter().all(|(t, s)| (t - top).abs() < 1e-6 && (s - 2.0).abs() < 1e-6), "{h}: {spans:?}");
    }
}

fn press_pull(features: Vec<Value>, faces: Value, distance: f64, keep: bool) -> Value {
    let mut features = features;
    features.push(json!({"id": "pp1", "type": "press-pull", "face": faces, "distance": distance,
        "operation": "join", "body": "body1", "keepBlends": keep}));
    json!({"parameters": {}, "features": features})
}

fn tracked(p: [f64; 3], n: [f64; 3]) -> Value {
    json!({"kind": "face", "by": "tracked", "point": p, "normal": n})
}

/// The radius of each cylindrical face and how high it reaches.
fn cylinders(shape: &Shape) -> Vec<(f64, f64)> {
    kernel::subshapes(shape, Kind::Face)
        .iter()
        .filter_map(|f| Some((f.as_face()?.cylinder_radius()?, kernel::bbox(f)?[5])))
        .collect()
}

/// A bar whose flat top meets one side at 120 degrees and the other at 60, both top edges filleted.
#[test]
fn a_fillet_on_a_slanted_wall_keeps_its_radius() {
    let lean = 10.0 / 60f64.to_radians().tan();
    let corners = [[0.0, 0.0], [30.0, 0.0], [30.0 + lean, 10.0], [lean, 10.0]];
    let lines: Vec<Value> = (0..4)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            json!({"type": "line", "id": format!("l{i}"), "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]})
        })
        .collect();
    let features = vec![
        json!({"id": "sk", "type": "sketch", "plane": "XZ", "entities": lines}),
        json!({"id": "bar", "type": "extrude", "sketch": "sk", "distance": 20, "symmetric": true, "operation": "new"}),
        json!({"id": "round", "type": "fillet", "radius": 2.0, "edges": [
            {"kind": "edge", "by": "nearest", "point": [lean, 0.0, 10.0]},
            {"kind": "edge", "by": "nearest", "point": [30.0 + lean, 0.0, 10.0]}]}),
    ];
    let before = build(&json!({"parameters": {}, "features": features.clone()}));
    assert!((kernel::bbox(&before).unwrap()[5] - 10.0).abs() < 1e-6, "the top sits at 10");
    let after = build(&press_pull(features, tracked([15.0, 0.0, 10.0], [0.0, 0.0, 1.0]), 4.0, true));
    assert!((kernel::bbox(&after).unwrap()[5] - 14.0).abs() < 1e-6);
    let rounds = cylinders(&after);
    assert_eq!(rounds.len(), 2, "{rounds:?}");
    for (r, top) in rounds {
        assert!((r - 2.0).abs() < 1e-6, "a fillet of radius {r}");
        assert!((top - 14.0).abs() < 1e-6, "a fillet stayed behind at {top}");
    }
}

/// The round ends of a slot are tangent to its flat sides but no fillet made them, so they are not carried.
#[test]
fn a_tangent_design_cylinder_is_not_a_fillet() {
    let features = vec![
        json!({"id": "sk", "type": "sketch", "plane": "XY", "entities": [
            {"type": "slot", "id": "s", "x1": -10, "y1": 0, "x2": 10, "y2": 0, "width": 10}]}),
        json!({"id": "bar", "type": "extrude", "sketch": "sk", "distance": 10, "operation": "new"}),
    ];
    let side = tracked([0.0, 5.0, 5.0], [0.0, 1.0, 0.0]);
    let kept = build(&press_pull(features.clone(), side.clone(), 3.0, true));
    let plain = build(&press_pull(features, side, 3.0, false));
    assert!((kernel::volume(&kept) - kernel::volume(&plain)).abs() < 1e-6);
    assert_eq!(kernel::count(&kept, Kind::Face), kernel::count(&plain, Kind::Face));
    assert_eq!(cylinders(&kept).len(), cylinders(&plain).len());
}

/// Two faces in one press-pull each carry their own fillets.
#[test]
fn two_faces_pushed_at_once_both_carry_their_fillets() {
    let mut edges = top_edges();
    edges.extend(top_edges().into_iter().map(|mut e| {
        e["point"][2] = json!(-TOP);
        e
    }));
    let features = cube_with(json!({"id": "round", "type": "fillet", "radius": 2.0, "edges": edges}));
    let faces = json!([tracked([1.0, 1.0, TOP], [0.0, 0.0, 1.0]), tracked([1.0, 1.0, -TOP], [0.0, 0.0, -1.0])]);
    let before = build(&json!({"parameters": {}, "features": features.clone()}));
    let after = build(&press_pull(features, faces, 3.0, true));
    let b = kernel::bbox(&after).unwrap();
    assert!((b[2] + TOP + 3.0).abs() < 1e-6 && (b[5] - TOP - 3.0).abs() < 1e-6, "{b:?}");
    let grown = kernel::volume(&after) - kernel::volume(&before);
    assert!((grown - SIDE * SIDE * 6.0).abs() < 1e-3, "the whole section moves: {grown}");
    let rounds = cylinders(&after);
    assert_eq!(rounds.len(), 8, "{rounds:?}");
    for (r, top) in rounds {
        assert!((r - 2.0).abs() < 1e-6, "a fillet of radius {r}");
        assert!((top.abs() - (TOP + 3.0)).abs() < 1e-6 || (top - (-TOP - 1.0)).abs() < 1e-6, "a fillet at {top}");
    }
}

/// Fillets on two sides of the top and chamfers on the other two.
fn mixed_ring() -> Vec<Value> {
    let edges = top_edges();
    let mut features = cube_with(json!({"id": "round", "type": "fillet", "radius": 2.0, "edges": edges[..2]}));
    features.push(json!({"id": "bevel", "type": "chamfer", "distance": 1.5, "edges": edges[2..]}));
    features
}

/// The cube with all its edges rounded.
fn rounded_all_over() -> Vec<Value> {
    let side = [[TOP, TOP], [TOP, -TOP], [-TOP, TOP], [-TOP, -TOP]];
    let edges: Vec<Value> = (0..3)
        .flat_map(|axis| {
            side.map(|[a, b]| {
                if axis == 0 {
                    [0.0, a, b]
                } else if axis == 1 {
                    [a, 0.0, b]
                } else {
                    [a, b, 0.0]
                }
            })
        })
        .map(|p| json!({"kind": "edge", "by": "nearest", "point": p}))
        .collect();
    cube_with(json!({"id": "round", "type": "fillet", "radius": 2.0, "edges": edges}))
}

fn lifted(features: Vec<Value>, distance: f64) -> Value {
    let mut raw = dragged(features, distance);
    let last = raw["features"].as_array_mut().and_then(|f| f.last_mut()).expect("the press-pull");
    last["liftBlends"] = json!(true);
    raw
}

/// The body moved `d` at the top has the blends it had, at their size, and `section` more of it per mm.
fn check_lifted(features: Vec<Value>, section: f64, d: f64) {
    let before = build(&json!({"parameters": {}, "features": features.clone()}));
    let after = build(&lifted(features, d));
    let (b0, b1) = (kernel::bbox(&before).unwrap(), kernel::bbox(&after).unwrap());
    assert!((b1[5] - (TOP + d)).abs() < 1e-6, "top at {}", b1[5]);
    assert!((0..5).all(|i| (b1[i] - b0[i]).abs() < 1e-6), "the rest stays: {b0:?} to {b1:?}");
    let grown = kernel::volume(&after) - kernel::volume(&before);
    assert!((grown - section * d).abs() < 1e-3, "the whole section moves: {grown}");
    assert_eq!(kernel::count(&after, Kind::Face), kernel::count(&before, Kind::Face), "the walls stay whole");
    let level = |s: &Shape, z: f64| {
        let mut out: Vec<[i64; 2]> = blend_faces(s)
            .iter()
            .filter_map(|f| Some((kernel::bbox(f)?, kernel::area(f))))
            .filter(|(b, _)| (b[5] - z).abs() < 1e-6)
            .map(|(b, area)| [((b[5] - b[2]) * 1e4).round() as i64, (area * 1e3).round() as i64])
            .collect();
        out.sort();
        out
    };
    assert!(!level(&before, TOP).is_empty());
    assert_eq!(level(&before, TOP), level(&after, TOP + d), "a blend changed or stayed behind");
}

#[test]
fn a_ring_of_fillets_and_chamfers_moves_with_the_face() {
    // The chamfers run on over the ends of the fillets and down the four upright edges.
    let section = SIDE * SIDE - 4.0 * 1.5 * 1.5 / 2.0;
    check_lifted(mixed_ring(), section, 5.0);
    check_lifted(mixed_ring(), section, -6.0);
}

#[test]
fn a_box_rounded_all_over_grows_and_shrinks_with_its_rounds() {
    let section = SIDE * SIDE - (4.0 - std::f64::consts::PI) * 4.0;
    check_lifted(rounded_all_over(), section, 5.0);
    check_lifted(rounded_all_over(), section, -7.5);
}

/// Past the straight walls there is nothing left to shrink.
#[test]
fn a_push_through_the_blends_at_the_other_end_does_not_lift() {
    let raw = lifted(rounded_all_over(), -17.0);
    let mut plain = raw.clone();
    plain["features"][2].as_object_mut().unwrap().remove("liftBlends");
    assert!((kernel::volume(&build(&raw)) - kernel::volume(&build(&plain))).abs() < 1e-6);
}

#[test]
fn two_faces_of_a_box_rounded_all_over_move_at_once() {
    let faces = json!([tracked([1.0, 1.0, TOP], [0.0, 0.0, 1.0]), tracked([TOP, 1.0, 1.0], [1.0, 0.0, 0.0])]);
    let mut raw = press_pull(rounded_all_over(), faces, 3.0, true);
    raw["features"][2]["liftBlends"] = json!(true);
    let shape = build(&raw);
    let b = kernel::bbox(&shape).unwrap();
    assert!((b[3] - TOP - 3.0).abs() < 1e-6 && (b[5] - TOP - 3.0).abs() < 1e-6, "{b:?}");
    let rounds = cylinders(&shape);
    assert_eq!(rounds.len(), 12, "{rounds:?}");
    assert!(rounds.iter().all(|(r, _)| (r - 2.0).abs() < 1e-6), "{rounds:?}");
}

/// The body `features` build, as a file would bring it in.
fn imported(features: Vec<Value>) -> Vec<Value> {
    let shape = build(&json!({"parameters": {}, "features": features}));
    from_file(&shape, "step")
}

fn from_file(shape: &Shape, format: &str) -> Vec<Value> {
    use base64::Engine;
    let text =
        shape.to_brep_text(Default::default(), &opencascade::progress::ProgressRange::detached()).expect("a brep");
    let from = text.find("CASCADE").expect("the header");
    let data = base64::engine::general_purpose::STANDARD.encode(&text[from..]);
    vec![json!({"id": "imp", "type": "import", "name": "part", "format": format, "brep": data})]
}

#[test]
fn a_small_facet_of_a_sewn_mesh_can_be_pulled_either_way() {
    // A toothed disk, two triangles per flank and a fan on each end.
    const N: u32 = 304;
    let mut pos = vec![3., -2., 4., 3., -2., 5.];
    let mut idx = Vec::new();
    for i in 0..N {
        let a = std::f64::consts::TAU * f64::from(i) / f64::from(N);
        let r = 18. + 0.3 * f64::from(i % 2);
        for z in [4., 5.] {
            pos.extend([3. + r * a.cos(), -2. + r * a.sin(), z]);
        }
        let (p, q) = (2 + 2 * i, 2 + 2 * ((i + 1) % N));
        idx.extend([0, q, p, 1, p + 1, q + 1, p, q, q + 1, p, q + 1, p + 1]);
    }
    let mesh = fundacad_geom::import::mesh::sew_triangles(&pos, &idx).map_err(String::from).unwrap();
    assert_eq!(kernel::count(&mesh, Kind::Face), N as usize + 2);
    let pick =
        tracked([(pos[6] + pos[12]) * 0.5, (pos[7] + pos[13]) * 0.5, 4.5], [pos[13] - pos[7], pos[6] - pos[12], 0.]);
    let mut raw = press_pull(from_file(&mesh, "stl"), pick, 0.05, true);
    let doc: CadDocument = serde_json::from_value(raw.clone()).unwrap();
    let old = builder::rebuild(&doc, &raw, &NoWatch).unwrap();
    assert!(format!("{:?}", old.errors).contains("single mesh facet"));
    let before = kernel::volume(&mesh);
    raw["features"][1]["allowFacets"] = json!(true);
    for d in [0.05, -0.05] {
        raw["features"][1]["distance"] = json!(d);
        raw["features"][1]["operation"] = json!(if d > 0. { "join" } else { "cut" });
        let change = kernel::volume(&build(&raw)) - before;
        let area = (pos[13] - pos[7]).hypot(pos[6] - pos[12]);
        assert!((change - d * area).abs() < 0.003, "{change} for {d}");
    }
}

fn read(features: Vec<Value>, distance: f64) -> Value {
    let mut raw = lifted(features, distance);
    raw["features"].as_array_mut().and_then(|f| f.last_mut()).expect("the press-pull")["readBlends"] = json!(true);
    raw
}

#[test]
fn the_fillets_of_an_imported_body_move_with_the_face() {
    for (make, d) in [(filleted as fn(f64) -> Vec<Value>, 5.0), (filleted, -6.0), (|_| rounded_all_over(), 5.0)] {
        let here = build(&lifted(make(2.0), d));
        let there = build(&read(imported(make(2.0)), d));
        assert!((kernel::volume(&here) - kernel::volume(&there)).abs() < 1e-3, "{d}");
        assert_eq!(cylinders(&here).len(), cylinders(&there).len());
        assert_eq!(kernel::count(&here, Kind::Face), kernel::count(&there, Kind::Face));
    }
    let old = build(&lifted(imported(filleted(2.0)), 5.0));
    assert!(
        kernel::volume(&old) < kernel::volume(&build(&lifted(filleted(2.0), 5.0))) - 1.0,
        "saved before, as before"
    );
}

/// A second pull finds the rounds the first one put back, and a slot's round ends stay design geometry.
#[test]
fn an_imported_body_is_pulled_again_and_keeps_its_slot_ends() {
    let mut twice = read(imported(filleted(2.0)), 5.0);
    let mut next = twice["features"][1].clone();
    next["id"] = json!("pp2");
    next["face"]["point"][2] = json!(TOP + 5.0);
    twice["features"].as_array_mut().unwrap().push(next);
    let want = build(&lifted(filleted(2.0), 10.0));
    assert!((kernel::volume(&build(&twice)) - kernel::volume(&want)).abs() < 1e-3);

    let slot = vec![
        json!({"id": "sk", "type": "sketch", "plane": "XY", "entities": [
            {"type": "slot", "id": "s", "x1": -10, "y1": 0, "x2": 10, "y2": 0, "width": 10}]}),
        json!({"id": "bar", "type": "extrude", "sketch": "sk", "distance": 10, "operation": "new"}),
    ];
    let side = tracked([0.0, 5.0, 5.0], [0.0, 1.0, 0.0]);
    let plain = build(&press_pull(slot.clone(), side.clone(), 3.0, false));
    let mut raw = press_pull(imported(slot), side, 3.0, true);
    raw["features"][1]["readBlends"] = json!(true);
    assert!((kernel::volume(&build(&raw)) - kernel::volume(&plain)).abs() < 1e-6);
}

/// Press-pulls saved before blends were lifted build as they did.
#[test]
fn a_mixed_ring_without_the_lift_is_pushed_inside_its_blends() {
    let top = tracked([1.0, 1.0, TOP], [0.0, 0.0, 1.0]);
    let kept = build(&press_pull(mixed_ring(), top.clone(), 5.0, true));
    let plain = build(&press_pull(mixed_ring(), top, 5.0, false));
    assert!((kernel::volume(&kept) - kernel::volume(&plain)).abs() < 1e-6);
    assert_eq!(kernel::count(&kept, Kind::Face), kernel::count(&plain, Kind::Face));
}

/// The offset face stretches the fillet and owns it from then on, it stays a fillet of the file.
#[test]
fn an_imported_fillet_stretched_by_an_offset_face_still_moves() {
    let round = json!({"id": "round", "type": "fillet", "radius": 2.0, "edges": &top_edges()[..1]});
    let mut features = imported(cube_with(round));
    features.push(json!({"id": "off", "type": "offsetFace", "faces": tracked([TOP, 0.0, 0.0], [1.0, 0.0, 0.0]),
        "distance": 2.0, "body": "body1"}));
    let after = build(&read(features, 5.0));
    let rounds = cylinders(&after);
    assert_eq!(rounds.len(), 1, "{rounds:?}");
    assert!((rounds[0].1 - (TOP + 5.0)).abs() < 1e-6, "the fillet stayed behind at {}", rounds[0].1);
}
