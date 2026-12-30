use glam::{DVec2, Vec3};
use serde_json::{json, Value};

use crate::sketch::plane_edges::{plane_edges, BodyEdges};
use crate::sketch::{add_sketch, Editor};

/// A face of 40 by 20 whose corner is off the origin, with a square hole, turned by 25 degrees.
fn at(x: f64, y: f64) -> DVec2 {
    DVec2::new(30.0, -12.0) + DVec2::from_angle(25f64.to_radians()).rotate(DVec2::new(x, y))
}

fn ring(corners: [(f64, f64); 4]) -> Vec<Vec<Vec3>> {
    let p = |(x, y)| at(x, y).as_vec2().extend(7.0);
    (0..4).map(|i| vec![p(corners[i]), p(corners[(i + 1) % 4])]).collect()
}

fn line(a: (f64, f64), b: (f64, f64)) -> Value {
    let (a, b) = (at(a.0, a.1), at(b.0, b.1));
    json!({"id": format!("l{a}{b}"), "type": "line", "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y})
}

fn divides(on_face: bool, shapes: &[Value]) -> bool {
    let mut plane = json!({"origin": [0.0, 0.0, 7.0], "normal": [0.0, 0.0, 1.0], "xdir": [1.0, 0.0, 0.0]});
    if on_face {
        plane["face"] = json!({"kind": "face", "by": "nearest", "point": [30.0, -12.0, 7.0], "body": "body1"});
    }
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    let id = add_sketch(&mut d, plane).unwrap();
    let mut e = Editor::open(&d, &id).unwrap();
    e.entities = shapes.to_vec();
    e.resolve(false);
    let mut lines = ring([(0., 0.), (40., 0.), (40., 20.), (0., 20.)]);
    lines.extend(ring([(10., 5.), (20., 5.), (20., 15.), (10., 15.)]));
    let bodies = [("body1", lines.as_slice()), ("body2", &[])];
    let bodies = bodies.into_iter().map(|(id, lines)| BodyEdges { id, lines, mesh: false });
    e.plane_edges = plane_edges(bodies, &e.plane, 50.0);
    e.divides_face(&d)
}

#[test]
fn only_open_curves_that_cross_the_face_divide_it() {
    let across = line((30., -5.), (30., 25.));
    assert!(divides(true, &[across.clone()]));
    assert!(divides(true, &[line((30., 0.), (30., 20.))]), "from edge to edge");
    assert!(divides(true, &[line((15., -1.), (15., 5.)), line((15., 15.), (15., 21.))]), "through the hole");
    assert!(!divides(false, &[across.clone()]), "not on a face");
    assert!(!divides(true, &[line((30., -5.), (30., 12.))]), "ends inside it");
    assert!(!divides(true, &[line((15., 4.), (15., 16.))]), "crosses the hole only");
    assert!(!divides(true, &[line((50., -5.), (50., 25.))]), "beside it");
    let mut guide = across.clone();
    guide["construction"] = json!(true);
    assert!(!divides(true, &[guide]));
    let circle = json!({"id": "c", "type": "circle", "x": at(30., 10.).x, "y": at(30., 10.).y, "radius": 3.0});
    assert!(!divides(true, &[across, circle]), "a closed area is a profile");
}
