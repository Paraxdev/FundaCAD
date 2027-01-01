use super::*;
use crate::vec3::*;

const PLAIN: Mirror = Mirror::NONE;

fn shift(cage: &Cage, other: &Cage) -> f64 {
    let spots = |c: &Cage, n| {
        let s = Smooth::new(c, n).unwrap();
        s.shape(&c.points).spots
    };
    let far = spots(other, 4);
    spots(cage, 2).iter().map(|p| far.iter().map(|q| distance(*p, *q)).fold(f64::MAX, f64::min)).fold(0.0, f64::max)
}

#[test]
fn a_point_on_the_surface_goes_where_it_is_put() {
    let mut cage = cuboid([20.0; 3], [2; 3]);
    let before = cage.spots().unwrap();
    let to = [(0, add(before[0], [-3.0, 1.0, 2.0])), (5, add(before[5], [0.0, 0.0, 4.0]))];
    let kept = cage.points.clone();
    cage.move_spots(&to, &PLAIN).unwrap();
    let after = cage.spots().unwrap();
    for (v, p) in to {
        close(after[v as usize], p, 1e-7);
    }
    let moved = (0..kept.len()).filter(|&i| kept[i] != cage.points[i]).count();
    assert_eq!(moved, 2);
}

#[test]
fn the_whole_body_moves_as_one() {
    let mut cage = sphere(10.0, 3);
    let to: Vec<(u32, P3)> = (0..).zip(cage.spots().unwrap()).map(|(i, p)| (i, add(p, [1.0, 2.0, 3.0]))).collect();
    let before = cage.points.clone();
    cage.move_spots(&to, &PLAIN).unwrap();
    for (a, b) in before.iter().zip(&cage.points) {
        close(add(*a, [1.0, 2.0, 3.0]), *b, 1e-7);
    }
}

#[test]
fn a_cut_runs_round_and_leaves_the_shape() {
    let mut cage = cylinder(5.0, 20.0, 8, 3);
    let old = cage.clone();
    let up = cage.edges().into_iter().find(|&[a, b]| (8..16).contains(&a) && (16..24).contains(&b)).unwrap();
    let lines = cage.insert_loop(up, 0.5, &PLAIN).unwrap();
    assert_eq!(lines.len(), 8);
    assert_eq!(cage.points.len(), old.points.len() + 8);
    assert!(cage.is_closed());
    let off = shift(&cage, &old);
    println!("a cut moves the surface by {off}");
    assert!(off < 0.35, "{off}");
}

#[test]
fn a_cut_lies_where_it_was_asked_for() {
    let mut cage = plane([10.0, 10.0], [1, 1]);
    cage.insert_loop([0, 1], 0.2, &PLAIN).unwrap();
    let at = |cage: &Cage, i: usize| cage.spots().unwrap()[i][0];
    assert!((at(&cage, 4) + 3.0).abs() < 1e-6, "{}", at(&cage, 4));
    let mut cage = plane([10.0, 10.0], [1, 1]);
    cage.insert_loop([1, 0], 0.2, &PLAIN).unwrap();
    assert!((at(&cage, 4) - 3.0).abs() < 1e-6);
    assert_eq!((cage.points.len(), cage.faces.len()), (6, 2));
}

#[test]
fn a_cut_crossing_itself_still_makes_a_sound_body() {
    let mut cage = cube();
    cage.insert_loop([0, 1], 0.3, &PLAIN).unwrap();
    assert_eq!(cage.points.len(), 12);
    for e in cage.edges() {
        let mut next = cage.clone();
        next.insert_loop(e, 0.5, &PLAIN).unwrap();
        next.check().unwrap();
        assert!(next.is_closed());
    }
}

#[test]
fn points_go_into_edges_and_faces() {
    let mut cage = cube();
    let new = cage.insert_points(&[[0, 1]], &[], &PLAIN).unwrap();
    assert_eq!(new, [8]);
    assert_eq!(cage.faces.iter().filter(|f| f.len() == 5).count(), 2);
    let mut cage = cube();
    cage.insert_points(&[], &[1], &PLAIN).unwrap();
    assert_eq!(cage.points.len(), 13);
    assert_eq!(cage.faces.len(), 9);
    assert!(cage.is_closed());
    assert!(cage.volume() > 0.0);
}

#[test]
fn an_extruded_face_stands_on_new_walls() {
    let mut cage = cube();
    let top = cage.extrude(&[1], 4.0, &PLAIN).unwrap();
    assert_eq!(top, [1]);
    assert_eq!((cage.points.len(), cage.faces.len()), (12, 10));
    assert!(cage.is_closed());
    assert!((cage.volume() - 1400.0).abs() < 1e-9);
    let mut all = cube();
    all.extrude(&[0, 1, 2, 3, 4, 5], 1.0, &PLAIN).unwrap();
    assert_eq!(all.points.len(), 8);
}

