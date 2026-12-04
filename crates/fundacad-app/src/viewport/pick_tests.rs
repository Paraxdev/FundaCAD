use std::sync::Arc;

use fundacad_client::Body;
use glam::{Mat4, Vec2, Vec3};

use super::*;
use crate::viewport::edges;
use crate::viewport::scene::tests::block;

pub fn sphere(c: Vec3, r: f32, seg: u32, rings: u32, id: usize) -> Body {
    let (mut positions, mut normals, mut indices, mut face_ids) = (vec![], vec![], vec![], vec![]);
    let at = |i: u32, j: u32| {
        let (th, ph) = (std::f32::consts::PI * i as f32 / rings as f32, std::f32::consts::TAU * j as f32 / seg as f32);
        Vec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos())
    };
    for i in 0..=rings {
        for j in 0..=seg {
            positions.extend((c + at(i, j) * r).to_array());
            normals.extend(at(i, j).to_array());
        }
    }
    let w = seg + 1;
    for i in 0..rings {
        for j in 0..seg {
            let (a, b, cc, d) = (i * w + j, i * w + j + 1, (i + 1) * w + j + 1, (i + 1) * w + j);
            indices.extend([a, b, cc, a, cc, d]);
            face_ids.extend([i % 8, i % 8]);
        }
    }
    let (mut points, mut counts) = (vec![], vec![]);
    for i in 1..rings {
        for j in 0..=seg {
            points.extend((c + at(i, j) * r).to_array());
        }
        counts.push(w);
    }
    Body {
        id: format!("b{id}"),
        positions,
        normals: Some(normals),
        indices,
        face_ids,
        face_owners: vec![Some("ex1".into()); 8],
        edges: fundacad_client::Edges { points, counts, ..Default::default() },
        ..Default::default()
    }
}

/// A slanted quad of two triangles sharing a diagonal, the same quad again as two more faces lying exactly on it, and
/// a zero area triangle, so ties, shared edges and a degenerate triangle all occur.
fn ties(at: Vec3) -> Body {
    let (u, v) = (Vec3::new(4.0, 1.0, 0.5), Vec3::new(-0.5, 3.0, 1.5));
    let quad = [at, at + u, at + u + v, at + v];
    let mut positions: Vec<f32> = quad.iter().chain(quad.iter()).flat_map(|p| p.to_array()).collect();
    positions.extend([at, at + u * 0.5, at + u].iter().flat_map(|p| p.to_array()));
    Body {
        id: "ties".into(),
        positions,
        indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7, 8, 9, 10],
        face_ids: vec![0, 1, 2, 3, 4],
        face_owners: vec![Some("ex1".into()); 5],
        ..Default::default()
    }
}

fn scenes() -> Vec<Scene> {
    let set = |bodies: Vec<Body>| {
        let mut scene = Scene::default();
        scene.set(&bodies.into_iter().map(Arc::new).collect::<Vec<_>>());
        scene
    };
    vec![
        set(vec![block(Vec3::new(1.5, -2.0, 0.7), Vec3::new(9.0, 4.0, 5.2), "ex1")]),
        set(vec![
            block(Vec3::new(1.5, -2.0, 0.7), Vec3::new(9.0, 4.0, 5.2), "ex1"),
            block(Vec3::new(1.5, -2.0, 0.7), Vec3::new(9.0, 4.0, 5.2), "ex2"),
            block(Vec3::new(5.0, 1.0, 3.0), Vec3::new(12.0, 7.5, 8.0), "ex3"),
        ]),
        set(vec![
            sphere(Vec3::new(3.0, -1.0, 2.0), 4.5, 64, 32, 0),
            sphere(Vec3::new(6.5, 1.5, 4.0), 2.0, 24, 12, 1),
            sphere(Vec3::new(-4.0, 6.0, 1.0), 0.3, 9, 5, 2),
            ties(Vec3::new(-1.0, -3.0, 2.5)),
        ]),
        set(vec![ties(Vec3::new(0.7, 0.3, -0.4)), ties(Vec3::new(0.7, 0.3, -0.4))]),
    ]
}

