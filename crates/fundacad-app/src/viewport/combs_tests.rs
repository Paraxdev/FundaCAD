use fundacad_client::Edges;
use glam::Vec3;

use super::comb_lines;

fn arc(n: usize, r: f32) -> Edges {
    let mut points = Vec::new();
    for i in 0..n {
        let a = i as f32 / (n - 1) as f32 * std::f32::consts::FRAC_PI_2;
        points.extend([r * a.cos(), r * a.sin(), 0.]);
    }
    Edges { points, counts: vec![n as u32], ..Default::default() }
}

#[test]
fn a_straight_edge_has_no_comb() {
    let e = Edges { points: vec![0., 0., 0., 1., 0., 0., 2., 0., 0.], counts: vec![3], ..Default::default() };
    assert!(comb_lines([(&e, Vec3::ZERO)], 10.).is_empty());
}

#[test]
fn an_arc_grows_hairs_toward_its_centre_joined_at_the_tips() {
    let lines = comb_lines([(&arc(6, 5.), Vec3::ZERO)], 10.);
    // Four inner points: four hairs and three tip joins.
    assert_eq!(lines.len(), 7);
    let [base, tip] = lines[0];
    assert!(tip.length() < base.length());
    assert!(((tip - base).length() - 1.2).abs() < 1e-3);
}
