use glam::DVec3;

use super::*;

const BASE: DVec3 = DVec3::new(4.0, -7.5, 2.25);

fn axis() -> DVec3 {
    DVec3::new(2.0, -1.0, 3.0).normalize()
}

/// Two rings at heights -1.5 and 4 along the axis, `n` vertices from `from` to `to` degrees each, normals out, or
/// in for a bore.
fn cylinder(radius: f64, from: f64, to: f64, n: usize, bore: bool) -> (Vec<DVec3>, Vec<DVec3>) {
    let u = axis().any_orthonormal_vector();
    let v = axis().cross(u);
    let (mut pts, mut ns) = (vec![], vec![]);
    for h in [-1.5, 4.0] {
        for k in 0..n {
            let a = (from + (to - from) * k as f64 / (n - 1).max(1) as f64).to_radians();
            let out = u * a.cos() + v * a.sin();
            pts.push(BASE + axis() * h + out * radius);
            ns.push(if bore { -out } else { out });
        }
    }
    (pts, ns)
}

fn ring(n: usize) -> (f64, f64) {
    (0.0, 360.0 - 360.0 / n as f64)
}

fn sphere(centre: DVec3, radius: f64, lat: (f64, f64), lon: (f64, f64)) -> (Vec<DVec3>, Vec<DVec3>) {
    let (mut pts, mut ns) = (vec![], vec![]);
    for i in 0..5 {
        for j in 0..6 {
            let t = (lat.0 + (lat.1 - lat.0) * i as f64 / 4.0).to_radians();
            let p = (lon.0 + (lon.1 - lon.0) * j as f64 / 5.0).to_radians();
            let n = DVec3::new(t.cos() * p.cos(), t.cos() * p.sin(), t.sin());
            pts.push(centre + n * radius);
            ns.push(n);
        }
    }
    (pts, ns)
}

fn round_near(a: Round, b: Round) {
    let close = |x: DVec3, y: DVec3| (x - y).abs().max_element() < 1e-9;
    let ok = match (a, b) {
        (Round::Cylinder { point: p, axis: x, radius: r }, Round::Cylinder { point: q, axis: y, radius: s }) => {
            close(p, q) && close(x, y) && (r - s).abs() < 1e-9
        }
        (Round::Sphere { centre: c, radius: r }, Round::Sphere { centre: d, radius: s }) => {
            close(c, d) && (r - s).abs() < 1e-9
        }
        _ => false,
    };
    assert!(ok, "{a:?} != {b:?}");
}

fn fit_near(got: Option<Fit>, want: Fit) {
    let got = got.expect("a fit");
    round_near(got.round, want.round);
    assert_eq!((got.solid_inside, got.full), (want.solid_inside, want.full));
}

fn slanted(radius: f64) -> Round {
    Round::Cylinder { point: BASE + axis() * 1.25, axis: axis(), radius }
}

#[test]
fn a_full_shaft_on_a_slanted_axis_fits_whole() {
    let (lo, hi) = ring(12);
    let (p, n) = cylinder(4.5, lo + 7.0, hi + 7.0, 12, false);
    fit_near(fit(&p, &n), Fit { round: slanted(4.5), solid_inside: true, full: true });
}

#[test]
fn a_bore_reads_solid_outside() {
    let (lo, hi) = ring(12);
    let (p, n) = cylinder(4.5, lo, hi, 12, true);
    fit_near(fit(&p, &n), Fit { round: slanted(4.5), solid_inside: false, full: true });
}

#[test]
fn the_largest_gap_decides_full() {
    let full = |from: f64, to: f64, n: usize| {
        fit(&cylinder(3.2, from, to, n, false).0, &cylinder(3.2, from, to, n, false).1).unwrap().full
    };
    assert!(!full(10.0, 100.0, 7));
    assert!(!full(0.0, 300.0, 11));
    assert!(full(0.0, 301.0, 11), "a 59 degree gap reads full");
    let (lo, hi) = ring(8);
    assert!(full(lo, hi, 8));
    let (lo, hi) = ring(6);
    assert!(!full(lo, hi, 6), "a 60 degree gap is the boundary and reads partial");
}

#[test]
fn a_sphere_off_the_origin_fits_full_and_an_eighth_does_not() {
    let c = DVec3::new(-3.5, 6.25, 1.75);
    let (p, n) = sphere(c, 2.75, (-80.0, 80.0), (0.0, 300.0));
    fit_near(fit(&p, &n), Fit { round: Round::Sphere { centre: c, radius: 2.75 }, solid_inside: true, full: true });
    let (p, n) = sphere(c, 2.75, (5.0, 85.0), (5.0, 85.0));
    fit_near(fit(&p, &n), Fit { round: Round::Sphere { centre: c, radius: 2.75 }, solid_inside: true, full: false });
}

