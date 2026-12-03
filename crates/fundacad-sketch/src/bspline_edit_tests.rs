use crate::bspline::Bspline;
use crate::geom::v;

fn curve(poles: &[(f64, f64)], degree: Option<f64>, closed: bool, knots: Option<Vec<f64>>) -> Bspline {
    Bspline { poles: poles.iter().map(|&(x, y)| v(x, y)).collect(), degree, closed, knots }
}

const SIX: [(f64, f64); 6] = [(-14.0, 3.5), (-2.0, 21.0), (11.5, 9.0), (26.0, 30.5), (38.0, 12.0), (52.5, 27.0)];

fn without(k: usize, n: usize) -> Vec<(f64, f64)> {
    SIX[..n].iter().enumerate().filter(|&(i, _)| i != k).map(|(_, &p)| p).collect()
}

fn assert_close(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{got:?} vs {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-12, "{got:?} vs {want:?}");
    }
}

#[test]
fn greville_is_the_mean_of_the_knots_after_each_pole() {
    let open = curve(&SIX, None, false, Some(vec![0.5, 1.25, 3.0, 4.5]));
    assert_close(&open.greville(), &[0.5, 0.75, 4.75 / 3.0, 8.75 / 3.0, 4.0, 4.5]);
    let closed = curve(&SIX[..5], None, true, Some(vec![0.0, 1.0, 2.5, 3.5, 4.5, 6.0]));
    assert_close(&closed.greville(), &[-4.0 / 3.0, -1.0 / 6.0, 7.0 / 6.0, 7.0 / 3.0, 3.5]);
    assert!(curve(&SIX[..1], None, false, None).greville().is_empty());
    assert!(curve(&SIX[..2], None, true, None).greville().is_empty());
}

#[test]
fn removing_a_pole_without_stored_knots_keeps_none() {
    let c = curve(&SIX, Some(3.0), false, None);
    assert_eq!(c.remove_pole(2), Some(curve(&without(2, 6), Some(3.0), false, None)));
    assert_eq!(c.remove_pole(5), Some(curve(&without(5, 6), Some(3.0), false, None)));
    assert_eq!(c.remove_pole(6), None);
}

#[test]
fn stored_knots_lose_the_interior_knot_nearest_the_pole() {
    let c = curve(&SIX, None, false, Some(vec![0.5, 1.25, 3.0, 4.5]));
    assert_eq!(c.remove_pole(2), Some(curve(&without(2, 6), None, false, Some(vec![0.5, 3.0, 4.5]))));
    assert_eq!(c.remove_pole(3), Some(curve(&without(3, 6), None, false, Some(vec![0.5, 1.25, 4.5]))));
    // An end pole's Greville abscissa is the range end, the nearest interior knot still goes.
    assert_eq!(c.remove_pole(0), Some(curve(&without(0, 6), None, false, Some(vec![0.5, 3.0, 4.5]))));

    let closed = curve(&SIX[..5], None, true, Some(vec![0.0, 1.0, 2.5, 3.5, 4.5, 6.0]));
    assert_eq!(closed.remove_pole(3), Some(curve(&without(3, 5), None, true, Some(vec![0.0, 1.0, 3.5, 4.5, 6.0]))));
    assert_eq!(closed.remove_pole(4), Some(curve(&without(4, 5), None, true, Some(vec![0.0, 1.0, 2.5, 4.5, 6.0]))));
}

#[test]
fn a_tie_between_two_knots_drops_the_first() {
    let c = curve(&SIX[..5], Some(2.0), true, Some(vec![0.0, 1.0, 2.5, 3.0, 4.5, 6.0]));
    assert_eq!(c.remove_pole(2), Some(curve(&without(2, 5), Some(2.0), true, Some(vec![0.0, 2.5, 3.0, 4.5, 6.0]))));
}

#[test]
fn stored_knots_of_the_wrong_count_are_cut_from_the_uniform_ones() {
    let c = curve(&SIX, None, false, Some(vec![0.0, 1.0]));
    assert_eq!(c.remove_pole(2), Some(curve(&without(2, 6), None, false, Some(vec![0.0, 2.0, 3.0]))));
}

#[test]
fn removal_stops_at_the_fewest_poles_the_degree_allows() {
    let cubic = |n: usize| curve(&SIX[..n], None, false, None);
    assert_eq!((cubic(4).min_poles(), cubic(5).min_poles()), (4, 4));
    assert_eq!(cubic(4).remove_pole(1), None);
    assert_eq!(cubic(5).remove_pole(1), Some(curve(&without(1, 5), None, false, None)));

    let quad = |n: usize| curve(&SIX[..n], Some(2.0), true, None);
    assert_eq!(quad(3).min_poles(), 3);
    assert_eq!(quad(3).remove_pole(0), None);
    assert_eq!(quad(4).remove_pole(0), Some(curve(&without(0, 4), Some(2.0), true, None)));

    let line = |n: usize| curve(&SIX[..n], Some(1.0), false, None);
    assert_eq!(line(2).min_poles(), 2);
    assert_eq!(line(2).remove_pole(1), None);
    assert_eq!(line(3).remove_pole(1), Some(curve(&without(1, 3), Some(1.0), false, None)));

    // A degree the pole count lowers already sits at its floor.
    let high = curve(&SIX[..4], Some(5.0), false, Some(vec![0.0, 2.0]));
    assert_eq!((high.degree(), high.min_poles()), (3, 4));
    assert_eq!(high.remove_pole(2), None);
}
