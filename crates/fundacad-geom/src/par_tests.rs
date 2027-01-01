use super::*;
use crate::kernel;

#[test]
fn shapes_that_share_only_an_edge_are_healed_on_one_thread() {
    let sides = kernel::subshapes(&kernel::make_box(1.0, 1.0, 1.0).unwrap(), Kind::Face);
    let edges = |s: &Shape| tshapes(s, Kind::Edge);
    let beside = sides[1..].iter().find(|s| edges(s).iter().any(|e| edges(&sides[0]).contains(e))).unwrap();
    let apart = kernel::make_box(1.0, 1.0, 1.0).unwrap();
    let shapes = [&sides[0], &apart, beside];
    assert_eq!(share_groups(&shapes).len(), 3);
    let mut groups = touch_groups(&shapes);
    groups.sort();
    assert_eq!(groups, [vec![0, 2], vec![1]]);
}
