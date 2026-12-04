use super::*;

#[test]
fn a_selection_changed_mid_fade_starts_from_what_shows() {
    let mut b = Blend::default();
    b.retarget(&[(0, Some(vec![1]))], 1.0, true);
    b.retarget(&[(0, Some(vec![2]))], 1.0, false);
    assert_eq!(b.pair(0, 1), [1.0, 0.0]);
    assert_eq!(b.pair(0, 2), [0.0, 1.0]);
    b.retarget(&[(1, None)], 0.25, false);
    assert_eq!(b.pair(0, 1), [0.75, 0.0]);
    assert_eq!(b.pair(0, 2), [0.25, 0.0]);
    assert_eq!(b.pair(1, 7), [0.0, 1.0]);
}

#[test]
fn a_whole_body_blends_with_its_faces() {
    let from = Levels::of(&[(0, None)]);
    let to = Levels::of(&[(0, Some(vec![3]))]);
    let mid = from.blend(&to, 0.5);
    assert_eq!(mid.at(0, 3), 1.0);
    assert_eq!(mid.at(0, 4), 0.5);
    assert_eq!(mid.at(1, 4), 0.0);
}

#[test]
fn a_snap_lands_at_once() {
    let mut b = Blend::default();
    b.retarget(&[(0, None)], 1.0, true);
    assert_eq!(b.pair(0, 0), [1.0, 1.0]);
}

#[test]
fn settled_faces_do_not_pile_up() {
    let mut b = Blend::default();
    for f in 0..50 {
        b.retarget(&[(0, Some(vec![f]))], 1.0, false);
    }
    assert!(b.from.bodies[&0].1.len() <= 2);
}

#[test]
fn a_cleared_blend_selects_nothing_and_matches_an_empty_selection() {
    let b = Blend::default();
    assert_eq!(b.to, Levels::of(&[]), "a stale rewrite from it retargets nothing");
    assert_eq!(b.pair(0, 4), [0.0, 0.0]);
    assert_eq!(b.whole(0), [0.0, 0.0]);
}

#[test]
fn only_bodies_a_fade_touches_can_show_any_selection() {
    let mut b = Blend::default();
    assert!((0..4).all(|i| !b.touches(i)));
    b.retarget(&[(3, Some(vec![17, 5])), (7, None)], 1.0, true);
    b.retarget(&[(2, Some(vec![9]))], 0.25, false);
    let touched: Vec<usize> = (0..9).filter(|&i| b.touches(i)).collect();
    assert_eq!(touched, vec![2, 3, 7]);
    for i in (0..9).filter(|i| !touched.contains(i)) {
        assert!([0, 5, 9, 17, 40].iter().all(|&f| b.pair(i, f) == [0.0, 0.0]), "body {i}");
    }
    assert_eq!(b.pair(3, 17), [1.0, 0.0]);
    assert_eq!(b.pair(7, 40), [1.0, 0.0]);
    assert_eq!(b.pair(2, 9), [0.0, 1.0]);
}
