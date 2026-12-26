use std::f64::consts::PI;
use std::sync::Arc;

use fundacad_client::Body;
use glam::{EulerRot, Quat, Vec2, Vec3};

use super::Base;
use crate::edgedrag::Treatment::{self, Chamfer, Fillet};
use crate::viewport::scene::{closed, SceneBody};

fn turned(p: Vec3) -> Vec3 {
    Quat::from_euler(EulerRot::XYZ, 0.4, -0.3, 0.7) * p + Vec3::new(17.0, -9.0, 23.0)
}

/// `prism` without holes.
fn prism(outline: &[Vec2], h: f32, lean: f32) -> SceneBody {
    pierced(&[outline.to_vec()], h, lean)
}

/// The first of `rings` pulled up to `h`, the others clockwise holes in it, leaning `lean` over the top so that the
/// top is slanted, and turned off the origin. Faces: 0 the bottom, 1 the top, then one per side.
fn pierced(rings: &[Vec<Vec2>], h: f32, lean: f32) -> SceneBody {
    let all = rings.concat();
    let low = |i: usize| turned(all[i].extend(0.0));
    let high = |i: usize| turned(all[i].extend(h + all[i].x * lean));
    let mut b = Body { id: "b1".into(), ..Default::default() };
    let mut put = |points: &[Vec3], index: &[usize], face: u32| {
        let first = b.positions.len() as u32 / 3;
        points.iter().for_each(|p| b.positions.extend(p.to_array()));
        b.indices.extend(index.iter().map(|i| first + *i as u32));
        b.face_ids.extend(std::iter::repeat_n(face, index.len() / 3));
    };
    let flat: Vec<f64> = all.iter().flat_map(|p| [p.x as f64, p.y as f64]).collect();
    let starts: Vec<usize> = (1..rings.len()).map(|r| rings[..r].iter().map(Vec::len).sum()).collect();
    let mut cap = earcutr::earcut(&flat, &starts, 2).unwrap();
    let area = |t: &[usize]| (all[t[1]] - all[t[0]]).perp_dot(all[t[2]] - all[t[0]]);
    cap.chunks_exact_mut(3).filter(|t| area(t) < 0.0).for_each(|t| t.swap(1, 2));
    put(&(0..all.len()).map(high).collect::<Vec<_>>(), &cap, 1);
    cap.chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
    put(&(0..all.len()).map(low).collect::<Vec<_>>(), &cap, 0);
    let mut sides = Vec::new();
    for ring in rings {
        let first = sides.len();
        sides.extend((0..ring.len()).map(|i| (first + i, first + (i + 1) % ring.len())));
    }
    for (f, &(i, j)) in sides.iter().enumerate() {
        put(&[low(i), low(j), high(j), high(i)], &[0, 1, 2, 0, 2, 3], 2 + f as u32);
    }
    b.face_owners = vec![Some("ex1".into()); all.len() + 2];
    for (i, j) in sides {
        for line in [[low(i), low(j)], [high(i), high(j)], [low(i), high(i)]] {
            line.iter().for_each(|p| b.edges.points.extend(p.to_array()));
            b.edges.counts.push(2);
        }
    }
    SceneBody::new(Arc::new(b))
}

fn block() -> SceneBody {
    prism(&[Vec2::ZERO, Vec2::new(30.0, 0.0), Vec2::new(30.0, 24.0), Vec2::new(0.0, 24.0)], 14.0, 0.0)
}

/// An angle of 30 by 30 with legs 10 thick, its inner corner at 10, 10.
fn bracket(lean: f32) -> SceneBody {
    let at = [(0., 0.), (30., 0.), (30., 10.), (10., 10.), (10., 30.), (0., 30.)];
    prism(&at.map(|(x, y)| Vec2::new(x, y)), 20.0, lean)
}

fn volume(b: &SceneBody) -> f64 {
    let p = |i: u32| b.vertices[i as usize].position().as_dvec3() - glam::DVec3::new(17.0, -9.0, 23.0);
    b.indices.chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0).sum()
}

/// Every triangle faces the way its corners' normals do, the mesh has no gap, and its outline has no loose end.
fn sound(b: &SceneBody) {
    assert!(closed(&b.source), "a gap");
    for t in b.indices.chunks_exact(3) {
        let v = [0, 1, 2].map(|k| &b.vertices[t[k] as usize]);
        let n = (v[1].position() - v[0].position()).cross(v[2].position() - v[0].position());
        assert!(n.length() < 1e-4 || v.iter().all(|v| v.normal().dot(n.normalize()) > 0.9), "{v:?}");
    }
    let ends: Vec<Vec3> = b.lines.iter().flat_map(|l| [l[0], l[l.len() - 1]]).collect();
    for p in &ends {
        let meet = ends.iter().filter(|q| q.distance(*p) < 1e-3).count();
        assert!(meet >= 3, "{meet} lines end at {p}");
    }
}

