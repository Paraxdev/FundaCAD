use std::path::Path;

use serde_json::Value;

use crate::bspline::Bspline;
use crate::geom::{v, V};
use crate::model::Entity;

fn nums(x: &Value) -> Vec<f64> {
    x.as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect()
}

fn cases() -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/vectors/bspline.json");
    let all: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    all["cases"].as_array().unwrap().clone()
}

fn curve(poles: &[(f64, f64)], degree: Option<f64>, closed: bool, knots: Option<Vec<f64>>) -> Bspline {
    Bspline { poles: poles.iter().map(|&(x, y)| v(x, y)).collect(), degree, closed, knots }
}

const SIX: [(f64, f64); 6] = [(-14.0, 3.5), (-2.0, 21.0), (11.5, 9.0), (26.0, 30.5), (38.0, 12.0), (52.5, 27.0)];

#[test]
fn every_shared_vector_case_has_its_degree_knots_and_samples() {
    let all = cases();
    assert_eq!(all.len(), 11);
    for c in all {
        let name = c["name"].as_str().unwrap();
        let poles: Vec<V> = c["poles"].as_array().unwrap().iter().map(|p| v(nums(p)[0], nums(p)[1])).collect();
        let knots = nums(&c["knots"]);
        let b = Bspline {
            poles,
            degree: c["degree"].as_f64(),
            closed: c["closed"].as_bool().unwrap(),
            knots: Some(knots.clone()),
        };
        assert_eq!(b.degree() as f64, c["degree"].as_f64().unwrap(), "{name}");
        assert_eq!(b.knots(), knots, "{name}");
        assert_eq!(b.range(), (knots[0], knots[knots.len() - 1]), "{name}");
        let want: Vec<Vec<f64>> = c["samples"].as_array().unwrap().iter().map(nums).collect();
        let got: Vec<Vec<f64>> = want
            .iter()
            .map(|s| {
                let p = b.point(s[0]);
                let near = |a: f64, w: f64| if (a - w).abs() < 1e-9 { w } else { a };
                vec![s[0], near(p.x, s[1]), near(p.y, s[2])]
            })
            .collect();
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn absent_knots_are_uniform_with_the_count_closure_and_degree_need() {
    assert_eq!(curve(&SIX, None, false, None).knots(), vec![0.0, 1.0, 2.0, 3.0]);
    assert_eq!(curve(&SIX, Some(2.0), false, None).knots(), vec![0.0, 1.0, 2.0, 3.0, 4.0]);
    assert_eq!(curve(&SIX, None, true, None).knots(), vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
}

#[test]
fn stored_knots_are_used_only_when_their_count_is_right_and_they_rise() {
    let good = vec![-0.5, 0.25, 1.75, 2.5];
    assert_eq!(curve(&SIX, None, false, Some(good.clone())).knots(), good);
    let uniform = vec![0.0, 1.0, 2.0, 3.0];
    for bad in [vec![-0.5, 0.25, 1.75], vec![-0.5, 0.25, 0.25, 2.5], vec![-0.5, f64::NAN, 1.75, 2.5]] {
        assert_eq!(curve(&SIX, None, false, Some(bad)).knots(), uniform);
    }
}

#[test]
fn the_degree_is_rounded_and_clamped_to_one_and_the_pole_count_less_one() {
    let four = &SIX[..4];
    let degree = |d| curve(four, d, false, None).degree();
    assert_eq!(
        [degree(Some(0.0)), degree(Some(7.6)), degree(Some(f64::NAN)), degree(None), degree(Some(1.6))],
        [1, 3, 3, 3, 2]
    );
    assert_eq!(curve(&SIX, Some(5.4), false, None).degree(), 5);
    assert_eq!(curve(&SIX, Some(5.5), false, None).degree(), 5);
    assert_eq!(curve(&SIX[..3], None, true, None).degree(), 2);
}

#[test]
fn stored_knots_move_the_curve_and_a_lower_degree_draws_another_curve() {
    let uniform = curve(&SIX, Some(2.0), false, None);
    let stretched = curve(&SIX, Some(2.0), false, Some(vec![0.0, 0.3, 2.0, 2.4, 4.0]));
    let cubic = curve(&SIX, None, false, None);
    let mid = |b: &Bspline| {
        let (a, z) = b.range();
        b.point((a + z) / 2.0)
    };
    assert_ne!(mid(&uniform), mid(&stretched));
    assert_ne!(mid(&uniform), mid(&cubic));
}

#[test]
fn an_open_polyline_runs_from_its_first_to_its_last_pole() {
    let b = curve(&SIX, None, false, None);
    let line = b.polyline(16);
    assert_eq!(line.len(), 3 * 27 + 1);
    let near = |a: V, w: V| (a.x - w.x).hypot(a.y - w.y) < 1e-12;
    assert!(near(line[0], b.poles[0]) && near(line[line.len() - 1], b.poles[5]));
}

#[test]
fn a_closed_polyline_repeats_its_first_point() {
    let b = curve(&SIX, Some(2.0), true, Some(vec![1.0, 1.5, 3.0, 3.5, 5.0, 6.25, 7.0]));
    let line = b.polyline(16);
    assert_eq!(line.len(), 6 * 16 + 1);
    assert_eq!(line[0], line[line.len() - 1]);
    assert_eq!(line[0], b.point(1.0));
}

#[test]
fn a_polyline_of_too_few_poles_is_its_poles_and_two_poles_are_a_line() {
    assert_eq!(curve(&[], None, false, None).polyline(16), Vec::<V>::new());
    assert_eq!(curve(&SIX[..1], None, false, None).polyline(16), vec![v(-14.0, 3.5)]);
    assert_eq!(curve(&SIX[..2], None, true, None).polyline(16), vec![v(-14.0, 3.5), v(-2.0, 21.0)]);
    let line = curve(&SIX[..2], None, false, None).polyline(4);
    let want: Vec<V> = (0..=4).map(|s| s as f64 / 4.0).map(|t| v(-14.0 + 12.0 * t, 3.5 + 17.5 * t)).collect();
    assert_eq!(line, want);
}

#[test]
fn of_reads_a_bspline_entity_and_nothing_else() {
    let e = Entity::Bspline {
        id: "b".into(),
        poles: vec![v(2.0, -3.0), v(8.5, 4.0)],
        degree: Some(2.0),
        closed: true,
        knots: Some(vec![0.0, 2.0]),
    };
    assert_eq!(
        Bspline::of(&e),
        Some(Bspline {
            poles: vec![v(2.0, -3.0), v(8.5, 4.0)],
            degree: Some(2.0),
            closed: true,
            knots: Some(vec![0.0, 2.0])
        })
    );
    assert_eq!(Bspline::of(&Entity::Point { id: "p".into(), x: 1.0, y: 2.0 }), None);
}
