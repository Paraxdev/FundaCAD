use fundacad_client::Body;
use serde_json::json;

use super::*;
use crate::shell::stress::model::new_support;

/// A bore of radius 3 along Z from 0 to 10 through (1, 2), as stressTools.test.ts has it.
fn bore() -> (Vec<DVec3>, Vec<DVec3>) {
    let (mut points, mut normals) = (Vec::new(), Vec::new());
    let n = 24;
    for i in 0..n {
        let a = std::f64::consts::TAU * i as f64 / n as f64;
        let b = std::f64::consts::TAU * (i + 1) as f64 / n as f64;
        let p = |t: f64, z: f64| DVec3::new(1. + 3. * t.cos(), 2. + 3. * t.sin(), z);
        points.extend([p(a, 0.), p(b, 0.), p(a, 10.), p(b, 0.), p(b, 10.), p(a, 10.)]);
        let m = (a + b) / 2.;
        normals.extend([DVec3::new(-m.cos(), -m.sin(), 0.); 2]);
    }
    (points, normals)
}

#[test]
fn a_pinned_holes_axis_runs_through_its_centre_past_both_ends() {
    let (points, normals) = bore();
    let (from, to) = pin_axis_segment(&points, &normals).unwrap();
    for end in [from, to] {
        assert!((end.x - 1.).abs() < 1e-6 && (end.y - 2.).abs() < 1e-6, "{end}");
    }
    let (lo, hi) = (from.z.min(to.z), from.z.max(to.z));
    // The margin is the radius, as a quarter of the 10 long bore is less.
    assert!((lo + 3.).abs() < 1e-6 && (hi - 13.).abs() < 1e-6, "{lo} {hi}");
}

#[test]
fn a_flat_face_has_no_axis() {
    let pts = [[0., 0., 0.], [10., 0., 0.], [10., 10., 0.], [0., 0., 0.], [10., 10., 0.], [0., 10., 0.]];
    let pts: Vec<DVec3> = pts.into_iter().map(DVec3::from_array).collect();
    assert_eq!(pin_axis_segment(&pts, &[DVec3::Z, DVec3::Z]), None);
}

#[test]
fn a_circle_fit_finds_centre_and_radius() {
    let pts: Vec<(f64, f64)> =
        (0..8).map(|k| k as f64 * 0.7).map(|t| (4. + 2. * t.cos(), -1. + 2. * t.sin())).collect();
    let (cx, cy, r, rms) = fit_circle(&pts).unwrap();
    assert!((cx - 4.).abs() < 1e-9 && (cy + 1.).abs() < 1e-9 && (r - 2.).abs() < 1e-9 && rms < 1e-9);
    assert_eq!(fit_circle(&[(0., 0.), (1., 1.), (2., 2.)]), None);
}

#[test]
fn each_cylindrical_face_of_a_pinned_support_gets_an_axis_in_its_colour() {
    let (points, _) = bore();
    let mut positions: Vec<f32> = points.iter().flat_map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect();
    positions.extend([20., 0., 0., 30., 0., 0., 30., 10., 0.]);
    let tris = points.len() / 3;
    let mut face_ids = vec![0; tris];
    face_ids.push(1);
    let b =
        Body { id: "b".into(), positions, indices: (0..tris as u32 * 3 + 3).collect(), face_ids, ..Default::default() };
    let mut s = Setup::new(Some("b".into()));
    s.supports = vec![new_support(1)];
    s.supports[0].faces.selectors = vec![json!({"by": "all"})];
    assert!(pin_axes(&s, Some(&b)).is_empty());
    s.supports[0].kind = SupportKind::Pinned;
    let axes = pin_axes(&s, Some(&b));
    assert_eq!(axes.len(), 1);
    assert_eq!(axes[0].color, 0xc58cff);
    assert!((axes[0].from[0] - 1.).abs() < 1e-4 && (axes[0].to[1] - 2.).abs() < 1e-4, "{:?}", axes[0]);
    assert!(pin_axes(&s, None).is_empty());
}

#[test]
fn a_quarter_round_fillet_strip_turns_about_its_own_axis() {
    // wall-bracket.funda's corner fillet as the engine meshes it: radius 4 about (9, y, 51), y from -12 to -4.5.
    let (mut points, mut normals) = (Vec::new(), Vec::new());
    let at = |k: usize, y: f64| {
        let a = std::f64::consts::PI + std::f64::consts::FRAC_PI_2 * k as f64 / 18.;
        DVec3::new(9. + 4. * a.cos(), y, 51. - 4. * a.sin())
    };
    for k in 0..18 {
        for t in [[at(k + 1, -12.), at(k, -12.), at(k, -4.5)], [at(k + 1, -12.), at(k, -4.5), at(k + 1, -4.5)]] {
            normals.push((t[1] - t[0]).cross(t[2] - t[0]));
            points.extend(t);
        }
    }
    let (from, to) = pin_axis_segment(&points, &normals).unwrap();
    for end in [from, to] {
        assert!((end.x - 9.).abs() < 1e-6 && (end.z - 51.).abs() < 1e-6, "{end}");
    }
    assert!((from.y.min(to.y) + 16.).abs() < 1e-6 && (from.y.max(to.y) + 0.5).abs() < 1e-6, "{from} {to}");
}
