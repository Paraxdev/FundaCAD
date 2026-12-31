use glam::Vec3;

use super::Drift;

const TOL: f32 = 1e-3;

fn line(a: [f32; 3], b: [f32; 3]) -> Vec<Vec3> {
    vec![a.into(), b.into()]
}

fn arc(center: Vec3, r: f32, from: f32, to: f32) -> Vec<Vec3> {
    let at = |i: usize| (from + (to - from) * i as f32 / 12.0).to_radians();
    (0..=12).map(|i| center + Vec3::new(at(i).cos(), at(i).sin(), 0.0) * r).collect()
}

#[test]
fn an_edge_is_found_by_its_place_whatever_its_number() {
    let was =
        [line([0., 0., 0.], [30., 0., 0.]), line([0., 0., 12.], [30., 0., 12.]), line([5., 9., 0.], [10., 9., 0.])];
    let mut d = Drift::default();
    d.moved([Vec3::Z * 8.0, Vec3::ZERO]);
    let now = [was[2].clone(), line([30., 0., 20.], [0., 0., 20.]), was[0].clone()];
    assert_eq!([0, 1, 2].map(|i| d.find(&was, i, &now, TOL)), [Some(2), Some(1), Some(0)]);
    assert_eq!(Drift::default().find(&was, 1, &now, TOL), None, "nothing says it went up");
}

#[test]
fn an_edge_that_could_be_either_of_two_is_not_found() {
    let row = |z: f32| line([0., 0., z], [30., 0., z]);
    let mut d = Drift::default();
    d.moved([Vec3::Z * 8.0]);
    assert_eq!(d.find(&[row(0.)], 0, &[row(0.), row(8.)], TOL), None);
    assert_eq!(d.find(&[row(0.), row(8.)], 1, &[row(8.)], TOL), None, "the lower one may have come up to it");
}

#[test]
fn an_edge_grows_with_one_end_and_a_round_with_its_corner() {
    let mut d = Drift::default();
    d.moved([Vec3::X * 30.0]);
    let grown = [line([5., 9., 0.], [15., 9., 0.]), line([0., 0., 0.], [60., 0., 0.])];
    assert_eq!(d.find(&[line([0., 0., 0.], [30., 0., 0.])], 0, &grown, TOL), Some(1));

    let mut d = Drift::default();
    d.grew(2.0);
    let round = |r: f32| arc(Vec3::new(30. - r, 20. - r, 0.), r, 0., 90.);
    let other = arc(Vec3::new(6., 14., 0.), 6., 90., 180.);
    assert_eq!(d.find(&[round(4.)], 0, &[other.clone(), round(6.)], TOL), Some(1));
    assert_eq!(d.find(&[round(4.)], 0, &[other], TOL), None);
    let beside = line([0., 20., 0.], [26., 20., 0.]);
    assert_eq!(d.find(&[beside], 0, &[line([0., 20., 0.], [24., 20., 0.])], TOL), Some(0));
    let ring = |r: f32| arc(Vec3::ONE, r, 0., 360.);
    assert_eq!(d.find(&[ring(4.)], 0, &[ring(5.), ring(6.)], TOL), Some(1));
}