fn line(b: &SceneBody, i: usize) -> Vec<Vec3> {
    b.lines[i].clone()
}

fn near(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() < want.abs() * 4e-3 + 2e-2, "{what}: {got} for {want}");
}

const NEW: (Treatment, f64) = (Fillet, 0.0);

/// What a round of 1 mm takes off per mm of a square edge, drawn in 16 flats.
fn section() -> f64 {
    1.0 - 8.0 * (PI / 32.0).sin()
}

#[test]
fn one_edge_of_a_block_loses_what_its_round_or_chamfer_cuts() {
    let b = block();
    let v0 = 30.0 * 24.0 * 14.0;
    near(volume(&b), v0, "the block");
    // Side 0's upright, 14 long.
    let base = Base::new(&b, "f1", NEW, &[line(&b, 2)]).unwrap();
    for r in [0.5, 5.0, 10.0] {
        let made = base.at(Fillet, r).unwrap();
        sound(&made);
        near(v0 - volume(&made), section() * r * r * 14.0, "fillet");
        assert_eq!(made.lines.len(), 15);
        assert_eq!(made.source.edges.smooth.len(), 2, "the sides run in smooth, the ends do not");
        assert_eq!(made.source.face_owners.last().unwrap().as_deref(), Some("f1"));
        let cut = base.at(Chamfer, r).unwrap();
        sound(&cut);
        near(v0 - volume(&cut), r * r / 2.0 * 14.0, "chamfer");
        assert!(cut.source.edges.smooth.is_empty());
    }
    let none = base.at(Fillet, 0.0).unwrap();
    sound(&none);
    near(volume(&none), v0, "no size");
    assert_eq!(none.lines.len(), 12);
}

#[test]
fn an_inner_edge_fills_up_and_a_slanted_end_is_met() {
    for lean in [0.0, 0.4] {
        let b = bracket(lean);
        let v0 = volume(&b);
        // Corner 3 is the inner one, corner 0 the outer, both uprights end under the slanted top.
        for (corner, sign, at) in [(3, 1.0, 10.0), (0, -1.0, 0.0)] {
            let base = Base::new(&b, "f1", NEW, &[line(&b, corner * 3 + 2)]).unwrap();
            for r in [1.0, 4.0, 7.5] {
                let made = base.at(Fillet, r).unwrap();
                sound(&made);
                let bare = section() * r * r * (20.0 + f64::from(lean) * at);
                let slack = section() * r * r * f64::from(lean) * r;
                let gained = sign * (volume(&made) - v0);
                assert!(gained > bare - 0.05 && gained < bare + slack + 0.05, "{gained} for {bare} and {slack}");
            }
        }
    }
}

#[test]
fn rounds_meet_at_a_corner_of_two_and_of_three() {
    let b = block();
    let v0 = volume(&b);
    // The four edges around the top.
    let top: Vec<_> = (0..4).map(|i| line(&b, i * 3 + 1)).collect();
    let r = 3.0;
    let made = Base::new(&b, "f1", NEW, &top).unwrap().at(Fillet, r).unwrap();
    sound(&made);
    // A mitre holds one integral of the section twice over the corner's square.
    let mitre = |r: f64| (5.0 / 3.0 - PI / 2.0) * r * r * r;
    near(v0 - volume(&made), section() * r * r * 2.0 * (30.0 + 24.0) - 4.0 * mitre(r), "around the top");

    let three = [line(&b, 0), line(&b, 2), line(&b, 9)];
    let base = Base::new(&b, "f1", NEW, &three).unwrap();
    let made = base.at(Fillet, r).unwrap();
    sound(&made);
    let ball = (1.0 - PI / 6.0) * r * r * r;
    near(v0 - volume(&made), section() * r * r * (30.0 + 24.0 + 14.0 - 3.0 * r) + ball, "a corner of three");
    let cut = base.at(Chamfer, r).unwrap();
    assert!(closed(&cut.source));

    let all: Vec<_> = (0..12).map(|i| line(&b, i)).collect();
    let made = Base::new(&b, "f1", NEW, &all).unwrap().at(Fillet, r).unwrap();
    sound(&made);
    near(v0 - volume(&made), section() * r * r * 4.0 * (68.0 - 6.0 * r) + 8.0 * ball, "every edge");
}

