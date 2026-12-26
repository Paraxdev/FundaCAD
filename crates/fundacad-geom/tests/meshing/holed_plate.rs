//! A flat face with many holes is triangulated another way than one with few, both must give the same solid.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::mesh::{self, viewport_profile};
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};
use std::f64::consts::PI;

#[path = "../support/soup.rs"]
mod soup;

const DEPTH: f64 = 3.0;
const RADIUS: f64 = 2.4;
const SQUARE: f64 = 1.5;

/// A slanted plate off the origin with `round` round holes 0.2 mm apart and `square` square ones.
fn plate(round: usize, square: usize) -> (Value, f64) {
    let mut entities = vec![json!({"type": "rectangle", "id": "e0", "width": 64, "height": 44, "x": 30, "y": 20})];
    let spot = |i: usize| (4.0 + 5.0 * (i % 11) as f64, 4.0 + 5.0 * (i / 11) as f64);
    for i in 0..round + square {
        let (x, y) = spot(i);
        entities.push(if i < round {
            json!({"type": "circle", "id": format!("c{i}"), "x": x, "y": y, "radius": RADIUS})
        } else {
            json!({"type": "rectangle", "id": format!("s{i}"), "width": SQUARE, "height": SQUARE, "x": x, "y": y})
        });
    }
    let raw = json!({"features": [
        {"id": "sk", "type": "sketch", "entities": entities,
         "plane": {"origin": [17.3, -41.7, 23.9], "normal": [0.48, 0.6, 0.64], "xdir": [0.8, -0.6, -0.0375]}},
        {"id": "ex", "type": "extrude", "sketch": "sk", "distance": DEPTH, "operation": "new",
         "regions": [[17.3 - 0.8 - 0.3615, -41.7 + 0.6 - 0.53, 23.9 + 0.0375 + 0.768]]}]});
    let area = 64.0 * 44.0 - round as f64 * PI * RADIUS * RADIUS - square as f64 * SQUARE * SQUARE;
    (raw, area * DEPTH)
}

/// What the mesh holds more than the plate, all of it lost to the round holes, and its triangles.
fn excess(round: usize, square: usize) -> (f64, usize) {
    let (raw, exact) = plate(round, square);
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    let r = builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled");
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.bodies.len(), 1);
    assert!((r.bodies[0].shape.volume() - exact).abs() < 1e-6 * exact, "{round} and {square}: the solid itself");

    let view = mesh::body_payload(&r.bodies[0].shape, "body1", "plate", 0.1, viewport_profile(1));
    let label = format!("{round} round and {square} square holes");
    assert_eq!(view.indices.len() / 3, view.face_ids.len(), "{label}: one face id a triangle");
    assert_eq!(soup::flat_triangles(&view.positions, &view.indices).len(), 0, "{label}: triangles without area");
    assert_eq!(soup::open_sides(&view.positions, &view.indices), 0, "{label}: open sides");

    let at = |i: u32| [0, 1, 2].map(|k| f64::from(view.positions[i as usize * 3 + k]) - f64::from(view.positions[k]));
    let mesh: f64 = view
        .indices
        .chunks_exact(3)
        .map(|t| {
            let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
            (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum();
    (mesh - exact, view.face_ids.len())
}

#[test]
fn a_slanted_plate_meshes_to_the_same_solid_with_few_holes_and_with_many() {
    // Seven holes and the outline are the first eight wires that take the other way.
    for (round, square) in [(1, 0), (6, 0), (7, 0), (4, 2), (4, 3), (77, 0), (77, 11)] {
        let (got, triangles) = excess(round, square);
        // Two a side on every wall, and on both faces one for each corner and two for each hole, less two.
        let on_rounds = triangles - 12 - 20 * square - 4 * round;
        assert_eq!(on_rounds % (4 * round), 0, "{round} and {square} holes: {triangles} triangles");
        let sides = (on_rounds / (4 * round)) as f64;
        assert!(sides > 40.0, "{sides} sides a hole");
        let want = round as f64 * DEPTH * RADIUS * RADIUS * (PI - sides / 2.0 * (2.0 * PI / sides).sin());
        // Positions are single precision, up to 4 nm off over two sides of 2800 mm2.
        assert!((got - want).abs() < 0.02, "{round} and {square} holes: off by {got}, not {want}");
    }
}
