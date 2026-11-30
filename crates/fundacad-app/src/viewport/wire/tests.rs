use fundacad_client::Body;

use super::*;

fn seg(a: [f32; 3], b: [f32; 3], faint: f32) -> Segment {
    Segment { a, b, faint }
}

#[test]
fn each_polyline_becomes_its_segments() {
    let mut b = Body::default();
    b.edges.points = [[0., 0., 0.], [1., 0., 0.], [5., 5., 5.], [6., 5., 5.], [6., 6., 5.], [9., 9., 9.]]
        .iter()
        .flatten()
        .copied()
        .collect();
    b.edges.counts = vec![2, 3, 1];
    assert_eq!(
        segments(&b),
        vec![
            seg([0., 0., 0.], [1., 0., 0.], 0.),
            seg([5., 5., 5.], [6., 5., 5.], 0.),
            seg([6., 5., 5.], [6., 6., 5.], 0.)
        ]
    );
    assert!(segments(&Body::default()).is_empty());
}

#[test]
fn a_tangent_edge_draws_faint() {
    let mut b = Body::default();
    b.edges.points =
        [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [1., 1., 0.], [2., 1., 0.]].iter().flatten().copied().collect();
    b.edges.counts = vec![2, 3];
    b.edges.smooth = vec![1];
    let faint: Vec<f32> = segments(&b).iter().map(|s| s.faint).collect();
    assert_eq!(faint, vec![0., 1., 1.]);
}

#[test]
fn the_width_is_fundacad_1s_in_device_pixels() {
    assert_eq!(uniform(1.0, false, 800, 600), [0.8, 1.0, 800.0, 600.0]);
    assert_eq!(uniform(2.0, false, 0, 600)[..3], [1.6, 1.0, 1.0]);
    assert_eq!(uniform(0.0, false, 10, 10)[0], 0.8);
}

#[test]
fn pickable_edges_are_fundacad_1s_emphasised_width() {
    assert_eq!(uniform(1.0, true, 800, 600)[0], 1.4);
    assert_eq!(uniform(2.0, true, 800, 600)[0], 2.8);
}
