use std::f64::consts::TAU;

use glam::DVec2;

use super::*;

fn ring(c: DVec2, r: f64) -> Vec<DVec2> {
    (0..=64).map(|k| c + DVec2::from_angle(k as f64 / 64.0 * TAU) * r).collect()
}

fn square(h: f64) -> Vec<DVec2> {
    [(-h, -h), (h, -h), (h, h), (-h, h), (-h, -h)].map(|(x, y)| DVec2::new(x, y)).to_vec()
}

fn holding(cells: &[Vec<DVec2>], p: DVec2) -> usize {
    cells.iter().filter(|c| contains(c, p)).count()
}

#[test]
fn apart_circles_do_not_cross() {
    let g = [Group::of(&ring(DVec2::ZERO, 1.0)), Group::of(&ring(DVec2::new(5.0, 0.0), 1.0))];
    assert!(!crossing(&g));
}

#[test]
fn two_overlapping_circles_make_three_cells() {
    let g = [Group::of(&ring(DVec2::ZERO, 1.0)), Group::of(&ring(DVec2::new(1.0, 0.0), 1.0))];
    assert!(crossing(&g));
    let cells = trace(&planarize(&g));
    assert_eq!(cells.len(), 3);
    for p in [DVec2::new(-0.5, 0.0), DVec2::new(0.5, 0.0), DVec2::new(1.5, 0.0)] {
        assert_eq!(holding(&cells, p), 1, "{p} lies in one cell");
    }
}

#[test]
fn a_ring_of_six_circles_offers_the_middle_and_every_lens() {
    let g: Vec<Group> = (0..6).map(|k| Group::of(&ring(DVec2::from_angle(k as f64 / 6.0 * TAU) * 3.0, 1.8))).collect();
    let cells = trace(&planarize(&g));
    assert_eq!(cells.len(), 13, "6 lenses, 6 outer parts and the middle");
    assert_eq!(holding(&cells, DVec2::ZERO), 1);
}

#[test]
fn circles_overhanging_the_face_split_along_its_edge() {
    let circles: Vec<Vec<DVec2>> = (0..6).map(|k| ring(DVec2::from_angle(k as f64 / 6.0 * TAU) * 4.0, 1.5)).collect();
    let g: Vec<Group> = circles.iter().map(|c| Group::of(c)).collect();
    assert!(!crossing(&g));
    let loops: Vec<Vec<DVec2>> = circles.iter().map(|c| c[..c.len() - 1].to_vec()).collect();
    let cells = split_by_footprint(&g, &loops, &[ring(DVec2::ZERO, 4.5)]).expect("the face edge reaches the circles");
    assert_eq!(cells.len(), 12, "each circle keeps its part on the face and its overhang");
    assert_eq!(holding(&cells, DVec2::new(4.0, 0.0)), 1);
    assert_eq!(holding(&cells, DVec2::new(5.2, 0.0)), 1);
    assert_eq!(holding(&cells, DVec2::ZERO), 0, "the face outside the sketch is no area");
}

#[test]
fn a_cut_away_from_the_sketch_splits_nothing() {
    let c = ring(DVec2::ZERO, 1.0);
    let g = [Group::of(&c)];
    assert!(split_by_footprint(&g, &[c[..64].to_vec()], &[square(10.0)]).is_none());
}
