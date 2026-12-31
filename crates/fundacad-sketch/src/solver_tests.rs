use super::solver::*;

fn pt(id: &str, x: f64, y: f64) -> SPoint {
    SPoint { id: id.into(), x, y, fixed: false }
}

fn fixed(id: &str, x: f64, y: f64) -> SPoint {
    SPoint { id: id.into(), x, y, fixed: true }
}

fn line(id: &str, a: &str, b: &str) -> SLine {
    SLine { id: id.into(), p1: a.into(), p2: b.into() }
}

fn k(id: &str, c: SConstraint) -> Constraint {
    Constraint { id: id.into(), c }
}

#[test]
fn slanted_line_goes_horizontal_with_three_dof_left() {
    let r = solve_sketch(&SolveInput {
        points: vec![pt("a", 3.2, -1.7), pt("b", 11.9, 4.4)],
        lines: vec![line("l", "a", "b")],
        constraints: vec![k("k0", SConstraint::Horizontal { line: "l".into() })],
        ..Default::default()
    })
    .unwrap();
    assert!(r.ok);
    assert_eq!(r.dof, 3);
    let (a, b) = (r.points["a"], r.points["b"]);
    assert!((a.1 - b.1).abs() < 1e-9, "{a:?} {b:?}");
}

#[test]
fn distance_from_a_fixed_point_holds() {
    let r = solve_sketch(&SolveInput {
        points: vec![fixed("a", -2.5, 7.1), pt("b", 4.0, 1.3)],
        lines: vec![line("l", "a", "b")],
        constraints: vec![
            k("k0", SConstraint::Distance { a: "a".into(), b: "b".into(), value: 12.25 }),
            k("k1", SConstraint::Vertical { line: "l".into() }),
        ],
        ..Default::default()
    })
    .unwrap();
    assert!(r.ok);
    assert_eq!(r.dof, 0);
    let b = r.points["b"];
    assert!((b.0 + 2.5).abs() < 1e-9);
    assert!(((b.1 - 7.1).abs() - 12.25).abs() < 1e-9);
}

