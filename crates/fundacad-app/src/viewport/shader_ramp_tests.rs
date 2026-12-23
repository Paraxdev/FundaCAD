use super::*;
use crate::viewport::shader_graph;

const BW: [(f32, u32); 2] = [(0.0, 0x000000), (1.0, 0xffffff)];

#[test]
fn the_text_reads_back_as_the_same_stops() {
    let stops = vec![(0.0, 0x102030), (0.333, 0xff0000), (1.0, 0x0000ff)];
    assert_eq!(text(&stops), "0:#102030;0.333:#ff0000;1:#0000ff");
    assert_eq!(shader_graph::stops(Some(&text(&stops))), stops);
}

#[test]
fn an_added_stop_takes_the_colour_already_there() {
    let (stops, k) = add(&BW, 0.5).unwrap();
    assert_eq!((k, stops.len()), (1, 3));
    assert_eq!(stops[1].1, 0xbcbcbc, "half of white in linear light");
    let (outer, k) = add(&[(0.3, 0xff0000), (0.8, 0x00ff00)], 0.1).unwrap();
    assert_eq!((k, outer[0]), (0, (0.1, 0xff0000)));
    let full: Vec<_> = (0..MAX_STOPS).map(|k| (k as f32 / 20.0, 0)).collect();
    assert!(add(&full, 0.9).is_none());
}

#[test]
fn a_moved_stop_passes_its_neighbours_and_stays_inside() {
    let stops = [(0.0, 1), (0.5, 2), (1.0, 3)];
    assert_eq!(shift(&stops, 0, 0.7), Some((vec![(0.5, 2), (0.7, 1), (1.0, 3)], 1)));
    assert_eq!(shift(&stops, 1, -4.0), Some((vec![(0.0, 1), (0.0, 2), (1.0, 3)], 1)));
    assert_eq!(shift(&stops, 1, 4.0).unwrap().0[2], (1.0, 2));
    assert_eq!(shift(&stops, 3, 0.5), None);
}

#[test]
fn the_last_two_stops_stay() {
    assert_eq!(remove(&BW, 0), None);
    assert_eq!(remove(&[(0.0, 1), (0.5, 2), (1.0, 3)], 1), Some(vec![(0.0, 1), (1.0, 3)]));
    assert_eq!(remove(&[(0.0, 1), (0.5, 2), (1.0, 3)], 3), None);
}

#[test]
fn a_recolour_changes_one_stop() {
    assert_eq!(recolour(&BW, 1, 0x123456), Some(vec![(0.0, 0), (1.0, 0x123456)]));
    assert_eq!(recolour(&BW, 2, 0), None);
}

#[test]
fn a_press_takes_the_nearest_handle_in_reach() {
    let stops = [(0.2, 1), (0.3, 2), (0.3, 3)];
    assert_eq!(grab(&stops, 0.21, 0.05), Some(0));
    assert_eq!(grab(&stops, 0.29, 0.05), Some(2), "the one drawn on top");
    assert_eq!(grab(&stops, 0.6, 0.05), None);
}