#[test]
fn an_inset_face_keeps_the_cage() {
    let mut cage = cube();
    cage.inset(&[1], 0.5, &PLAIN).unwrap();
    assert_eq!((cage.points.len(), cage.faces.len()), (12, 10));
    assert!((cage.volume() - 1000.0).abs() < 1e-9);
}

#[test]
fn deleting_opens_merges_or_smooths_over() {
    let mut cage = cube();
    cage.delete(&[], &[], &[1], &PLAIN).unwrap();
    assert_eq!(cage.open_edges().len(), 4);
    let rim = cage.open_edges()[0];
    cage.fill_hole(rim, &PLAIN).unwrap();
    assert!(cage.is_closed());
    assert!((cage.volume() - 1000.0).abs() < 1e-9);

    let mut cut = cube();
    let lines = cut.insert_loop([0, 1], 0.5, &PLAIN).unwrap();
    cut.delete(&[], &lines, &[], &PLAIN).unwrap();
    assert_eq!((cut.points.len(), cut.faces.len()), (8, 6));

    let mut less = cube();
    less.delete(&[7], &[], &[], &PLAIN).unwrap();
    assert_eq!((less.points.len(), less.faces.len()), (7, 4));

    let all: Vec<usize> = (0..6).collect();
    assert_eq!(cube().delete(&[], &[], &all, &PLAIN), Err(Refusal::NothingLeft));
}

#[test]
fn a_bridge_makes_a_hole_through_the_body() {
    let mut cage = cuboid([30.0, 30.0, 10.0], [3, 3, 1]);
    let middle = |up: f64| {
        (0..cage.faces.len())
            .find(|&f| {
                let c = centroid(cage.faces[f].iter().map(|&v| cage.points[v as usize]));
                c[0].abs() < 1e-6 && c[1].abs() < 1e-6 && c[2] * up > 0.0
            })
            .unwrap()
    };
    let (top, bottom) = (middle(1.0), middle(-1.0));
    let (v, e, f) = (cage.points.len(), cage.edges().len(), cage.faces.len());
    assert_eq!(v + f, e + 2);
    cage.bridge(top, bottom, &PLAIN).unwrap();
    assert!(cage.is_closed());
    assert!(cage.volume() > 0.0);
    assert_eq!(cage.points.len() + cage.faces.len(), cage.edges().len());
}

#[test]
fn seams_open_and_close() {
    let mut cage = torus(20.0, 5.0, 6, 4);
    let seam: Vec<[u32; 2]> = (0..4).map(|i| [i, (i + 1) % 4]).collect();
    cage.unweld(&seam, &PLAIN).unwrap();
    assert_eq!(cage.points.len(), 28);
    assert_eq!(cage.open_edges().len(), 8);
    let twin = |cage: &Cage, v: u32| {
        (0..cage.points.len() as u32).find(|&w| w != v && cage.points[w as usize] == cage.points[v as usize])
    };
    while let Some((e, f)) = cage.open_edges().iter().find_map(|&[a, b]| {
        let f = [twin(&cage, a).unwrap_or(a), twin(&cage, b).unwrap_or(b)];
        (f != [a, b]).then_some(([a, b], f))
    }) {
        cage.weld_edges(e, f, &PLAIN).unwrap();
    }
    assert!(cage.is_closed());
    assert_eq!(cage.points.len(), 24);
}

#[test]
fn welding_two_points_takes_their_edge_away() {
    let mut cage = cuboid([10.0; 3], [2; 3]);
    let [a, b] = cage.edges()[0];
    let n = cage.points.len();
    cage.weld(&[a, b], &PLAIN).unwrap();
    assert_eq!(cage.points.len(), n - 1);
    assert!(cage.is_closed());
}

fn spot_at(cage: &Cage, p: P3) -> u32 {
    let far = |v: &u32| distance(cage.points[*v as usize], p);
    (0..cage.points.len() as u32).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap()
}

#[test]
fn a_weld_stays_within_its_quarter() {
    let mut cage = cuboid([40.0; 3], [4; 3]);
    let mirror = Mirror::new(&cage, &[0, 1]).unwrap();
    let (a, b) = (spot_at(&cage, [12.0, 12.0, 30.0]), spot_at(&cage, [12.0, 30.0, 30.0]));
    let n = cage.points.len();
    cage.weld(&[a, b], &mirror).unwrap();
    assert_eq!(cage.points.len(), n - 4);
    assert!(Mirror::new(&cage, &[0, 1]).is_some());

    let mut cage = cuboid([40.0; 3], [4; 3]);
    let mirror = Mirror::new(&cage, &[0]).unwrap();
    let (on, off) = (spot_at(&cage, [0.0, 12.0, 30.0]), spot_at(&cage, [12.0, 12.0, 30.0]));
    cage.weld(&[on, off], &mirror).unwrap();
    assert_eq!(cage.points.len(), n - 2, "the point on the plane takes both sides in");
    assert!(Mirror::new(&cage, &[0]).is_some());
}

