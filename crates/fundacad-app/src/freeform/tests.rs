use fundacad_freeform::{cuboid, plane, vec3};
use glam::{DQuat, DVec3};

use super::command::Command;
use super::start::{Form, Start};
use super::*;

fn block() -> Sculpt {
    Sculpt::new(cuboid([40.0; 3], [2; 3]), &[]).unwrap()
}

fn right(s: &Sculpt) -> u32 {
    (0..s.cage().points.len() as u32)
        .max_by(|a, b| {
            let at = |k: &u32| s.cage().points[*k as usize];
            let score = |p: P3| p[0] - p[1].abs() - p[2].abs();
            score(at(a)).total_cmp(&score(at(b)))
        })
        .unwrap()
}

#[test]
fn a_pulled_point_lands_where_it_was_pulled_to() {
    let mut s = block();
    let k = right(&s);
    s.pick(Some(Part::Point(k)), false);
    let from = s.center().unwrap();
    let pose = Pose { shift: DVec3::new(12.0, 3.0, 0.0), ..Pose::still(from) };
    let cage = s.posed(&pose).unwrap();
    s.reread(cage, &[]).unwrap();
    assert_eq!(s.picks, [Part::Point(k)]);
    assert!((s.center().unwrap() - from - pose.shift).length() < 1e-3);
}

#[test]
fn a_whole_body_turns_as_one() {
    let mut s = block();
    s.filter = Filter::Points;
    s.pick_all();
    let pose = Pose { turn: DQuat::from_rotation_z(0.5), ..Pose::still(DVec3::ZERO) };
    let cage = s.posed(&pose).unwrap();
    let (a, b) = (s.cage().points[3], cage.points[3]);
    assert!(vec3::distance(pose.place(a), b) < 1e-9);
}

#[test]
fn a_mirrored_pull_moves_both_sides() {
    let s = block();
    let (cage, axes) = s.mirrored(0, true).unwrap();
    let mut s = Sculpt::new(cage, &axes).unwrap();
    let k = right(&s);
    s.pick(Some(Part::Point(k)), false);
    let far = |s: &Sculpt| s.handles().iter().fold((0.0f64, 0.0f64), |(lo, hi), p| (lo.min(p[0]), hi.max(p[0])));
    let cage = s.posed(&Pose { shift: DVec3::X * 9.0, ..Pose::still(DVec3::ZERO) }).unwrap();
    s.reread(cage, &[0]).unwrap();
    let (lo, hi) = far(&s);
    assert!((lo + hi).abs() < 1e-3 && hi > 25.0, "{lo} {hi}");
    assert_eq!(s.mirrored(0, false).unwrap().1, Vec::<usize>::new());
}

#[test]
fn both_halves_picked_follow_the_first() {
    let s = block();
    let (cage, axes) = s.mirrored(0, true).unwrap();
    let mut s = Sculpt::new(cage, &axes).unwrap();
    let k = right(&s);
    s.picks = s.mirror().points(&[k]).into_iter().map(Part::Point).collect();
    assert_eq!(s.picks.len(), 2);
    let pose = Pose { factor: DVec3::splat(2.0), ..Pose::still(DVec3::ZERO) };
    let cage = s.posed(&pose).unwrap();
    assert!(Mirror::new(&cage, &axes).is_some());
}

#[test]
fn extruded_faces_stay_picked() {
    let mut s = block();
    s.pick(Some(Part::Face(0)), false);
    assert!(s.ready(Command::Extrude) && !s.ready(Command::Loop) && !s.ready(Command::Thicken));
    let (cage, picks) = s.run(Command::Extrude, 8.0).unwrap();
    assert_eq!(cage.faces.len(), 28);
    assert!(matches!(picks[..], [Part::Face(_)]));
}

#[test]
fn every_ready_command_leaves_a_sound_cage() {
    for start in Form::ALL.into_iter().filter(|f| !f.drawn()).map(Start::new) {
        let s = Sculpt::new(start.cage(&[]).unwrap().0, &[]).unwrap();
        let (points, edges) = (s.cage().points.len() as u32, s.edges.clone());
        let open: Vec<_> = edges
            .iter()
            .copied()
            .filter(|&[a, b]| s.cage().open_edges().iter().any(|&[c, d]| edge(c, d) == [a, b]))
            .collect();
        let sets = [
            vec![],
            vec![Part::Face(0)],
            vec![Part::Face(0), Part::Face(s.cage().faces.len() as u32 - 1)],
            vec![Part::Edge(edges[0])],
            open.first().map(|e| vec![Part::Edge(*e)]).unwrap_or_default(),
            vec![Part::Point(0)],
            vec![Part::Point(0), Part::Point(points - 1)],
        ];
        for picks in sets {
            let mut s = Sculpt::new(start.cage(&[]).unwrap().0, &[]).unwrap();
            s.picks = picks;
            for c in Command::ALL.into_iter().filter(|c| s.ready(*c)) {
                if let Ok((cage, picks)) = s.run(c, s.usual_distance()) {
                    cage.check().unwrap_or_else(|e| panic!("{:?} {c:?} {:?}: {e:?}", start.form, s.picks));
                    let mut after = Sculpt::new(cage, &[]).unwrap();
                    after.picks = picks;
                    assert_eq!(after.picks.is_empty(), after.center().is_none());
                }
            }
        }
    }
}

