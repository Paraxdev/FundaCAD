use super::*;

fn axis(turns: Vec<(f64, bool, Vec<f64>)>) -> Axis {
    Axis { dir: DVec3::Z, at: DVec3::new(3.0, 4.0, 0.0), low: 0.0, high: 10.0, turns }
}

fn front() -> Frame {
    view_frame(&json!({"from": [0, -1, 0], "up": [0, 0, 1]})).unwrap()
}

#[test]
fn a_rounded_corner_gets_no_center_and_a_slot_end_does() {
    let quarter = axis(vec![(2.0, false, vec![0.0, 0.8, 1.57])]);
    let half = axis(vec![(2.0, false, vec![0.0, 1.57, PI])]);
    let bored = axis(vec![(2.0, true, vec![]), (5.0, true, vec![]), (9.0, false, vec![0.0, 1.0])]);
    assert_eq!((quarter.radius(), half.radius(), bored.radius()), (None, Some(2.0), Some(5.0)));
}

#[test]
fn a_hole_is_a_center_end_on_and_a_line_from_the_side() {
    let hole = || axis(vec![(2.0, true, vec![])]);
    let top = view_frame(&json!({"from": [0, 0, 1], "up": [0, 1, 0]})).unwrap();
    assert_eq!(rounds(&[hole(), hole()], &top), Rounds { centers: vec![[3.0, 4.0, 2.0]], axes: vec![] });
    assert_eq!(rounds(&[hole(), hole()], &front()), Rounds { centers: vec![], axes: vec![[3.0, 0.0, 3.0, 10.0]] });
    let tilted = view_frame(&json!({"from": [1, -1, 1], "up": [0, 0, 1]})).unwrap();
    assert_eq!(rounds(&[hole()], &tilted), Rounds::default());
}

#[test]
fn a_view_needs_two_directions_that_are_not_parallel() {
    assert_eq!((front().x, front().y), ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
    for bad in [
        json!({}),
        json!({"from": [0, 0, 1]}),
        json!({"from": [0, 0, 1], "up": [0, 0, -2]}),
        json!({"from": [0, 0, 0], "up": [0, 1, 0]}),
        json!({"from": [0, 1], "up": [0, 0, 1]}),
    ] {
        assert!(view_frame(&bad).is_err(), "{bad}");
    }
}

#[test]
fn mesh_pieces_join_into_one_line_and_a_line_is_the_same_either_way_round() {
    let l = |a, b| Seg::Line(a, b);
    let one = joined(vec![l([0.0, 0.0], [1.0, 0.0]), l([2.0, 1.0], [1.0, 0.0]), l([2.0, 1.0], [3.0, 3.0])]);
    assert_eq!(one.len(), 1);
    assert_eq!(key(&one[0]), key(&Seg::Poly(vec![[0.0, 0.0], [1.0, 0.0], [2.0, 1.0], [3.0, 3.0]])));
    assert_eq!(key(&l([0.0, 0.0], [1.0, 2.0])), key(&l([1.0, 2.0], [0.0, 0.0])));
}
