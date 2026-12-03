use fundacad_sketch::bspline::Bspline;
use fundacad_sketch::geom::v;
use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::polygon_param;
use super::tests::editor;
use crate::sketch::Editor;

const SIX: [(f64, f64); 6] = [(-9.5, 2.75), (3.0, 16.5), (14.25, 7.0), (27.5, 24.5), (41.0, 11.25), (56.5, 20.0)];

fn json_poles() -> Vec<Value> {
    let mut ps: Vec<Value> = SIX.iter().map(|&(x, y)| json!({"x": x, "y": y})).collect();
    ps[3]["x"] = json!("px");
    ps
}

fn curve(n: usize, closed: bool) -> Bspline {
    Bspline { poles: SIX[..n].iter().map(|&(x, y)| v(x, y)).collect(), degree: None, closed, knots: None }
}

/// A point on leg `i` at fraction `s`, pushed `off` sideways.
fn on_leg(c: &Bspline, i: usize, s: f64, off: f64) -> DVec2 {
    let n = c.poles.len();
    let (p, q) = (c.poles[i], c.poles[(i + 1) % n]);
    let (p, q) = (DVec2::new(p.x, p.y), DVec2::new(q.x, q.y));
    p + (q - p) * s + (q - p).perp().normalize() * off
}

fn close(a: Option<f64>, b: f64) {
    assert!(a.is_some_and(|a| (a - b).abs() < 1e-12), "{a:?} vs {b}");
}

#[test]
fn a_polygon_click_lands_between_the_greville_abscissae_of_its_leg() {
    let open = curve(6, false);
    close(polygon_param(&open, on_leg(&open, 2, 0.25, 0.4), 0.5), 1.25);
    close(polygon_param(&open, on_leg(&open, 4, 0.75, -0.4), 0.5), 8.0 / 3.0 + 0.25);
    assert_eq!(polygon_param(&open, on_leg(&open, 2, 0.25, 0.6), 0.5), None);
    let closed = curve(5, true);
    close(polygon_param(&closed, on_leg(&closed, 4, 0.5, 0.2), 0.5), 3.5);
    close(polygon_param(&closed, on_leg(&closed, 0, 0.5, -0.2), 0.5), 4.5);
    close(polygon_param(&closed, on_leg(&closed, 2, 0.1, 0.2), 0.5), 1.1);
}

fn shape(e: &Editor) -> Bspline {
    Bspline::of(e.solved.entities.iter().find(|x| x.id() == "b1").unwrap()).unwrap()
}

fn same_shape(old: &Bspline, new: &Bspline) {
    let (a, b) = old.range();
    for s in 0..=200 {
        let x = a + (b - a) * s as f64 / 200.0;
        let (p, q) = (old.point(x), new.point(x));
        assert!((p.x - q.x).abs() < 1e-9 && (p.y - q.y).abs() < 1e-9, "at {x}");
    }
}

fn held() -> Value {
    json!([
        {"type": "fix", "e": "b1", "p": 2},
        {"type": "p2pDistance", "id": "d1", "e1": "b1", "p1": 3, "e2": "l1", "p2": 0, "value": 21.5},
        {"type": "coincident", "e1": "l1", "p1": 1, "e2": "b1", "p2": 4},
        {"type": "fix", "e": "b1", "p": 5},
        {"type": "fix", "e": "b1", "p": 1},
        {"type": "horizontal", "e": "l1"}
    ])
}

fn sketch() -> Editor {
    let shapes = json!([
        {"id": "l1", "type": "line", "x1": -22.0, "y1": -4.5, "x2": -6.0, "y2": -13.25},
        {"id": "b1", "type": "bspline", "poles": json_poles(), "weights": [1, 1, 1, 1, 1, 1]}
    ]);
    let mut e = editor(shapes, json!([]));
    e.params.insert("px".into(), 27.5);
    e.constraints = held().as_array().unwrap().clone();
    e.resolve(false);
    e.selected = vec!["l1".into()];
    e
}

fn nearest(poles: &[fundacad_sketch::geom::V], p: DVec2) -> usize {
    (0..poles.len())
        .min_by(|&a, &b| {
            let d = |i: usize| DVec2::new(poles[i].x, poles[i].y).distance(p);
            d(a).total_cmp(&d(b))
        })
        .unwrap()
}

