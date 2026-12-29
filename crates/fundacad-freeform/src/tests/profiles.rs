use std::f64::consts::{PI, TAU};

use super::*;
use crate::profile::*;
use crate::vec3::{cross, dot, length, sub};

fn round(c: P2, r: f64, from: f64, to: f64, n: usize) -> Vec<P2> {
    (0..=n)
        .map(|i| from + (to - from) * i as f64 / n as f64)
        .map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()])
        .collect()
}

fn circle(r: f64) -> Vec<P2> {
    round([0.0, 0.0], r, 0.0, TAU, 64)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<P2> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

fn slot() -> Vec<P2> {
    let mut out = round([20.0, 0.0], 5.0, -PI / 2.0, PI / 2.0, 32);
    out.extend(round([-20.0, 0.0], 5.0, PI / 2.0, 1.5 * PI, 32));
    out
}

fn ell() -> Vec<P2> {
    vec![[0.0, 0.0], [40.0, 0.0], [40.0, 10.0], [10.0, 10.0], [10.0, 30.0], [0.0, 30.0]]
}

fn none(_: P2, _: P2) -> bool {
    false
}

fn loops(outlines: &[Vec<P2>], count: usize) -> Vec<Loop> {
    outlines.iter().map(|o| trace(o, count, &none).unwrap()).collect()
}

fn usual(outlines: &[Vec<P2>]) -> usize {
    outlines.iter().map(|o| need(o, true, &none).usual).max().unwrap()
}

/// The volume the smooth surface encloses.
fn held(cage: &Cage) -> f64 {
    let mut fine = cage.clone();
    for _ in 0..3 {
        fine.refine().unwrap();
    }
    fine.points = fine.spots().unwrap();
    fine.volume()
}

fn sound(cage: &Cage) {
    cage.check().unwrap();
    assert!(cage.is_closed());
}

fn near(a: f64, b: f64, part: f64) {
    assert!((a - b).abs() <= b.abs() * part, "{a} should be {b}");
}

#[test]
fn a_raised_outline_holds_what_the_drawn_one_does() {
    let slot_area = 40.0 * 10.0 + PI * 25.0;
    let cases: [(Vec<Vec<P2>>, f64, f64); 6] = [
        (vec![rect(0.0, 0.0, 40.0, 20.0)], 800.0, 1e-9),
        (vec![ell()], 600.0, 1e-9),
        (vec![circle(10.0)], PI * 100.0, 0.01),
        (vec![slot()], slot_area, 0.02),
        (vec![circle(10.0), circle(4.0)], PI * 84.0, 0.01),
        (vec![rect(-20.0, -20.0, 40.0, 40.0), circle(5.0), rect(10.0, 10.0, 4.0, 4.0)], 1584.0 - PI * 25.0, 0.01),
    ];
    for (outlines, area, part) in cases {
        let least = usual(&outlines);
        for count in [least, least + 3, least + 8] {
            for height in [12.0, -12.0] {
                let cage = extrude(&loops(&outlines, count), height, 2).unwrap();
                sound(&cage);
                near(held(&cage), area * 12.0, part);
                assert!(cage.points.iter().all(|p| p[2] * height >= -1e-9 && p[2].abs() < 12.0 + 1e-6));
            }
        }
    }
}

#[test]
fn an_outline_drawn_the_other_way_round_gives_the_same_body() {
    let back = |mut o: Vec<P2>| {
        o.reverse();
        o
    };
    let cage = extrude(&loops(&[back(ell())], 6), 5.0, 1).unwrap();
    sound(&cage);
    near(held(&cage), 3000.0, 1e-9);
    let cage = extrude(&loops(&[back(circle(10.0)), circle(4.0)], 8), 5.0, 1).unwrap();
    sound(&cage);
    near(held(&cage), PI * 84.0 * 5.0, 0.01);
}

#[test]
fn a_rectangle_gets_square_faces_and_a_circle_faces_round_its_middle() {
    let cage = extrude(&loops(&[rect(0.0, 0.0, 40.0, 20.0)], 12), 10.0, 1).unwrap();
    assert!(cage.faces.iter().all(|f| f.len() == 4));
    assert_eq!(cage.faces.len(), 12 + 2 * 8);
    let cage = extrude(&loops(&[circle(10.0)], 8), 10.0, 1).unwrap();
    assert_eq!((cage.faces.len(), cage.points.len()), (8 + 2 * 4, 18));
}

#[test]
fn an_area_with_holes_gets_no_narrow_faces() {
    let hole = |x: f64| circle(9.0).iter().map(|p| [p[0] + x, p[1]]).collect::<Vec<_>>();
    let outlines = [rect(-40.0, -22.0, 80.0, 44.0), hole(-20.0), hole(20.0)];
    let cage = extrude(&loops(&outlines, usual(&outlines)), 20.0, 1).unwrap();
    sound(&cage);
    let mut narrowest = f64::MAX;
    for f in cage.faces.iter().filter(|f| f.iter().all(|&k| cage.points[k as usize][2] == 20.0)) {
        for i in 0..f.len() {
            let [a, b, c] = [0, 1, 2].map(|j| cage.points[f[(i + j) % f.len()] as usize]);
            let (u, v) = (sub(a, b), sub(c, b));
            let corner = length(cross(u, v)).atan2(dot(u, v)).to_degrees();
            narrowest = narrowest.min(corner);
        }
    }
    assert!(narrowest > 10.0, "{narrowest}");
}

#[test]
fn an_outline_asks_for_what_its_shape_needs() {
    let ask = |o: &[P2]| need(o, true, &none);
    assert_eq!(ask(&rect(0.0, 0.0, 40.0, 20.0)), Need { least: 4, usual: 4, even: true });
    assert_eq!(ask(&circle(3.0)), Need { least: 4, usual: 8, even: false });
    assert_eq!(ask(&ell()), Need { least: 6, usual: 6, even: false });
    assert_eq!(ask(&slot()).least, 6);
    let half = round([0.0, 0.0], 5.0, -PI / 2.0, PI / 2.0, 32);
    assert_eq!(ask(&half), Need { least: 3, usual: 5, even: false });
}

#[test]
fn corners_stay_where_they_were_drawn_and_curves_are_kept_to() {
    let l = trace(&ell(), 15, &none).unwrap();
    assert_eq!(l.points.len(), 15);
    for c in ell() {
        let at = l.points.iter().position(|p| *p == c).expect("the corner is a point");
        assert!(l.sharp[at]);
    }
    assert_eq!(l.sharp.iter().filter(|s| **s).count(), 6);
    for n in [5, 7, 8, 11] {
        let l = trace(&circle(10.0), n, &none).unwrap();
        assert_eq!(l.points.len(), n);
        assert!(l.points.iter().all(|p| (p[0].hypot(p[1]) - 10.0).abs() < 1e-3), "{l:?}");
        assert!(l.sharp.iter().all(|s| !s));
    }
}

#[test]
fn a_turned_outline_closes_on_the_axis_and_beside_it() {
    let on_axis = |a: P2, b: P2| a[0] == 0.0 && b[0] == 0.0;
    let turned = |o: &[Vec<P2>], count: usize, angle: f64, n: usize| {
        let loops: Vec<Loop> = o.iter().map(|o| trace(o, count, &on_axis).unwrap()).collect();
        let cage = lathe(&loops, angle, n).unwrap();
        sound(&cage);
        cage
    };
    let block = rect(0.0, 0.0, 10.0, 20.0);
    near(held(&turned(&[block.clone()], 4, TAU, 8)), PI * 2000.0, 0.01);
    near(held(&turned(&[block.clone()], 7, TAU, 8)), PI * 2000.0, 0.01);
    near(held(&turned(&[block], 6, PI / 2.0, 3)), PI * 500.0, 0.01);
    near(held(&turned(&[rect(10.0, 0.0, 5.0, 20.0)], 4, TAU, 10)), PI * 125.0 * 20.0, 0.01);
    near(held(&turned(&[rect(10.0, 0.0, 5.0, 20.0)], 4, PI, 5)), PI * 62.5 * 20.0, 0.01);
    let mut half = round([0.0, 0.0], 10.0, -PI / 2.0, PI / 2.0, 32);
    (half[0][0], half[32][0]) = (0.0, 0.0);
    near(held(&turned(&[half], 5, TAU, 8)), PI * 4000.0 / 3.0, 0.02);
    let ring: Vec<P2> = circle(4.0).iter().map(|p| [p[0] + 20.0, p[1]]).collect();
    let hole: Vec<P2> = circle(2.0).iter().map(|p| [p[0] + 20.0, p[1]]).collect();
    let cage = turned(&[ring, hole], 8, TAU, 10);
    assert_eq!(cage.pieces().len(), 2);
    near(held(&cage), 2.0 * PI * 20.0 * PI * 12.0, 0.02);
}

#[test]
fn a_path_keeps_its_ends_and_corners() {
    let bent = [[0.0, 0.0], [50.0, 0.0], [50.0, 30.0]];
    let way = walk(&bent, 6, false);
    assert_eq!(way.len(), 7);
    assert!(bent.iter().all(|p| way.contains(p)));
    assert_eq!(need(&bent, false, &none), Need { least: 2, usual: 4, even: false });
    let around = walk(&circle(10.0), 8, true);
    assert_eq!((around.len(), around[0]), (9, around[8]));
    let flat = |p: P2| [p[0], p[1], 0.0];
    let pipe = tube(&way.iter().copied().map(flat).collect::<Vec<_>>(), 2.0, 8, true);
    sound(&pipe);
    near(held(&pipe), PI * 4.0 * 80.0, 0.06);
    let straight = tube(&[[0.0; 3], [30.0, 0.0, 0.0]], 2.0, 8, true);
    near(held(&straight), PI * 4.0 * 30.0, 0.01);
}

#[test]
fn a_line_that_only_runs_back_leads_nowhere() {
    let back = [[0.0, 0.0], [10.0, 0.0], [0.0, 0.0]];
    let n = need(&back, true, &none);
    assert_eq!(n.usual, 0);
    assert!(walk(&back, 8, true).is_empty());
}

#[test]
fn a_shallow_bend_stays_in_a_path() {
    let (a, b): (P2, P2) = ([0.0, 0.0], [30.0, 0.0]);
    let turn = 20f64.to_radians();
    let c = [b[0] + 30.0 * turn.cos(), 30.0 * turn.sin()];
    for count in [3, 4, 9] {
        let way = walk(&[a, b, c], count, false);
        assert!(way.iter().any(|p| (p[0] - b[0]).hypot(p[1] - b[1]) < 1e-9), "{count}: {way:?}");
    }
}

#[test]
fn a_low_gable_keeps_its_ridge() {
    let house = vec![[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [20.0, 23.0], [0.0, 20.0]];
    let l = trace(&house, 5, &none).unwrap();
    let ridge = l.points.iter().position(|p| *p == [20.0, 23.0]);
    assert!(ridge.is_some_and(|i| l.sharp[i]), "{l:?}");
    let cage = extrude(&loops(&[house], 5), 10.0, 1).unwrap();
    sound(&cage);
    near(held(&cage), 860.0 * 10.0, 1e-3);
}

#[test]
fn a_hole_beyond_a_coarse_rim_is_noticed() {
    let turn = PI / 8.0;
    let hole = round([44.0 * turn.cos(), 44.0 * turn.sin()], 3.0, 0.0, TAU, 64);
    let at = |n| [trace(&circle(50.0), n, &none).unwrap(), trace(&hole, 8, &none).unwrap()];
    assert!((3..9).all(|n| clashing(&at(n))), "across it or all outside");
    assert!(!clashing(&at(32)));
    assert!(!clashing(&loops(&[ell()], 6)));
}
