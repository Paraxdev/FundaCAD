use crate::bspline::{fit, fit_within, Bspline};
use crate::geom::{v, V};

const SIX: [(f64, f64); 6] = [(-14.0, 3.5), (-2.0, 21.0), (11.5, 9.0), (26.0, 30.5), (38.0, 12.0), (52.5, 27.0)];

fn curve(closed: bool) -> Bspline {
    Bspline { poles: SIX.iter().map(|&(x, y)| v(x, y)).collect(), degree: None, closed, knots: None }
}

fn samples(b: &Bspline, count: usize) -> Vec<V> {
    let (a, z) = b.range();
    let end = if b.closed { count } else { count + 1 };
    (0..end).map(|i| b.point(a + (z - a) * i as f64 / count as f64)).collect()
}

fn worst(b: &Bspline, pts: &[V]) -> f64 {
    pts.iter()
        .map(|&q| {
            let on = b.point(b.nearest_param(q));
            (on.x - q.x).hypot(on.y - q.y)
        })
        .fold(0.0, f64::max)
}

fn wave() -> Vec<V> {
    (0..=96)
        .map(|i| {
            let s = i as f64 / 96.0;
            let (along, side) = (60.0 * s, 9.0 * (s * 4.0 * std::f64::consts::PI).sin() + 4.0 * s * s);
            v(-7.5 + 0.8 * along - 0.6 * side, 12.25 + 0.6 * along + 0.8 * side)
        })
        .collect()
}

#[test]
fn nearest_param_finds_the_parameter_of_a_point_on_the_curve() {
    let b = curve(false);
    for t in [0.0, 0.37, 1.9, 2.61, 3.0] {
        assert!((b.nearest_param(b.point(t)) - t).abs() < 1e-6, "t {t}");
    }
    let c = curve(true);
    assert!((c.nearest_param(c.point(4.2)) - 4.2).abs() < 1e-6);
}

fn size(pts: &[V]) -> f64 {
    let (xs, ys): (Vec<f64>, Vec<f64>) = pts.iter().map(|q| (q.x, q.y)).unzip();
    let span = |a: &[f64]| a.iter().copied().fold(f64::MIN, f64::max) - a.iter().copied().fold(f64::MAX, f64::min);
    span(&xs).hypot(span(&ys))
}

// Poles on the Greville abscissae of a straight line give a curve that runs at even speed, so chord length
// parameters are exact and so is the fit.
#[test]
fn a_fit_of_an_evenly_run_slanted_line_gives_back_its_poles() {
    let at = |g: f64| v(4.5 + 7.0 * g, -3.25 + 2.5 * g);
    let poles: Vec<V> = [0.0, 1.0 / 3.0, 1.0, 2.0, 8.0 / 3.0, 3.0].map(at).to_vec();
    let pts: Vec<V> = (0..=30).map(|i| at(i as f64 / 10.0)).collect();
    let f = fit(&pts, 6, false, 3).unwrap();
    for (got, want) in f.poles.iter().zip(&poles) {
        assert!((got.x - want.x).hypot(got.y - want.y) < 1e-9, "{got:?} {want:?}");
    }
}

#[test]
fn an_open_fit_pins_both_ends_and_follows_a_sampled_cubic() {
    let pts = samples(&curve(false), 72);
    let f = fit(&pts, 6, false, 3).unwrap();
    assert_eq!((f.poles.len(), f.closed, f.degree()), (6, false, 3));
    assert_eq!((f.poles[0], f.poles[5]), (pts[0], pts[72]));
    assert!(worst(&f, &pts) < 0.02 * size(&pts), "worst {}", worst(&f, &pts));
}

#[test]
fn a_closed_fit_pins_no_pole_and_follows_the_closed_curve() {
    let b = curve(true);
    let pts = samples(&b, 96);
    let f = fit(&pts, 6, true, 3).unwrap();
    assert_eq!((f.poles.len(), f.closed), (6, true));
    assert!(!f.poles.contains(&pts[0]));
    let within = fit_within(&pts, true, 6).unwrap();
    assert!(within.closed && within.poles.len() > 6);
    assert!(worst(&within, &pts) <= 0.002 * size(&pts), "worst {}", worst(&within, &pts));
}

#[test]
fn fit_refuses_too_few_samples_or_poles_and_a_zero_length() {
    let pts = samples(&curve(false), 12);
    assert_eq!(fit(&pts[..1], 4, false, 3), None);
    assert_eq!(fit(&pts, 1, false, 3), None);
    assert_eq!(fit(&pts, 2, true, 3), None);
    assert_eq!(fit(&[v(3.5, -2.0); 5], 4, false, 3), None);
    let line = fit(&[v(3.5, -2.0), v(17.25, 9.5)], 2, false, 3).unwrap();
    assert_eq!(line.poles, vec![v(3.5, -2.0), v(17.25, 9.5)]);
    let tri = fit(&samples(&curve(true), 30), 3, true, 3).unwrap();
    assert_eq!((tri.poles.len(), tri.degree()), (3, 2));
}

#[test]
fn fit_within_stops_at_the_first_pole_count_within_the_tolerance() {
    let pts = wave();
    let f = fit_within(&pts, false, 5).unwrap();
    let tol = 0.002 * size(&pts);
    assert_eq!(f.poles.len(), 16);
    assert!(worst(&f, &pts) <= tol);
    assert!(worst(&fit(&pts, 13, false, 3).unwrap(), &pts) > tol);
    assert_eq!(f, fit(&pts, 16, false, 3).unwrap());
}
