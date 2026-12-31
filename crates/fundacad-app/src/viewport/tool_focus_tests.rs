use glam::Vec3;
use gpui::{bounds, point, px, size};

use super::{around, corners};

#[test]
fn a_box_has_eight_corners_between_its_ends() {
    let (lo, hi) = (Vec3::new(-1., 2., 3.), Vec3::new(4., 5., 6.));
    let all: Vec<Vec3> = corners((lo, hi)).collect();
    assert_eq!((all.len(), all[0], all[7]), (8, lo, hi));
    assert!((1..8).all(|i| !all[..i].contains(&all[i])));
}

#[test]
fn what_is_out_of_view_is_cut_off() {
    let view = bounds(point(px(100.), px(50.)), size(px(400.), px(300.)));
    let boxed = |points: &[(f32, f32)]| around(points.iter().map(|p| point(px(p.0), px(p.1))), view);
    assert_eq!(boxed(&[(150., 60.), (120., 90.)]), Some(bounds(point(px(120.), px(60.)), size(px(30.), px(30.)))));
    assert_eq!(boxed(&[(0., 0.), (900., 900.)]), Some(view));
    assert_eq!(boxed(&[(0., 0.), (90., 40.)]), None);
    assert_eq!(boxed(&[]), None);
}