#[test]
fn holes_and_seams_close_on_both_sides() {
    let whole = cuboid([40.0; 3], [2; 3]);
    let mirror = Mirror::new(&whole, &[0]).unwrap();
    let side =
        |cage: &Cage| cage.faces.iter().position(|f| f.iter().all(|&v| cage.points[v as usize][0] > 10.0)).unwrap();
    let mut cage = whole.clone();
    cage.delete(&[], &[], &[side(&whole)], &mirror).unwrap();
    assert_eq!(cage.open_edges().len(), 8);
    let mirror = Mirror::new(&cage, &[0]).unwrap();
    let rim = cage.open_edges()[0];
    assert_eq!(cage.fill_hole(rim, &mirror).unwrap().len(), 2);
    assert!(cage.is_closed() && Mirror::new(&cage, &[0]).is_some());

    // One hole across the plane, its rim has six edges with the plane through the middle of two.
    let mut cage = cuboid([60.0, 40.0, 20.0], [3, 2, 1]);
    let mirror = Mirror::new(&cage, &[0]).unwrap();
    let top =
        |c: &Cage, f: &Vec<u32>| f.iter().all(|&v| c.points[v as usize][2] > 0.0 && c.points[v as usize][1] >= -1e-9);
    let gone: Vec<usize> = (0..cage.faces.len()).filter(|&f| top(&cage, &cage.faces[f])).collect();
    assert_eq!(gone.len(), 3);
    cage.delete(&[], &[], &gone, &mirror).unwrap();
    let mirror = Mirror::new(&cage, &[0]).unwrap();
    let rim = cage.open_edges()[0];
    cage.fill_hole(rim, &mirror).unwrap();
    assert!(cage.is_closed() && Mirror::new(&cage, &[0]).is_some());
}

#[test]
fn a_bridge_is_built_on_both_sides() {
    let mut cage = cuboid([50.0, 30.0, 10.0], [5, 3, 1]);
    let mirror = Mirror::new(&cage, &[0]).unwrap();
    let at = |cage: &Cage, up: f64| {
        let middle = |f: &Vec<u32>| centroid(f.iter().map(|&v| cage.points[v as usize]));
        cage.faces.iter().position(|f| middle(f)[0] > 5.0 && middle(f)[1].abs() < 1e-6 && middle(f)[2] * up > 4.0)
    };
    let (top, bottom) = (at(&cage, 1.0).unwrap(), at(&cage, -1.0).unwrap());
    cage.bridge(top, bottom, &mirror).unwrap();
    assert!(cage.is_closed() && Mirror::new(&cage, &[0]).is_some());
    // Two tunnels.
    assert_eq!(cage.points.len() + cage.faces.len() + 2, cage.edges().len());
}

#[test]
fn an_open_rim_can_be_deleted() {
    let sheet = plane([30.0, 30.0], [3, 3]);
    let edge = sheet.open_edges()[0];
    let mut cage = sheet.clone();
    cage.delete(&[], &[edge], &[], &PLAIN).unwrap();
    assert_eq!(cage.faces.len(), 8);
    let corner = spot_at(&sheet, [15.0, 15.0, 0.0]);
    let mut cage = sheet.clone();
    cage.delete(&[corner], &[], &[], &PLAIN).unwrap();
    assert_eq!((cage.faces.len(), cage.points.len()), (8, 15));
    let mut one = plane([10.0, 10.0], [1, 1]);
    assert_eq!(one.delete(&[0], &[], &[], &PLAIN), Err(Refusal::NothingLeft));
    // Picks of every kind go together.
    let mut mixed = cuboid([30.0; 3], [3; 3]);
    let (face, n) = (mixed.faces[0].clone(), mixed.faces.len());
    let far = mixed.edges().into_iter().find(|e| {
        mixed.faces.iter().filter(|f| f.iter().any(|v| e.contains(v))).all(|f| f.iter().all(|v| !face.contains(v)))
    });
    mixed.delete(&[], &[far.unwrap()], &[0], &PLAIN).unwrap();
    assert_eq!(mixed.faces.len(), n - 2);
    assert_eq!(mixed.open_edges().len(), 4);
}