#[test]
fn a_repeated_constraint_is_reported_redundant() {
    let r = solve_sketch(&SolveInput {
        points: vec![pt("a", 1.4, 2.2), pt("b", 8.3, 3.9)],
        lines: vec![line("l", "a", "b")],
        constraints: vec![
            k("k0", SConstraint::Horizontal { line: "l".into() }),
            k("k1", SConstraint::Horizontal { line: "l".into() }),
        ],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(r.dof, 3);
    assert!(!r.redundant.is_empty(), "{r:?}");
}

#[test]
fn conflicting_dimensions_are_named() {
    let r = solve_sketch(&SolveInput {
        points: vec![fixed("a", 0.7, -3.1), pt("b", 6.2, 2.4)],
        constraints: vec![
            k("k0", SConstraint::Distance { a: "a".into(), b: "b".into(), value: 5.0 }),
            k("k1", SConstraint::Distance { a: "a".into(), b: "b".into(), value: 9.0 }),
        ],
        ..Default::default()
    })
    .unwrap();
    assert!(!r.ok);
    assert!(r.conflicts.contains(&"k0".to_string()) || r.conflicts.contains(&"k1".to_string()), "{r:?}");
}

#[test]
fn drag_moves_the_free_end_the_least() {
    let r = solve_sketch(&SolveInput {
        points: vec![fixed("a", 2.0, 1.5), pt("b", 9.0, 4.0)],
        lines: vec![line("l", "a", "b")],
        constraints: vec![k("k0", SConstraint::Distance { a: "a".into(), b: "b".into(), value: 7.433 })],
        drag: Some(Drag { point: "b".into(), x: 2.0, y: 20.0 }),
        ..Default::default()
    })
    .unwrap();
    assert!(r.ok, "{r:?}");
    let b = r.points["b"];
    assert!((b.0 - 2.0).abs() < 1e-6 && (b.1 - (1.5 + 7.433)).abs() < 1e-6, "{b:?}");
}

#[test]
fn arc_with_coincident_line_end_keeps_radius_constraint() {
    let r = solve_sketch(&SolveInput {
        points: vec![pt("c", 1.1, 2.3), pt("s", 6.1, 2.3), pt("e", 1.1, 7.3), pt("q", 9.0, -4.0)],
        lines: vec![line("l", "s", "q")],
        arcs: vec![SArc {
            id: "arc".into(),
            center: "c".into(),
            start: "s".into(),
            end: "e".into(),
            radius: 5.0,
            start_angle: 0.0,
            end_angle: std::f64::consts::FRAC_PI_2,
        }],
        constraints: vec![k("k0", SConstraint::ArcRadius { arc: "arc".into(), value: 3.75 })],
        ..Default::default()
    })
    .unwrap();
    assert!(r.ok, "{r:?}");
    assert!((r.arcs["arc"] - 3.75).abs() < 1e-9);
    let (c, s) = (r.points["c"], r.points["s"]);
    assert!((((s.0 - c.0).powi(2) + (s.1 - c.1).powi(2)).sqrt() - 3.75).abs() < 1e-9);
    // Center 2, start/end each 2 but tied by rules (circle 3 + 2 angles = 5), q 2, minus radius 1.
    assert_eq!(r.dof, 6);
}

#[test]
fn unknown_operand_is_an_error() {
    let e = solve_sketch(&SolveInput {
        points: vec![pt("a", 0.0, 0.0)],
        constraints: vec![k("k0", SConstraint::Horizontal { line: "nope".into() })],
        ..Default::default()
    })
    .unwrap_err();
    assert_eq!(e, SolveError::UnknownPrimitive("nope".into()));
}

/// Islands that share no free point: a tangent chain, a rectangle dragged by a corner, one with a repeated relation,
/// an arc, a loose point, and a distance between two fixed points.
fn islands() -> SolveInput {
    let s = String::from;
    SolveInput {
        points: vec![
            pt("a", -12.4, 3.1),
            pt("b", 7.7, 19.6),
            pt("c", 14.2, -8.8),
            pt("r0", 40.0, 40.0),
            pt("r1", 61.5, 40.4),
            pt("r2", 61.0, 55.2),
            pt("r3", 40.6, 55.0),
            pt("u", -70.0, -22.0),
            pt("v", -48.0, -22.0),
            pt("m", 90.0, -40.0),
            pt("ms", 97.0, -40.0),
            pt("me", 90.0, -33.0),
            pt("loose", 5.5, -91.0),
            fixed("f", 0.0, 0.0),
            fixed("g", 3.0, 4.0),
        ],
        lines: vec![
            line("ab", "a", "b"),
            line("r01", "r0", "r1"),
            line("r12", "r1", "r2"),
            line("r23", "r2", "r3"),
            line("r30", "r3", "r0"),
            line("uv", "u", "v"),
        ],
        circles: vec![SCircle { id: s("k"), center: s("c"), radius: 6.0 }],
        arcs: vec![SArc {
            id: s("arc"),
            center: s("m"),
            start: s("ms"),
            end: s("me"),
            radius: 7.0,
            start_angle: 0.0,
            end_angle: std::f64::consts::FRAC_PI_2,
        }],
        constraints: vec![
            k("tangent", SConstraint::TangentLC { line: s("ab"), circle: s("k") }),
            k("length", SConstraint::Distance { a: s("a"), b: s("b"), value: 30.0 }),
            k("h0", SConstraint::Horizontal { line: s("r01") }),
            k("v1", SConstraint::Vertical { line: s("r12") }),
            k("h2", SConstraint::Horizontal { line: s("r23") }),
            k("v3", SConstraint::Vertical { line: s("r30") }),
            k("once", SConstraint::Horizontal { line: s("uv") }),
            k("twice", SConstraint::Horizontal { line: s("uv") }),
            k("bow", SConstraint::ArcRadius { arc: s("arc"), value: 9.25 }),
            k("rigid", SConstraint::Distance { a: s("f"), b: s("g"), value: 5.0 }),
        ],
        drag: Some(Drag { point: s("r2"), x: 70.0, y: 63.0 }),
        freedom: true,
    }
}

#[test]
fn islands_solved_one_by_one_come_out_as_the_whole_system_does() {
    let mut input = islands();
    let r = solve_sketch(&input).unwrap();
    assert!(r.ok);
    assert_eq!(r, solve_whole(&input).unwrap());
    assert_eq!(r.free_points["loose"], (true, true));
    assert_eq!(r.free_points["f"], (false, false));
    let r2 = r.points["r2"];
    assert!((r2.0 - 70.0).hypot(r2.1 - 63.0) < 1e-6, "{r2:?}");

    input.drag = None;
    let r = solve_sketch(&input).unwrap();
    assert!(r.ok);
    assert_eq!(r, solve_whole(&input).unwrap());

    input.constraints.push(k("far", SConstraint::Distance { a: "f".into(), b: "g".into(), value: 6.0 }));
    input.constraints.push(k("long", SConstraint::Distance { a: "a".into(), b: "b".into(), value: 31.0 }));
    let r = solve_sketch(&input).unwrap();
    assert!(!r.ok);
    // The repeated relation of another island is no part of the conflict.
    assert_eq!(r.redundant, ["twice", "rigid"]);
    assert!(["long", "far"].iter().all(|k| r.conflicts.contains(&k.to_string())), "{r:?}");
}
