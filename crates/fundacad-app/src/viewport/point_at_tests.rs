use std::sync::Arc;

use super::*;
use crate::viewport::scene::tests::block;

/// Two blocks, the first 5 by 5 by 2 from (2, -1, 3).
fn scene() -> (Scene, Vec<Lines>) {
    let mut s = Scene::default();
    let mut two = block(Vec3::splat(20.), Vec3::splat(30.), "f2");
    two.id = "body2".into();
    let mut one = block(Vec3::new(2., -1., 3.), Vec3::new(7., 4., 5.), "f1");
    one.id = "body1".into();
    s.set(&[Arc::new(one), Arc::new(two)]);
    let first = vec![
        vec![Vec3::new(2., -1., 5.), Vec3::new(7., -1., 5.)],
        vec![Vec3::new(7., -1., 5.), Vec3::new(7., 4., 5.)],
        vec![Vec3::new(2., 4., 3.), Vec3::new(2., 4., 5.)],
    ];
    (s, vec![Arc::new(first), Arc::default()])
}

fn span(lines: &[Vec<Vec3>]) -> (Vec3, Vec3) {
    let all = lines.iter().flatten();
    all.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

#[test]
fn a_face_is_outlined_by_its_four_sides() {
    let (s, l) = scene();
    let top = outline(&s, &l, "body1:top").unwrap();
    assert_eq!(top.len(), 4, "the diagonal its two triangles share is left out");
    assert_eq!(span(&top), (Vec3::new(2., -1., 5.), Vec3::new(7., 4., 5.)));
    assert_eq!(span(&outline(&s, &l, "body1:near=2,1,4").unwrap()).1.x, 2.);
}

#[test]
fn an_edge_is_named_by_the_faces_it_joins() {
    let (s, l) = scene();
    let front = outline(&s, &l, "body1:between top front").unwrap();
    assert_eq!(front, vec![vec![Vec3::new(2., -1., 5.), Vec3::new(7., -1., 5.)]]);
    assert_eq!(outline(&s, &l, "body1:shortest").unwrap()[0].len(), 2);
}

#[test]
fn a_miss_says_what_would_answer() {
    let (s, l) = scene();
    let (why, near) = outline(&s, &l, "top").unwrap_err();
    assert_eq!((why.as_str(), &near[..]), ("2 bodies, name one", &["body1:top".to_string(), "body2:top".into()][..]));
    assert_eq!(outline(&s, &l, "body9:top").unwrap_err().1, ["body1", "body2"]);
    assert!(outline(&s, &l, "body1:sideways").unwrap_err().0.contains("cannot read face selector"));
}
