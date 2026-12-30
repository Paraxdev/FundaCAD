use fundacad_sketch::{geom::V, Entity};
use glam::{DVec2, DVec3};
use serde_json::json;

use super::snap::*;
use super::Plane;

fn xy() -> Plane {
    Plane::named("XY").unwrap()
}

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn v(x: f64, y: f64) -> V {
    V { x, y }
}

fn line(id: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> Entity {
    Entity::Line { id: id.into(), x1, y1, x2, y2 }
}

fn upper_arc() -> Entity {
    Entity::Arc { id: "a".into(), x1: 14.0, y1: 13.0, x2: 6.0, y2: 13.0, mx: 10.0, my: 17.0 }
}

fn run(raw: DVec2, es: &[Entity], grid: bool) -> Snap {
    snap(raw, &candidates(es, &xy()), &curves(es), 10.0, grid)
}

fn on_curve(entity: &str, at: DVec2) -> Snap {
    Snap { p: at, kind: Kind::Curve, r: Some(Ref::Curve { entity: entity.into() }), ..Snap::free(at) }
}

fn assert_snap(got: Snap, want: Snap) {
    assert!(got.p.distance(want.p) < 1e-9, "{got:?} vs {want:?}");
    assert_eq!(Snap { p: want.p, ..got }, want);
}

#[test]
fn bspline_poles_are_control_points_between_endpoints_and_spline_fit_points_snap() {
    let poles = vec![v(3.0, -2.0), v(7.0, 5.0), v(12.0, 4.0), v(15.0, -1.0)];
    let open = Entity::Bspline { id: "b".into(), poles: poles.clone(), degree: None, closed: false, knots: None };
    let kinds = |e: &Entity| {
        candidates(std::slice::from_ref(e), &xy())[1..].iter().map(|c| (c.p, c.kind, c.priority)).collect::<Vec<_>>()
    };
    assert_eq!(
        kinds(&open),
        [
            (p(3.0, -2.0), Kind::Endpoint, 100),
            (p(7.0, 5.0), Kind::Control, 60),
            (p(12.0, 4.0), Kind::Control, 60),
            (p(15.0, -1.0), Kind::Endpoint, 100),
        ]
    );
    let closed = Entity::Bspline { id: "b".into(), poles, degree: None, closed: true, knots: None };
    assert!(kinds(&closed).iter().all(|k| (k.1, k.2) == (Kind::Control, 60)));
    let fit = Entity::Spline { id: "s".into(), points: vec![v(-4.0, 1.5), v(2.0, 6.0), v(9.0, 2.5)] };
    assert_eq!(
        kinds(&fit),
        [(p(-4.0, 1.5), Kind::Endpoint, 100), (p(2.0, 6.0), Kind::Endpoint, 100), (p(9.0, 2.5), Kind::Endpoint, 100)]
    );
    let mid = candidates(&[upper_arc()], &xy()).into_iter().find(|c| c.kind == Kind::Midpoint).unwrap();
    assert_eq!((mid.p, mid.priority, mid.r), (p(10.0, 17.0), 80, None));
}

#[test]
fn a_control_point_snaps_below_an_endpoint_and_has_its_own_kind() {
    let b = Entity::Bspline {
        id: "b".into(),
        poles: vec![v(3.0, -2.0), v(7.0, 5.0), v(7.8, 5.5)],
        degree: None,
        closed: false,
        knots: None,
    };
    assert_eq!(run(p(6.6, 4.8), std::slice::from_ref(&b), false).kind, Kind::Control);
    assert_eq!(run(p(7.3, 4.7), &[b], false).kind, Kind::Endpoint);
}

#[test]
fn the_cursor_snaps_onto_a_slanted_line_between_its_anchors() {
    let es = [line("l", 3.0, -2.0, 43.0, 18.0)];
    assert_snap(run(p(20.3, 6.9), &es, false), on_curve("l", p(20.4, 6.7)));
    assert_eq!(run(p(18.0, 10.5), &es, false), Snap::free(p(18.0, 10.5)));
}

#[test]
fn on_a_curve_is_preferred_over_alignment_and_loses_to_a_point() {
    let es = [line("l", 3.0, -2.0, 43.0, 18.0), Entity::Point { id: "q".into(), x: 20.5, y: 30.0 }];
    assert_eq!(run(p(20.3, 33.0), &es, false).kind, Kind::Align);
    assert_snap(run(p(20.3, 6.9), &es, false), on_curve("l", p(20.4, 6.7)));
    assert_eq!(run(p(42.6, 17.9), &es, false).kind, Kind::Endpoint);
}

#[test]
fn a_circle_and_an_arc_take_the_cursor_onto_their_rim_but_not_past_the_arc_ends() {
    let c = Entity::Circle { id: "c".into(), x: -12.0, y: 7.0, radius: 5.0 };
    let off = p(3.1, 4.2);
    assert_snap(run(p(-12.0, 7.0) + off, &[c], false), on_curve("c", p(-12.0, 7.0) + off.normalize() * 5.0));
    let up = p(2.9, 2.95);
    assert_snap(run(p(10.0, 13.0) + up, &[upper_arc()], false), on_curve("a", p(10.0, 13.0) + up.normalize() * 4.0));
    assert_eq!(run(p(8.4, 9.2), &[upper_arc()], false), Snap::free(p(8.4, 9.2)));
}

#[test]
fn a_lattice_point_on_the_curve_is_preferred_over_the_foot() {
    let s = grid_step(10.0);
    let l = p(4.0 * s, 2.0 * s);
    let es = [line("l", l.x - 6.0, l.y - 3.0, l.x + 10.0, l.y + 5.0)];
    assert_snap(run(l + p(0.3, -0.2), &es, true), on_curve("l", l));
    assert!(run(l + p(0.3, -0.2), &es, false).p.distance(l) > 1e-3);
}

#[test]
fn a_point_on_a_curve_keeps_a_point_on_curve_relation() {
    let r = Some(Ref::Curve { entity: "c1".into() });
    assert_eq!(
        point_relation("L2", 1, &r),
        Some(json!({"type": "pointOnCurve", "e": "L2", "p": 1, "curve": "c1", "soft": true}))
    );
}

#[test]
fn a_drawing_tool_marks_every_snap_and_select_only_real_anchors_and_named_axis_lines() {
    let of = |kind| Snap { kind, ..Snap::free(p(0.0, 0.0)) };
    let all = [
        Kind::Grid,
        Kind::Align,
        Kind::Endpoint,
        Kind::Midpoint,
        Kind::Center,
        Kind::Quadrant,
        Kind::Control,
        Kind::Curve,
    ];
    assert!(all.iter().all(|k| shows_marker(false, &of(*k))));
    let sel: Vec<bool> = all.iter().map(|k| shows_marker(true, &of(*k))).collect();
    assert_eq!(sel, [false, false, true, true, true, true, true, false]);
    assert!(!shows_marker(false, &of(Kind::Free)) && !shows_marker(true, &of(Kind::Free)));
    let axis = Snap { label: Some(Name::Axis(Some('Y'))), ..of(Kind::Align) };
    assert!(shows_marker(true, &axis));
}

#[test]
fn the_tag_names_an_anchor_or_the_curve_and_nothing_on_the_grid() {
    let tags: Vec<Option<String>> = [
        Kind::Endpoint,
        Kind::Midpoint,
        Kind::Center,
        Kind::Quadrant,
        Kind::Control,
        Kind::Curve,
        Kind::Align,
        Kind::Grid,
        Kind::Free,
    ]
    .map(|kind| tag(&Snap { kind, ..Snap::free(p(0.0, 0.0)) }))
    .to_vec();
    let s = |t: &str| Some(t.to_string());
    assert_eq!(
        tags,
        [s("Endpoint"), s("Midpoint"), s("Center"), s("Quadrant"), s("Control Point"), s("On Curve"), None, None, None]
    );
    let named = |label, kind| tag(&Snap { kind, label: Some(label), ..Snap::free(p(0.0, 0.0)) });
    assert_eq!(named(Name::Origin, Kind::Center), s("Origin"));
    assert_eq!(named(Name::FaceCenter, Kind::Center), s("Face Center"));
    assert_eq!(named(Name::FaceCorner, Kind::Endpoint), s("Face Corner"));
    assert_eq!(named(Name::EdgeMidpoint, Kind::Midpoint), s("Edge Midpoint"));
    assert_eq!(named(Name::Axis(Some('Z')), Kind::Align), s("Z Axis"));
    assert_eq!(named(Name::Axis(None), Kind::Align), s("Axis"));
}

fn plane(origin: DVec3, u: DVec3, v: DVec3) -> Plane {
    Plane { origin, u, v, n: u.cross(v) }
}

#[test]
fn the_origin_is_an_anchor_named_with_its_axis_lines_only_on_a_plane_through_it() {
    let origin = |pl: &Plane| origin(pl).map(|c| (c.p, c.kind, c.priority, c.label, c.lines));
    let ax = |c| Name::Axis(Some(c));
    // On the XZ plane but placed at (3, 0, -4), the origin sits at (-3, 4) in sketch terms.
    let xz = plane(DVec3::new(3.0, 0.0, -4.0), DVec3::X, DVec3::Z);
    assert_eq!(origin(&xz), Some((p(-3.0, 4.0), Kind::Center, 95, Some(Name::Origin), Some((ax('X'), ax('Z'))))));
    let slant = plane(DVec3::ZERO, DVec3::new(0.6, 0.8, 0.0), DVec3::Z);
    assert_eq!(origin(&slant).and_then(|o| o.4), Some((Name::Axis(None), ax('Z'))));
    assert_eq!(origin(&plane(DVec3::new(3.0, 2e-6, -4.0), DVec3::X, DVec3::Z)), None);
    assert!(origin(&plane(DVec3::new(3.0, 1e-7, -4.0), DVec3::X, DVec3::Z)).is_some());
    assert_eq!(candidates(&[], &plane(DVec3::new(0.0, 0.0, 5.0), DVec3::X, DVec3::Y)), []);
}

#[test]
fn lined_up_with_the_origin_on_one_axis_names_that_axis_line() {
    let yz = plane(DVec3::ZERO, DVec3::Y, DVec3::Z);
    let es = [Entity::Point { id: "q".into(), x: 17.0, y: 23.0 }];
    let cands = candidates(&es, &yz);
    let at = |raw| snap(raw, &cands, &[], 10.0, false);
    let on_v = at(p(0.4, 8.3));
    assert_eq!(
        (on_v.kind, on_v.p, on_v.label, on_v.guides),
        (Kind::Align, p(0.0, 8.3), Some(Name::Axis(Some('Z'))), vec![p(0.0, 0.0)])
    );
    let on_u = at(p(-6.2, -0.7));
    assert_eq!((on_u.kind, on_u.p, on_u.label), (Kind::Align, p(-6.2, 0.0), Some(Name::Axis(Some('Y')))));
    // Lined up with two different anchors names no line, nor does lining up with a plain point.
    let two = at(p(0.3, 23.6));
    assert_eq!((two.kind, two.p, two.label), (Kind::Align, p(0.0, 23.0), None));
    assert_eq!(at(p(16.5, 40.0)).label, None);
}

#[test]
fn diagonally_near_one_anchor_past_its_reach_snaps_onto_it_not_two_guides() {
    let es = [line("l", 7.0, -4.0, 31.0, 12.0)];
    let want = Snap {
        p: p(31.0, 12.0),
        kind: Kind::Endpoint,
        r: Some(Ref::Point { entity: "l".into(), at: 1 }),
        ..Snap::free(p(31.0, 12.0))
    };
    // 0.8 mm off on each axis is 1.13 mm away, past the 1 mm point reach at 10 px per mm.
    assert_eq!(run(p(31.8, 11.2), &es, false), want);
    let near = run(p(31.8, 13.05), &es, false);
    assert_eq!((near.kind, near.p, near.guides), (Kind::Align, p(31.0, 13.05), vec![p(31.0, 12.0)]));
}

#[test]
fn projected_curves_snap_like_drawn_ones_without_a_relation() {
    use fundacad_sketch::Curve as Pc;
    let pr = |id: &str, curve| Entity::Projected { id: id.into(), curve };
    let es = [
        pr("pl", Pc::Line { x1: 2.0, y1: -3.0, x2: 12.0, y2: 5.0 }),
        pr("pa", Pc::Arc { x1: 24.0, y1: 3.0, x2: 16.0, y2: 3.0, mx: 20.0, my: 7.0 }),
        pr("pc", Pc::Circle { x: -9.0, y: 6.5, r: 2.5 }),
        pr("pp", Pc::Poly(vec![v(30.0, 1.0), v(33.0, 4.5), v(37.0, 2.0)])),
    ];
    let got: Vec<_> = candidates(&es, &xy())[1..].iter().map(|c| (c.p, c.kind, c.priority, c.r.clone())).collect();
    let c = |x, y, k, pr| (p(x, y), k, pr, None);
    assert_eq!(
        got,
        [
            c(2.0, -3.0, Kind::Endpoint, 100),
            c(12.0, 5.0, Kind::Endpoint, 100),
            c(7.0, 1.0, Kind::Midpoint, 80),
            c(20.0, 3.0, Kind::Center, 90),
            c(24.0, 3.0, Kind::Endpoint, 100),
            c(16.0, 3.0, Kind::Endpoint, 100),
            c(20.0, 7.0, Kind::Midpoint, 80),
            c(-9.0, 6.5, Kind::Center, 90),
            c(30.0, 1.0, Kind::Endpoint, 100),
            c(33.0, 4.5, Kind::Endpoint, 60),
            c(37.0, 2.0, Kind::Endpoint, 100),
        ]
    );
}

#[test]
fn a_select_drag_snaps_only_to_anchors_and_named_axis_lines() {
    let es = [line("l", 7.0, -4.0, 31.0, 12.0)];
    let cands = candidates(&es, &xy());
    let at = |raw| drag_snap(raw, &cands, 10.0);
    assert_eq!(at(p(30.6, 12.3)).map(|s| (s.kind, s.p)), Some((Kind::Endpoint, p(31.0, 12.0))));
    assert_eq!(at(p(19.2, 4.3)).map(|s| (s.kind, s.p)), Some((Kind::Midpoint, p(19.0, 4.0))));
    let axis = at(p(-0.6, 25.4)).unwrap();
    assert_eq!((axis.kind, axis.p, axis.label), (Kind::Align, p(0.0, 25.4), Some(Name::Axis(Some('Y')))));
    // Plain alignment with an endpoint, the grid and a line's body all leave the cursor free.
    assert_eq!(at(p(30.7, 40.0)), None);
    assert_eq!(at(p(50.02, 40.03)), None);
    assert_eq!(at(p(15.0, 1.4)), None);
}