fn rays(scene: &Scene) -> Vec<(Vec3, Vec3)> {
    let (lo, hi) = scene.aabb().unwrap();
    let mut seed = 0x9e37_79b9_u32;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    let mut out = Vec::new();
    let eye = (lo + hi) * 0.5 + Vec3::new(13.0, -21.0, 17.0);
    for i in 0..40 {
        for j in 0..40 {
            let p = lo.lerp(hi, 0.5) + (hi - lo) * Vec3::new(i as f32 / 26.0 - 0.75, j as f32 / 26.0 - 0.75, 0.2);
            out.push((eye, (p - eye).normalize()));
        }
    }
    let vertices: Vec<Vec3> = scene.bodies.iter().flat_map(|b| b.vertices.iter().map(|v| v.position())).collect();
    for k in 0..1500 {
        let origin = lo + (hi - lo) * Vec3::new(rnd(), rnd(), rnd()) * 3.0 - (hi - lo);
        let target = match k % 3 {
            0 => vertices[(rnd() * (vertices.len() - 1) as f32) as usize],
            1 => {
                let (a, b) = (vertices[(rnd() * (vertices.len() - 1) as f32) as usize], vertices[k % vertices.len()]);
                a.lerp(b, 0.5)
            }
            _ => lo + (hi - lo) * Vec3::new(rnd(), rnd(), rnd()),
        };
        out.push((origin, (target - origin).normalize()));
    }
    // Along a block face, from inside a body, and along an axis, where a slab sees a zero direction component.
    out.push((Vec3::new(-5.0, 1.0, 5.2), Vec3::X));
    out.push((Vec3::new(4.0, 1.0, 3.0), Vec3::new(0.3, -0.8, 0.5).normalize()));
    out.push((Vec3::new(3.0, 0.5, 40.0), -Vec3::Z));
    out
}

#[test]
fn accelerated_pick_matches_brute_force() {
    for (s, treed) in (0..scenes().len()).flat_map(|s| [(s, false), (s, true)]) {
        let scene = &scenes().swap_remove(s);
        if treed {
            for b in &scene.bodies {
                b.tree();
            }
        }
        assert!(scene.bodies.iter().all(|b| b.ready_tree().is_some() == treed));
        let cut = scene.aabb().map(|(lo, hi)| lo.z + (hi.z - lo.z) * 0.55).unwrap();
        let (mut hits, mut misses) = (0, 0);
        for (origin, dir) in rays(scene) {
            let full = pick_where(scene, origin, dir, |_| true, |_| true);
            assert_eq!(full, pick_where_brute(scene, origin, dir, |_| true, |_| true), "scene {s} ray {origin} {dir}");
            match full {
                Some(_) => hits += 1,
                None => misses += 1,
            }
            let allow = |b: usize| b != 0;
            assert_eq!(
                pick_where(scene, origin, dir, allow, |_| true),
                pick_where_brute(scene, origin, dir, allow, |_| true)
            );
            let keep = |p: Vec3| p.z <= cut;
            assert_eq!(
                pick_where(scene, origin, dir, |_| true, keep),
                pick_where_brute(scene, origin, dir, |_| true, keep)
            );
        }
        assert!(hits > 200 && misses > 50, "scene {s}: {hits} hits, {misses} misses");
    }
}

/// Faces 0 and 2 lie exactly on each other in both bodies, so only the order decides.
#[test]
fn coincident_faces_keep_the_first_body_and_triangle() {
    let scene = &scenes()[3];
    let hit = pick(scene, Vec3::new(2.4, 1.9, 9.0), Vec3::new(0.05, -0.1, -1.0).normalize()).unwrap();
    assert_eq!((hit.body, hit.face), (0, 0));
    assert_eq!(
        pick_where(scene, Vec3::new(2.4, 1.9, 9.0), Vec3::new(0.05, -0.1, -1.0).normalize(), |b| b == 1, |_| true)
            .map(|h| (h.body, h.face)),
        Some((1, 0))
    );
}

#[test]
fn a_sliver_at_a_sphere_pole_gives_no_hit_off_the_mesh() {
    let scene = &scenes()[2];
    let (origin, dir) = (Vec3::new(-2.6778164, 8.652985, 9.805027), Vec3::new(0.34125075, -0.5801682, -0.73956245));
    for hit in [pick(scene, origin, dir), pick_where_brute(scene, origin, dir, |_| true, |_| true)] {
        let hit = hit.unwrap();
        assert_eq!(hit.body, 0);
        assert!((hit.point.distance(Vec3::new(3.0, -1.0, 2.0)) - 4.5).abs() < 0.02, "{}", hit.point);
    }
}