#[test]
fn a_double_click_on_an_unselected_curve_adds_a_pole_and_keeps_the_shape() {
    let mut e = sketch();
    let old = shape(&e);
    let c = old.point(0.6);
    let click = DVec2::new(c.x, c.y) + DVec2::new(0.05, -0.08);
    assert_eq!(e.insert_pole_at(click, 0.25).as_deref(), Some("Add control point"));
    let new = shape(&e);
    same_shape(&old, &new);
    let b1 = e.entities[1].as_object().unwrap();
    assert_eq!(b1.keys().collect::<Vec<_>>(), ["id", "type", "poles", "weights", "knots"]);
    assert_eq!(b1["weights"], json!([1, 1, 1, 1, 1, 1]));
    let u: Vec<f64> = b1["knots"].as_array().unwrap().iter().map(|k| k.as_f64().unwrap()).collect();
    assert_eq!((u.len(), u[0], &u[2..]), (5, 0.0, &[1.0, 2.0, 3.0][..]));
    assert!((u[1] - 0.6).abs() < 1e-2, "{u:?}");
    let ps = b1["poles"].as_array().unwrap();
    let old_json = json_poles();
    assert_eq!((&ps[0], &ps[4..]), (&old_json[0], &old_json[3..]));
    assert!(ps[1..4].iter().all(|p| p["x"].is_f64() && p["y"].is_f64()));
    let want = json!([
        {"type": "coincident", "e1": "l1", "p1": 1, "e2": "b1", "p2": 5},
        {"type": "fix", "e": "b1", "p": 6},
        {"type": "fix", "e": "b1", "p": 1},
        {"type": "horizontal", "e": "l1"}
    ]);
    assert_eq!(Value::Array(e.constraints.clone()), want);
    assert_eq!(e.selected, vec!["b1".to_string()]);
    assert_eq!(e.selected_pole(), Some(("b1".to_string(), nearest(&new.poles, click))));
}

#[test]
fn the_polygon_counts_only_on_a_selected_curve() {
    let mut e = sketch();
    let old = shape(&e);
    let click = on_leg(&old, 3, 0.5, 0.1);
    let before = (e.entities.clone(), e.constraints.clone());
    assert_eq!(e.insert_pole_at(click, 0.25), None);
    assert_eq!((e.entities.clone(), e.constraints.clone()), before);
    assert_eq!(e.selected, vec!["l1".to_string()]);
    e.selected = vec!["b1".into()];
    assert!(e.insert_pole_at(click, 0.25).is_some());
    let new = shape(&e);
    same_shape(&old, &new);
    assert_eq!(new.knots, Some(vec![0.0, 1.0, 2.0, 2.0 + (8.0 / 3.0 - 2.0) * 0.5, 3.0]));
    let want = json!([
        {"type": "fix", "e": "b1", "p": 2},
        {"type": "p2pDistance", "id": "d1", "e1": "b1", "p1": 3, "e2": "l1", "p2": 0, "value": 21.5},
        {"type": "fix", "e": "b1", "p": 1},
        {"type": "horizontal", "e": "l1"}
    ]);
    assert_eq!(Value::Array(e.constraints.clone()), want);
}

#[test]
fn a_click_on_a_knot_or_away_from_every_curve_does_nothing() {
    let mut e = sketch();
    e.selected = vec!["b1".into()];
    let old = shape(&e);
    let before = (e.entities.clone(), e.constraints.clone());
    let knot = DVec2::new(old.poles[2].x, old.poles[2].y);
    assert_eq!(e.insert_pole_at(knot, 0.25), None);
    assert_eq!(e.insert_pole_at(DVec2::new(30.0, -40.0), 0.25), None);
    assert_eq!((e.entities.clone(), e.constraints.clone(), e.pole.clone()), (before.0, before.1, None));
    let mut other = sketch();
    other.entities.remove(1);
    other.resolve(false);
    assert_eq!(other.insert_pole_at(knot, 0.25), None);
    assert!(other.solved.entities.iter().all(|x| !matches!(x, Entity::Bspline { .. })));
}
