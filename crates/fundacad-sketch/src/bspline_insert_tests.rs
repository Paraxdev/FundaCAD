use crate::bspline::Bspline;
use crate::geom::v;

fn curve(poles: &[(f64, f64)], degree: Option<f64>, closed: bool, knots: Option<Vec<f64>>) -> Bspline {
    Bspline { poles: poles.iter().map(|&(x, y)| v(x, y)).collect(), degree, closed, knots }
}

const SIX: [(f64, f64); 6] = [(-14.0, 3.5), (-2.0, 21.0), (11.5, 9.0), (26.0, 30.5), (38.0, 12.0), (52.5, 27.0)];

fn same_shape(old: &Bspline, new: &Bspline) {
    let (a, b) = old.range();
    assert_eq!(new.range(), (a, b));
    for s in 0..=200 {
        let x = a + (b - a) * s as f64 / 200.0;
        let (p, q) = (old.point(x), new.point(x));
        assert!((p.x - q.x).abs() < 1e-9 && (p.y - q.y).abs() < 1e-9, "at {x}: {p:?} vs {q:?}");
    }
}

fn insert(c: &Bspline, x: f64) -> (Bspline, Vec<Option<usize>>) {
    let (next, from) = c.insert_knot(x).expect("inserted");
    same_shape(c, &next);
    assert_eq!(next.poles.len(), c.poles.len() + 1);
    for (i, f) in from.iter().enumerate() {
        if let Some(j) = f {
            assert_eq!(next.poles[i], c.poles[*j]);
        }
    }
    (next, from)
}

#[test]
fn open_cubic_uniform_keeps_the_shape_and_names_the_copied_poles() {
    let c = curve(&SIX, None, false, None);
    let (next, from) = insert(&c, 1.37);
    assert_eq!(next.knots, Some(vec![0.0, 1.0, 1.37, 2.0, 3.0]));
    assert_eq!(next.degree, None);
    assert_eq!(from, vec![Some(0), Some(1), None, None, None, Some(4), Some(5)]);
}

#[test]
fn open_quadratic_with_stored_knots_keeps_the_shape() {
    let c = curve(&SIX[..5], Some(2.0), false, Some(vec![0.5, 1.25, 3.0, 4.5]));
    let (next, from) = insert(&c, 2.2);
    assert_eq!(next.knots, Some(vec![0.5, 1.25, 2.2, 3.0, 4.5]));
    assert_eq!(next.degree, Some(2.0));
    assert_eq!(from, vec![Some(0), Some(1), None, None, Some(3), Some(4)]);
    let (_, first) = insert(&c, 0.9);
    assert_eq!(first, vec![Some(0), None, None, Some(2), Some(3), Some(4)]);
}

#[test]
fn closed_cubic_uniform_keeps_the_shape_and_wraps_the_sources() {
    let c = curve(&SIX[..5], None, true, None);
    let (next, from) = insert(&c, 1.6);
    assert_eq!(next.knots, Some(vec![0.0, 1.0, 1.6, 2.0, 3.0, 4.0, 5.0]));
    assert_eq!(from, vec![Some(0), Some(1), None, None, None, Some(4)]);
    let (_, last) = insert(&c, 4.3);
    assert_eq!(last, vec![None, None, Some(2), Some(3), Some(4), None]);
}

#[test]
fn closed_quadratic_with_stored_knots_keeps_the_shape() {
    let c = curve(&SIX, Some(2.0), true, Some(vec![0.0, 1.0, 2.5, 3.5, 4.5, 6.0, 6.75]));
    let (next, from) = insert(&c, 3.1);
    assert_eq!(next.knots, Some(vec![0.0, 1.0, 2.5, 3.1, 3.5, 4.5, 6.0, 6.75]));
    assert_eq!(from, vec![Some(0), Some(1), Some(2), None, None, Some(4), Some(5)]);
    insert(&c, 0.2);
    insert(&c, 6.5);
}

#[test]
fn a_degree_the_pole_count_lowered_is_written_explicitly() {
    let c = curve(&SIX[..3], None, false, None);
    let (next, _) = insert(&c, 0.4);
    assert_eq!(next.degree, Some(2.0));
    let five = curve(&SIX[..4], Some(5.0), true, None);
    let (next, _) = insert(&five, 2.5);
    assert_eq!(next.degree, Some(3.0));
}

#[test]
fn refused_at_the_ends_on_a_knot_and_on_an_invalid_curve() {
    let c = curve(&SIX, None, false, Some(vec![0.5, 1.25, 3.0, 4.5]));
    let tol = 4e-9;
    for x in [0.5, 4.5, 0.4, 4.6, 0.5 + tol * 0.9, 1.25, 1.25 - tol * 0.9, 1.25 + tol * 0.9, 3.0] {
        assert_eq!(c.insert_knot(x), None, "{x}");
    }
    for x in [0.5 + tol * 1.1, 1.25 - tol * 1.1, 1.25 + tol * 1.1, 4.5 - tol * 1.1] {
        assert!(c.insert_knot(x).is_some(), "{x}");
    }
    assert_eq!(curve(&SIX[..1], None, false, None).insert_knot(0.0), None);
    assert_eq!(curve(&SIX[..2], None, true, None).insert_knot(0.5), None);
}
