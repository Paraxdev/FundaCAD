use glam::Vec3;

use super::outline;

#[test]
fn the_outline_runs_around_the_faces_and_not_across_them() {
    let p = |x: f32, y: f32| Vec3::new(x, y, 0.);
    let square = [[p(0., 0.), p(1., 0.), p(1., 1.)], [p(0., 0.), p(1., 1.), p(0., 1.)]];
    let o = outline(&square);
    assert_eq!(o.len(), 4);
    assert!(o.iter().all(|[a, b]| (*a - *b).length() == 1.), "the diagonal is inside: {o:?}");
    assert!(outline(&[]).is_empty());
}