#[test]
fn hits_the_near_face_of_a_block() {
    let mut scene = Scene::default();
    scene.set(&[Arc::new(block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1"))]);
    let hit = pick(&scene, Vec3::new(3.0, 4.0, 50.0), -Vec3::Z).unwrap();
    assert_eq!(hit.face, 5);
    assert!((hit.point - Vec3::new(3.0, 4.0, 5.0)).length() < 1e-4);
    assert_eq!(hit.normal, Vec3::Z);
    assert!(pick(&scene, Vec3::new(30.0, 4.0, 50.0), -Vec3::Z).is_none());
}

#[test]
fn no_bodies_and_an_empty_body_pick_nothing() {
    let mut scene = Scene::default();
    assert_eq!(pick(&scene, Vec3::new(1.0, 2.0, 9.0), -Vec3::Z), None);
    scene.set(&[Arc::new(Body { id: "empty".into(), ..Default::default() })]);
    assert_eq!(pick(&scene, Vec3::new(1.0, 2.0, 9.0), -Vec3::Z), None);
}

#[test]
fn a_tree_is_kept_per_mesh_and_built_in_the_background() {
    let (a, b) = (
        Arc::new(block(Vec3::new(1.0, 1.0, 0.5), Vec3::new(4.0, 3.0, 2.0), "ex1")),
        Arc::new(block(Vec3::new(20.0, 1.0, 0.5), Vec3::new(24.0, 3.0, 2.0), "ex2")),
    );
    let mut scene = Scene::default();
    scene.set(&[a.clone(), b.clone()]);
    assert!(scene.bodies.iter().all(|s| s.ready_tree().is_none()));
    scene.warm_trees();
    let started = std::time::Instant::now();
    while !scene.bodies.iter().all(|s| s.ready_tree().is_some()) {
        assert!(started.elapsed().as_secs() < 30, "the background trees never landed");
        std::thread::yield_now();
    }
    let tree_of = |scene: &Scene, i: usize| scene.bodies[i].ready_tree().map(|t| t as *const _);
    let a_tree = tree_of(&scene, 0);
    scene.set(&[b.clone(), a.clone()]);
    assert_eq!(tree_of(&scene, 1), a_tree);
    let c = Arc::new(block(Vec3::new(1.0, 1.0, 0.5), Vec3::new(4.0, 3.0, 2.0), "ex1"));
    scene.set(&[c, b]);
    assert!(scene.bodies[0].ready_tree().is_none(), "a new mesh gets a new tree");
    assert!(scene.bodies[1].ready_tree().is_some());
}

/// Timing probe, not a pass or fail check: cargo test --bin fundacad-app hover_cost_per_move -- --ignored --nocapture
#[test]
#[ignore]
fn hover_cost_per_move() {
    let n = 20usize;
    let bodies: Vec<Arc<Body>> = (0..n * n)
        .map(|k| Arc::new(sphere(Vec3::new((k % n) as f32 * 10.0, (k / n) as f32 * 10.0, 0.0), 4.5, 64, 32, k)))
        .collect();
    let mut scene = Scene::default();
    scene.set(&bodies);
    let tris = scene.triangles();
    let lines: Vec<Vec<Vec<Vec3>>> = bodies.iter().map(|b| edges::polylines(b)).collect();
    let reach: Vec<_> = lines.iter().map(|l| edges::span_of(l)).collect();
    let edge_pts: usize = lines.iter().flatten().map(|l| l.len()).sum();
    let eye = Vec3::new(95.0, -150.0, 200.0);
    let (w, h) = (1600.0f32, 1000.0f32);
    let m = Mat4::perspective_rh(0.8, w / h, 0.1, 5000.0) * Mat4::look_at_rh(eye, Vec3::new(95.0, 95.0, 0.0), Vec3::Z);
    let inv = m.inverse();
    let project = |p: Vec3| {
        let c = m * p.extend(1.0);
        (c.w > 1e-6).then(|| Vec2::new((c.x / c.w + 1.0) * 0.5 * w, (1.0 - c.y / c.w) * 0.5 * h))
    };
    let t = std::time::Instant::now();
    for b in &scene.bodies {
        b.tree();
    }
    let build_ms = t.elapsed().as_secs_f64() * 1e3;
    let moves = 60;
    let (mut face_ns, mut brute_ns, mut edge_ns, mut hits) = (0u128, 0u128, 0u128, 0);
    for k in 0..moves {
        let cur = Vec2::new(400.0 + k as f32 * 13.0, 300.0 + k as f32 * 7.0);
        let ndc = Vec2::new(cur.x / w * 2.0 - 1.0, 1.0 - cur.y / h * 2.0);
        let dir = (inv.project_point3(ndc.extend(1.0)) - eye).normalize();
        let t = std::time::Instant::now();
        let hit = pick(&scene, eye, dir);
        face_ns += t.elapsed().as_nanos();
        let t = std::time::Instant::now();
        assert_eq!(hit, pick_where_brute(&scene, eye, dir, |_| true, |_| true));
        brute_ns += t.elapsed().as_nanos();
        hits += hit.is_some() as usize;
        let t = std::time::Instant::now();
        let mut c = 0;
        for (l, r) in lines.iter().zip(&reach) {
            if r.is_some_and(|(lo, hi)| !edges::box_near(lo, hi, &project, cur, 8.0)) {
                continue;
            }
            c += edges::within(l, &project, cur, 8.0).len();
        }
        std::hint::black_box(c);
        edge_ns += t.elapsed().as_nanos();
    }
    let ms = |ns: u128| ns as f64 / moves as f64 / 1e6;
    eprintln!(
        "BENCH tris={tris} edge_pts={edge_pts} hits={hits}/{moves} tree_build_ms={build_ms:.1} brute_pick_ms={:.3} tree_pick_ms={:.4} culled_edge_scan_ms={:.3} per_move_ms(2 face + edge)={:.3}",
        ms(brute_ns),
        ms(face_ns),
        ms(edge_ns),
        2.0 * ms(face_ns) + ms(edge_ns)
    );
}