#[test]
fn a_round_that_is_there_turns_back_into_its_edge_and_takes_any_other_size() {
    let (b, l) = (block(), bracket(0.4));
    let cases = [
        (&b, vec![line(&b, 2)]),
        (&b, (0..4).map(|i| line(&b, i * 3 + 1)).collect()),
        (&b, vec![line(&b, 0), line(&b, 2), line(&b, 9)]),
        (&b, (0..12).map(|i| line(&b, i)).collect()),
        (&l, vec![line(&l, 11)]),
        (&l, vec![line(&l, 11), line(&l, 2)]),
    ];
    for (i, (body, lines)) in cases.iter().enumerate() {
        for kind in [Fillet, Chamfer] {
            let sharp = Base::new(body, "f1", NEW, lines).unwrap();
            for (first, then) in [(2.0, 5.5), (5.5, 0.7), (3.0, 0.0)] {
                let mut there = sharp.at(kind, first).unwrap();
                // As the engine tells it: the feature owns the faces it trimmed as well.
                let mut source = (*there.source).clone();
                source.face_owners.fill(Some("f1".into()));
                there.source = Arc::new(source);
                let back =
                    Base::new(&there, "f1", (kind, first), &[]).unwrap_or_else(|| panic!("case {i} {kind:?} {first}"));
                assert_eq!(back.edges(), lines.len());
                let (got, want) = (back.at(kind, then).unwrap(), sharp.at(kind, then).unwrap());
                assert!(closed(&got.source), "case {i} {kind:?} {first} to {then}");
                near(volume(&got), volume(&want), "the same body");
                assert_eq!(got.lines.len(), want.lines.len(), "case {i} {kind:?} {first} to {then}");
                assert_eq!(got.vertices.len(), want.vertices.len());
            }
        }
    }
}

#[test]
fn a_size_the_faces_cannot_hold_is_not_drawn() {
    let b = block();
    let one = Base::new(&b, "f1", NEW, &[line(&b, 2)]).unwrap();
    assert!(one.at(Fillet, 23.9).is_some());
    assert!(one.at(Fillet, 24.1).is_none(), "past the 24 mm side");
    let two = Base::new(&b, "f1", NEW, &[line(&b, 1), line(&b, 7)]).unwrap();
    assert!(two.at(Fillet, 11.9).is_some());
    assert!(two.at(Fillet, 12.1).is_none(), "the two rounds overlap");
}

#[test]
fn an_edge_that_is_not_there_or_a_bent_line_gives_nothing() {
    let b = block();
    let l = line(&b, 2);
    assert!(Base::new(&b, "f1", NEW, &[]).is_none());
    assert!(Base::new(&b, "f1", NEW, &[vec![l[0], l[1] + Vec3::X]]).is_none());
    assert!(Base::new(&b, "f1", NEW, &[vec![l[0], l[0].lerp(l[1], 0.5) + Vec3::X, l[1]]]).is_none());
    assert!(Base::new(&b, "ex1", NEW, &[]).is_none(), "a flat body has no round");
}

/// A face with many points keeps its far triangles and is as whole as one filled anew, near its holes too.
#[test]
fn a_plate_with_many_holes_is_rounded_around_its_corners_alone() {
    let mut rings = vec![[(0., 0.), (60., 0.), (60., 40.), (0., 40.)].map(|(x, y)| Vec2::new(x, y)).to_vec()];
    for k in 0..15 {
        let at = Vec2::new(6.0 + 12.0 * (k % 5) as f32, 7.0 + 13.0 * (k / 5) as f32);
        rings.push((0..24).map(|i| at + Vec2::from_angle(-(i as f32) * 0.261_799_4) * 4.0).collect());
    }
    let b = pierced(&rings, 5.0, 0.0);
    let v0 = volume(&b);
    // The top's long line, its short one, an upright, and all three at one corner.
    let (long, short, up) = (line(&b, 1), line(&b, 4), line(&b, 5));
    for (picks, cut) in [
        (vec![long.clone()], Some(60.0)),
        (vec![short.clone()], Some(40.0)),
        (vec![up.clone()], Some(5.0)),
        (vec![long, short, up], None),
    ] {
        let base = Base::new(&b, "f1", NEW, &picks).unwrap();
        assert!(!base.gaps.is_empty() && base.gaps.len() <= 2, "{:?}", base.gaps.keys());
        for r in [0.0, 0.4, 1.0, 1.9] {
            for (kind, square) in [(Fillet, section()), (Chamfer, 0.5)] {
                let made = base.at(kind, r).unwrap();
                sound(&made);
                let took = v0 - volume(&made);
                let Some(cut) = cut else { continue };
                assert!((took - square * r * r * cut).abs() < 0.05, "{kind:?} {r}: {took}");
            }
        }
    }
    let long = Base::new(&b, "f1", NEW, &[line(&b, 1)]).unwrap();
    assert!(long.at(Fillet, 3.1).is_none(), "into the holes");
}