#[test]
fn a_finer_cage_has_the_same_surface() {
    let mut cage = cube();
    cage.creases = vec![[0, 1]];
    let before = Smooth::new(&cage, 2).unwrap().shape(&cage.points).spots;
    cage.refine().unwrap();
    let after = Smooth::new(&cage, 1).unwrap().shape(&cage.points).spots;
    assert_eq!(before.len(), after.len());
    assert_eq!(cage.creases.len(), 2);
    // The points and faces keep their order, the edges after them are counted afresh.
    for (a, b) in before.iter().zip(&after).take(cage.points.len() + cage.faces.len()) {
        close(*a, *b, 1e-9);
    }
}

#[test]
fn a_sheet_gets_a_thickness() {
    for t in [2.0, -2.0] {
        let mut cage = plane([10.0, 10.0], [2, 2]);
        cage.thicken(t).unwrap();
        assert!(cage.is_closed());
        assert!((cage.volume() - 200.0).abs() < 1e-9, "{}", cage.volume());
    }
    assert_eq!(cube().thicken(1.0), Err(Refusal::Unfit));
}

#[test]
fn both_halves_follow_a_move_and_a_cut() {
    let mut cage = cuboid([20.0; 3], [2; 3]);
    let mirror = Mirror::new(&cage, &[0]).unwrap();
    let v = (0..).zip(&cage.points).find(|(_, p)| p.iter().all(|x| *x > 1.0)).unwrap().0;
    let at = cage.spots().unwrap()[v as usize];
    cage.move_spots(&[(v, add(at, [2.0, 1.0, 0.0]))], &mirror).unwrap();
    let mirror = Mirror::new(&cage, &[0]).expect("still the same on both sides");
    let across = cage
        .edges()
        .into_iter()
        .find(|e| {
            e.iter().all(|&v| cage.points[v as usize][0] >= -1e-9) && {
                let [a, b] = e.map(|v| cage.points[v as usize][0]);
                a.min(b).abs() < 1e-9 && a.max(b) > 1.0
            }
        })
        .unwrap();
    let n = cage.points.len();
    cage.insert_loop(across, 0.3, &mirror).unwrap();
    assert_eq!(cage.points.len(), n + 16);
    assert!(Mirror::new(&cage, &[0]).is_some());
}

#[test]
fn a_point_on_the_plane_stays_on_it() {
    let cage = cuboid([20.0; 3], [2; 3]);
    let mirror = Mirror::new(&cage, &[0]).unwrap();
    let v = (0..).zip(&cage.points).find(|(_, p)| p[0].abs() < 1e-9).unwrap().0;
    assert_eq!(mirror.places(&[(v, [3.0, 1.0, 2.0])]), [(v, [0.0, 1.0, 2.0])]);
}

#[test]
fn one_half_becomes_both() {
    let mut cage = cuboid([20.0; 3], [3, 2, 2]);
    cage.points[0] = [-14.0, -9.0, -3.0];
    assert!(Mirror::new(&cage, &[0]).is_none());
    cage.make_symmetric(0).unwrap();
    assert!(Mirror::new(&cage, &[0]).is_some());
    assert!(cage.is_closed());
    assert!(cage.volume() > 0.0);
    let mut off = cube();
    off.map_points(|p| add(p, [-20.0, 0.0, 0.0]));
    assert_eq!(off.make_symmetric(0), Err(Refusal::NothingLeft));
}

#[test]
fn unsound_cages_are_told_apart() {
    assert_eq!(Cage::default().check(), Err(Problem::Empty));
    let mut twice = cube();
    twice.faces.push(vec![0, 2, 3, 1]);
    assert!(matches!(twice.check(), Err(Problem::CrowdedEdge { .. })));
    let mut missing = cube();
    missing.faces[0][0] = 99;
    assert_eq!(missing.check(), Err(Problem::MissingPoint { face: 0 }));
    let bow = Cage {
        points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]],
        faces: vec![vec![0, 1, 2], vec![0, 3, 4]],
        creases: vec![],
    };
    assert_eq!(bow.check(), Err(Problem::PinchedPoint { point: 0 }));
}

#[test]
fn pieces_keep_their_own_points_and_creases() {
    let mut cage = cube();
    let n = cage.points.len() as u32;
    let mut far = cube();
    far.map_points(|[x, y, z]| [x + 100.0, y, z]);
    // Mixed up, so no piece has its points in a row.
    let (points, faces) = (far.points.clone(), far.faces.clone());
    cage.points.extend(points);
    cage.faces.splice(1..1, faces.iter().map(|f| f.iter().map(|v| v + n).collect::<Vec<_>>()));
    let [a, b] = far.edges()[0];
    cage.creases.push([a + n, b + n]);
    let pieces = cage.pieces();
    assert_eq!(pieces.len(), 2);
    assert_eq!((&pieces[0].points, &pieces[0].faces, pieces[0].creases.len()), (&cube().points, &cube().faces, 0));
    assert_eq!((&pieces[1].points, &pieces[1].faces, &pieces[1].creases), (&far.points, &faces, &vec![[a, b]]));
}