#[test]
fn a_cone_a_plane_and_too_few_vertices_do_not_fit() {
    let (p, n) = cylinder(4.5, 0.0, 330.0, 12, false);
    let u = axis().any_orthonormal_vector();
    let (mut cone, mut tilt) = (vec![], vec![]);
    for h in [2.0, 5.0] {
        for k in 0..10 {
            let a = f64::from(k * 33).to_radians();
            let out = u * a.cos() + axis().cross(u) * a.sin();
            cone.push(BASE + axis() * h + out * 0.6 * h);
            tilt.push((out - axis() * 0.6).normalize());
        }
    }
    assert_eq!(fit(&cone, &tilt), None);
    let plane: Vec<DVec3> =
        (0..8).map(|k| BASE + DVec3::new(k as f64 * 1.3, (k * k) as f64 * 0.4, -0.7 * k as f64)).collect();
    assert_eq!(fit(&plane, &vec![DVec3::new(1.0, 2.0, 2.0) / 3.0; 8]), None);
    assert_eq!(fit(&p[..5], &n[..5]), None);
    assert!(fit(&p[..6], &n[..6]).is_some());
}

#[test]
fn the_base_radius_is_the_selector_point_off_the_axis() {
    let at = BASE + axis() * 9.0 + axis().any_orthonormal_vector() * 3.175;
    assert!((base_radius(slanted(5.0), at) - 3.175).abs() < 1e-9);
    let c = DVec3::new(-3.5, 6.25, 1.75);
    let sphere = Round::Sphere { centre: c, radius: 2.0 };
    assert!((base_radius(sphere, c + DVec3::new(1.2, -1.6, 0.0)) - 2.0).abs() < 1e-9);
    assert_eq!(radial_at(sphere, c), None);
    let out = radial_at(slanted(5.0), at).unwrap();
    assert!((out - axis().any_orthonormal_vector()).length() < 1e-9);
}

fn resize_near(got: Resize, want: Resize) {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(
        close(got.radius, want.radius) && close(got.diameter, want.diameter) && close(got.distance, want.distance),
        "{got:?} != {want:?}"
    );
}

#[test]
fn a_resize_signs_the_distance_by_the_side() {
    resize_near(radial_resize(6.35, -1.2, true), Resize { radius: 5.15, diameter: 10.3, distance: -1.2 });
    resize_near(radial_resize(6.35, -1.2, false), Resize { radius: 5.15, diameter: 10.3, distance: 1.2 });
    resize_near(radial_resize(2.5, 0.75, false), Resize { radius: 3.25, diameter: 6.5, distance: -0.75 });
}

#[test]
fn a_resize_stops_at_a_tenth_of_the_radius() {
    resize_near(radial_resize(6.35, -5.715, true), Resize { radius: 0.635, diameter: 1.27, distance: -5.715 });
    resize_near(radial_resize(6.35, -5.716, true), Resize { radius: 0.635, diameter: 1.27, distance: -5.715 });
    resize_near(radial_resize(6.35, -40.0, false), Resize { radius: 0.635, diameter: 1.27, distance: 5.715 });
}

#[test]
fn a_typed_diameter_round_trips() {
    let delta = delta_for_diameter(6.35, 12.0);
    assert!((delta + 0.35).abs() < 1e-12);
    assert!((radial_resize(6.35, delta, true).diameter - 12.0).abs() < 1e-12);
}

#[test]
fn a_full_round_keeps_its_diameter_and_an_arc_its_radius() {
    let kept = |delta: f64, per_px: f64| {
        [true, false].map(|full| (follow_size(3.175, 0.0, delta, per_px, false, full) * 1e9).round() / 1e9)
    };
    assert_eq!(kept(0.46, 0.1), [0.475, 0.425], "7.27 is kept as 7.3 and 3.635 as 3.6");
    assert_eq!(kept(0.0, 0.1), [0.0, 0.0]);
}

#[test]
fn a_size_reads_off_the_round_itself_and_not_the_flat_that_was_picked() {
    let of =
        |radius| Fit { round: Round::Cylinder { point: BASE, axis: axis(), radius }, solid_inside: true, full: true };
    let u = axis().any_orthonormal_vector();
    let picked = BASE + axis() * 2.0 + u * 11.9;
    assert_eq!(exact_base(of(12.000_000_4), picked, 0.0), Some(12.0));
    assert_eq!(exact_base(of(15.0), picked, 3.0), Some(12.0), "grown by 3");
    assert_eq!(exact_base(of(15.0), picked, 0.0), None, "the fit of another size");
}
