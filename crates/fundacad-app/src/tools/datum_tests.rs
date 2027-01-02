use super::*;

fn face(face: u32, point: [f32; 3], normal: [f32; 3]) -> Pick {
    Pick::Face { body: "b1".into(), face, point, normal }
}

fn edge(edge: u32, mid: [f32; 3], dir: Option<[f32; 3]>) -> Pick {
    Pick::Edge { body: "b1".into(), edge, mid, dir }
}

fn origin(id: &str) -> Pick {
    Pick::Plane { id: id.into() }
}

fn begun(tool: &str, picks: Vec<Pick>) -> Start {
    start(tool, &Selection { picks }).unwrap()
}

#[test]
fn every_tool_starts_with_nothing_and_asks_for_its_first_pick() {
    for (tool, words) in [
        ("midplane", "tool.datum.midFirst"),
        ("plane-two-edges", "tool.datum.edgeFirst"),
        ("plane-normal-edge", "tool.datum.normalEdge"),
        ("plane-angle", "tool.datum.angleHinge"),
        ("datum-axis-edge", "tool.datum.axisEdge"),
        ("axis-cylinder", "tool.datum.cylinder"),
        ("axis-planes", "tool.datum.planesFirst"),
    ] {
        let s = begun(tool, vec![]);
        let arm = s.arm().unwrap();
        assert!(follows(&s.feature, arm.field), "{tool}");
        assert_eq!(ask(&s.feature, &arm), Some(words));
    }
}

#[test]
fn a_part_of_the_picks_is_kept_and_the_rest_asked_for() {
    let straight = edge(4, [1.0, 2.0, 3.0], Some([1.0, 0.0, 0.0]));
    let s = begun("plane-angle", vec![origin("XZ")]);
    assert_eq!(s.feature["through"]["from"], json!({"plane": "XZ"}));
    assert_eq!(s.arm(), Some(EDGE));
    let s = begun("plane-angle", vec![edge(3, [0.0; 3], None), straight.clone()]);
    assert_eq!(s.feature["through"]["edge"], straight.selector().unwrap(), "the curved edge is no hinge");
    assert_eq!(s.arm(), Some(FROM));
    let s = begun("midplane", vec![face(1, [0.0, 0.0, 4.0], [0.0, 0.0, 1.0])]);
    assert_eq!(ask(&s.feature, &s.arm().unwrap()), Some("tool.datum.midSecond"));
    let s = begun("plane-two-edges", vec![straight, edge(5, [1.0, 9.0, 3.0], Some([1.0, 0.0, 0.0]))]);
    assert_eq!(s.arm(), None);
}

#[test]
fn esc_goes_back_to_the_pick_before_and_not_past_the_first() {
    let s = begun("midplane", vec![origin("XY")]);
    let mut doc = Doc::new();
    let mut f = s.feature;
    f["id"] = json!("f1");
    doc.insert("features".into(), json!([f]));
    assert_eq!(before(&doc, "f1", &PLANES, &PLANES[1]), Some(PLANES[0]));
    assert_eq!(before(&doc, "f1", &PLANES, &PLANES[0]), None);
}

const X: DVec3 = DVec3::X;
const Y: DVec3 = DVec3::Y;
const Z: DVec3 = DVec3::Z;

fn of(tool: &str, on: &[Lies]) -> Result<Made, &'static str> {
    made(&begun(tool, vec![]).feature, on)
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-9
}

#[test]
fn the_datum_lies_where_its_references_put_it() {
    let at = DVec3::new(5.0, 6.0, 2.0);
    let Ok(Made::Plane(o, n)) = of("midplane", &[Lies::Plane(at, Z), Lies::Plane(at + Z * 8.0, -Z)]) else { panic!() };
    assert!(near(o, at + Z * 4.0) && near(n, Z), "{o} {n}");
    let Ok(Made::Plane(o, n)) = of("midplane", &[Lies::Plane(Z, Z), Lies::Plane(X, X)]) else { panic!() };
    assert!((o - (X + Z)).dot(n).abs() < 1e-9 && n.dot(X).abs().max(n.dot(Z).abs()) < 0.71, "{o} {n}");
    let Ok(Made::Plane(o, n)) = of("plane-angle", &[Lies::Line(at, X), Lies::Plane(DVec3::ZERO, Z)]) else { panic!() };
    assert!(near(o, at) && near(n, (Z - Y).normalize()), "{n}");
    let Ok(Made::Axis(o, d)) = of("axis-planes", &[Lies::Plane(Z * 3.0, Z), Lies::Plane(X * 2.0, X)]) else { panic!() };
    assert!(near(o - Y * o.y, X * 2.0 + Z * 3.0) && near(d, Y), "{o} {d}");
}

#[test]
fn references_that_give_no_datum_say_so() {
    let line = |at: DVec3, dir: DVec3| Lies::Line(at, dir);
    assert_eq!(of("plane-two-edges", &[line(X, X), line(X * 9.0, X)]), Err("tool.datum.edgesInLine"));
    assert_eq!(of("plane-two-edges", &[line(Z, X), line(X, Y)]), Err("tool.datum.edgesApart"));
    let turned = |deg: f64, to: DVec3| (X * deg.to_radians().cos() + to * deg.to_radians().sin()).normalize();
    assert_eq!(of("plane-two-edges", &[line(Y, X), line(Z * 10.0, turned(0.03, Y))]), Err("tool.datum.edgesApart"));
    assert!(of("plane-two-edges", &[line(DVec3::ZERO, X), line(Z * 10.0, turned(0.03, Z))]).is_ok(), "one plane");
    assert_eq!(of("plane-angle", &[line(X, Z), Lies::Plane(X, Z)]), Err("tool.datum.angleSquare"));
    assert_eq!(of("axis-planes", &[Lies::Plane(X, Z), Lies::Plane(Z, Z)]), Err("tool.datum.planesRefused"));
}