#[test]
fn an_edited_cage_drops_the_picks_it_lost() {
    let mut s = block();
    s.picks = vec![Part::Point(0), Part::Face(23)];
    s.reread(plane([10.0; 2], [2; 2]), &[]).unwrap();
    assert!(s.picks.is_empty(), "the same numbers are other parts now");
}

#[test]
fn the_outline_of_a_face_runs_around_it_once() {
    let s = block();
    let line = s.outline(5);
    let longest = (0..line.len()).map(|i| vec3::distance(line[i], line[(i + 1) % line.len()])).fold(0.0, f64::max);
    assert!(line.len() > 8 && longest < 8.0, "{} {longest}", line.len());
}

#[test]
fn a_ring_keeps_its_hole() {
    let mut s = Start::new(Form::Ring);
    assert!(!s.set_size(1, 30.0) && s.sizes[1] == 16.0);
    assert!(s.set_size(1, 20.0));
    assert!(!s.set_count(0, 2.0) && s.set_count(0, 5.0));
    assert!(!s.set_count(0, 5.5));
}

#[test]
fn a_rod_only_takes_an_even_number_around() {
    let mut s = Start::new(Form::Rod);
    for (typed, got) in [(9.0, 10), (9.0, 8), (4.0, 4), (5.0, 6), (24.0, 24), (23.0, 22)] {
        assert!(s.set_count(0, typed));
        assert_eq!(s.counts[0], got, "{typed}");
        assert_eq!(
            s.cage(&[])
                .unwrap()
                .0
                .points
                .iter()
                .filter(|p| p[2] > 24.0 && vec3::length([p[0], p[1], 0.0]) > 14.0)
                .count(),
            got
        );
    }
    assert!(!s.set_count(0, 3.0) && !s.set_count(0, 25.0));
    assert!(s.set_count(1, 5.0) && s.counts[1] == 5, "along it any number does");
}

#[test]
fn only_the_plane_that_no_longer_fits_goes_off() {
    let s = block();
    let mut cage = s.cage().clone();
    cage.points[right(&s) as usize][0] += 5.0;
    let s = Sculpt::new(cage, &[0, 1]).unwrap();
    assert_eq!(s.axes(), [1]);
    assert!(!s.mirror().is_none());
}

#[test]
fn a_slide_of_the_whole_body_is_told_from_any_other_pull() {
    let mut s = block();
    let slide = Pose { shift: DVec3::X * 7.0, ..Pose::still(DVec3::ZERO) };
    s.pick(Some(Part::Point(0)), false);
    assert_eq!(s.carried(&slide), None);
    s.filter = Filter::Faces;
    s.pick_all();
    assert_eq!(s.carried(&slide), Some(DVec3::X * 7.0));
    assert_eq!(s.carried(&Pose { factor: DVec3::splat(2.0), ..slide }), None);
}

#[test]
fn a_large_cage_is_drawn_coarser_so_a_pull_keeps_up() {
    let quads = |cage: &Cage| cage.faces.iter().map(Vec::len).sum::<usize>() / 4 << (2 * rounds(cage));
    for n in [2, 8, 16, 25] {
        assert!(quads(&cuboid([40.0; 3], [n; 3])) <= QUADS, "{n}");
    }
    let mut odd = cuboid([40.0; 3], [18; 3]);
    let even = rounds(&odd);
    odd.insert_points(&[odd.edges()[0]], &[], &Mirror::NONE).unwrap();
    assert!(odd.faces.iter().any(|f| f.len() != 4) && rounds(&odd) == even - 1, "one round goes into the quads");
}

#[test]
fn the_middle_of_every_face_is_on_it() {
    let s = block();
    for f in 0..24 {
        let [a, b, c] = s.middle(f).unwrap();
        let middle = vec3::centroid([a, b, c]);
        let around = vec3::centroid(s.outline(f));
        assert!(vec3::distance(middle, around) < 5.0, "{f}");
    }
    assert_eq!(s.middle(24), None);
}

#[test]
fn the_shown_body_carries_a_line_for_every_edge() {
    let s = block();
    let like = fundacad_client::Body { id: "body1".into(), ..Default::default() };
    let body = s.body(&like, "ff1", [1.0, 2.0, 3.0]);
    assert_eq!(body.edges.counts.len(), s.edges.len());
    assert_eq!(body.edges.counts.iter().sum::<u32>() as usize * 3, body.edges.points.len());
    assert_eq!(body.face_owners.len(), 24);
    assert!((f64::from(body.positions[2]) - s.skin.positions[0][2] - 3.0).abs() < 1e-4);
}
