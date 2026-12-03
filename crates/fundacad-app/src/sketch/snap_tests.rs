use fundacad_sketch::{geom::V, Entity};
use glam::DVec2;
use serde_json::json;

use super::snap::*;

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
    snap(raw, &candidates(es), &curves(es), 10.0, grid)
}

fn on_curve(entity: &str, at: DVec2) -> Snap {
    Snap { p: at, kind: Kind::Curve, r: Some(Ref::Curve { entity: entity.into() }), guides: Vec::new() }
}

fn assert_snap(got: Snap, want: Snap) {
    assert!(got.p.distance(want.p) < 1e-9, "{got:?} vs {want:?}");
    assert_eq!(Snap { p: want.p, ..got }, want);
}

#[test]
fn bspline_poles_are_control_points_between_endpoints_and_spline_fit_points_snap() {
    let poles = vec![v(3.0, -2.0), v(7.0, 5.0), v(12.0, 4.0), v(15.0, -1.0)];
    let open = Entity::Bspline { id: "b".into(), poles: poles.clone(), closed: false };
    let kinds = |e: &Entity| {
        candidates(std::slice::from_ref(e))[1..].iter().map(|c| (c.p, c.kind, c.priority)).collect::<Vec<_>>()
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
    let closed = Entity::Bspline { id: "b".into(), poles, closed: true };
    assert!(kinds(&closed).iter().all(|k| (k.1, k.2) == (Kind::Control, 60)));
    let fit = Entity::Spline { id: "s".into(), points: vec![v(-4.0, 1.5), v(2.0, 6.0), v(9.0, 2.5)] };
    assert_eq!(
        kinds(&fit),
        [(p(-4.0, 1.5), Kind::Endpoint, 100), (p(2.0, 6.0), Kind::Endpoint, 100), (p(9.0, 2.5), Kind::Endpoint, 100)]
    );
    let mid = candidates(&[upper_arc()]).into_iter().find(|c| c.kind == Kind::Midpoint).unwrap();
    assert_eq!((mid.p, mid.priority, mid.r), (p(10.0, 17.0), 80, None));
}

#[test]
fn a_control_point_snaps_below_an_endpoint_and_has_its_own_kind() {
    let b = Entity::Bspline { id: "b".into(), poles: vec![v(3.0, -2.0), v(7.0, 5.0), v(7.8, 5.5)], closed: false };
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
    assert_eq!(point_relation("L2", 1, &r), Some(json!({"type": "pointOnCurve", "e": "L2", "p": 1, "curve": "c1"})));
}

#[test]
fn a_drawing_tool_marks_every_snap_and_select_only_real_anchors() {
    let all = [Kind::Grid, Kind::Align, Kind::Endpoint, Kind::Midpoint, Kind::Center, Kind::Control, Kind::Curve];
    assert!(all.iter().all(|k| shows_marker(false, *k)));
    let sel: Vec<bool> = all.iter().map(|k| shows_marker(true, *k)).collect();
    assert_eq!(sel, [false, false, true, true, true, true, false]);
    assert!(!shows_marker(false, Kind::Free) && !shows_marker(true, Kind::Free));
}

#[test]
fn the_tag_names_an_anchor_or_the_curve_and_nothing_on_the_grid() {
    let tags: Vec<Option<String>> =
        [Kind::Endpoint, Kind::Midpoint, Kind::Center, Kind::Control, Kind::Curve, Kind::Align, Kind::Grid, Kind::Free]
            .map(tag)
            .to_vec();
    let s = |t: &str| Some(t.to_string());
    assert_eq!(tags, [s("Endpoint"), s("Midpoint"), s("Center"), s("Control Point"), s("On Curve"), None, None, None]);
}
