use std::collections::VecDeque;
use std::sync::Arc;

use glam::Vec3;
use gpui::TestAppContext;
use serde_json::{json, Map, Value};

use super::{keep, look, made, picture, put, settle, Ask, Look, Mesh, Shape, Shapes, State, Thread, KEPT};

fn reply(positions: &[Vec3], normals: &[Vec3], indices: &[u32]) -> Map<String, Value> {
    let flat = |v: &[Vec3]| v.iter().flat_map(|p| p.to_array()).collect::<Vec<f32>>();
    let mesh = json!({"positions": flat(positions), "normals": flat(normals), "indices": indices});
    Map::from_iter([("mesh".to_owned(), mesh)])
}

/// A box, no vertex shared between two of its sides, as the engine sends one.
pub(crate) fn boxed(lo: Vec3, hi: Vec3) -> Mesh {
    let (mut p, mut n, mut t) = (Vec::new(), Vec::new(), Vec::new());
    for axis in 0..3 {
        for high in [false, true] {
            let base = p.len() as u32;
            for (a, b) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                let mut at = lo;
                at[axis] = if high { hi[axis] } else { lo[axis] };
                at[(axis + 1) % 3] = [lo, hi][a][(axis + 1) % 3];
                at[(axis + 2) % 3] = [lo, hi][b][(axis + 2) % 3];
                p.push(at);
                n.push(Vec3::AXES[axis] * if high { 1.0 } else { -1.0 });
            }
            t.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        }
    }
    Mesh::read(&reply(&p, &n, &t)).unwrap()
}

/// A closed rod of radius `r` along Z from `lo` to `hi`.
fn rod(r: f32, lo: f32, hi: f32) -> Mesh {
    const STEPS: u32 = 48;
    let (mut p, mut n, mut t) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..=STEPS {
        let (y, x) = (i as f32 / STEPS as f32 * std::f32::consts::TAU).sin_cos();
        for z in [lo, hi] {
            p.push(Vec3::new(x * r, y * r, z));
            n.push(Vec3::new(x, y, 0.0));
        }
        for (z, up) in [(lo, -1.0), (hi, 1.0)] {
            p.push(Vec3::new(x * r, y * r, z));
            n.push(Vec3::Z * up);
        }
        if i < STEPS {
            let (a, b) = (4 * i, 4 * i + 4);
            t.extend([a, b, b + 1, a, b + 1, a + 1]);
        }
    }
    for (off, z) in [(2, lo), (3, hi)] {
        let middle = p.len() as u32;
        p.push(Vec3::Z * z);
        n.push(Vec3::Z * if z == lo { -1.0 } else { 1.0 });
        t.extend((0..STEPS).flat_map(|i| [middle, 4 * i + off, 4 * i + 4 + off]));
    }
    Mesh::read(&reply(&p, &n, &t)).unwrap()
}

fn alpha(rgba: &[u8], w: usize, x: usize, y: usize) -> u8 {
    rgba[(y * w + x) * 4 + 3]
}

#[test]
fn a_mesh_has_its_sharp_edges_and_none_across_a_smooth_side() {
    let b = boxed(Vec3::new(-1.0, -2.0, -3.0), Vec3::new(1.0, 2.0, 4.0));
    assert_eq!(b.creases.len(), 12, "a box has twelve edges and no diagonals");
    assert_eq!(b.low(), -3.0);
    let r = rod(3.0, -10.0, 0.0);
    assert_eq!(r.creases.len(), 2 * 48, "the two rims only");
    assert!(r.creases.iter().all(|c| c[0].z == c[1].z), "no line along the rod");
}

#[test]
fn a_reply_that_is_no_sound_mesh_is_refused() {
    let (p, n) = ([Vec3::ZERO, Vec3::X, Vec3::Y], [Vec3::Z; 3]);
    assert!(Mesh::read(&reply(&p, &n, &[0, 1, 2])).is_some());
    assert!(Mesh::read(&Map::new()).is_none());
    assert!(Mesh::read(&reply(&p, &n, &[])).is_none(), "nothing to show");
    assert!(Mesh::read(&reply(&p, &n, &[0, 1])).is_none());
    assert!(Mesh::read(&reply(&p, &n, &[0, 1, 3])).is_none(), "an index past the end");
    assert!(Mesh::read(&reply(&p, &n[..2], &[0, 1, 2])).is_none());
    let mut bad = reply(&p, &n, &[0, 1, 2]);
    bad["mesh"]["positions"][4] = Value::Null;
    assert!(Mesh::read(&bad).is_none());
}

#[test]
fn the_still_fills_its_picture_and_leaves_the_rest_clear() {
    let (w, h) = (160, 80);
    for mesh in [boxed(Vec3::splat(-1.0), Vec3::ONE), rod(4.0, -60.0, 0.0), rod(0.01, -0.2, 0.0)] {
        let rgba = picture::draw(&mesh, &[], w, h);
        assert_eq!(rgba.len(), w * h * 4);
        let on = |x: usize, y: usize| alpha(&rgba, w, x, y) > 0;
        assert_eq!(alpha(&rgba, w, w / 2, h / 2), 255);
        assert!([(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)].iter().all(|&(x, y)| !on(x, y)));
        let wide = (0..w).filter(|x| (0..h).any(|y| on(*x, y))).count() as f32 / w as f32;
        let high = (0..h).filter(|y| (0..w).any(|x| on(x, *y))).count() as f32 / h as f32;
        assert!(wide.max(high) > 0.8 && wide.max(high) < 0.95, "{wide} by {high}");
    }
}

#[test]
fn a_thread_shows_between_its_ends_only_and_turns_the_way_it_is_cut() {
    let (w, h) = (120, 120);
    let rod = rod(4.0, -20.0, 0.0);
    let cut = |from: f32, to: f32, left: bool| {
        picture::draw(&rod, &[Thread { diameter: 8.0, pitch: 1.25, from, to, left }], w, h)
    };
    let plain = picture::draw(&rod, &[], w, h);
    let changed = |a: &[u8]| a.iter().zip(&plain).filter(|(a, b)| a != b).count();
    let (whole, half) = (changed(&cut(-20.0, 0.0, false)), changed(&cut(-20.0, -10.0, false)));
    assert!(half > 500 && whole > half * 3 / 2, "{half} of {whole}");
    assert_eq!(changed(&cut(5.0, 9.0, false)), 0, "none where the rod does not reach");
    assert_ne!(cut(-20.0, 0.0, false), cut(-20.0, 0.0, true));
}

fn ask(n: usize) -> Ask {
    Ask { generator: "fastener".into(), params: json!({"n": n}), threads: vec![] }
}

fn small() -> Shape {
    Shape::new(boxed(Vec3::ZERO, Vec3::ONE), vec![])
}

#[test]
fn a_crease_far_off_the_picture_costs_nothing_and_one_across_it_still_shows() {
    let (w, h) = (60, 40);
    let mesh = |creases: Vec<[Vec3; 2]>| Mesh { creases, ..boxed(Vec3::ZERO, Vec3::ONE) };
    let place = |p: Vec3| Vec3::new(p.x * 60.0, p.y * 40.0, p.z);
    let draw = |c| picture::render(&mesh(c), &[], (w, h), 1, glam::Mat3::IDENTITY, place, false);
    let bare = draw(vec![]);
    let far = Vec3::new(1e9, 0.5, 2.0);
    let before = std::time::Instant::now();
    assert_eq!(draw(vec![[Vec3::new(5.0, 0.5, 2.0), far]; 50]), bare);
    let across = draw(vec![[Vec3::new(-1e9, 0.5, 2.0), far]; 50]);
    assert!(before.elapsed().as_secs() < 5);
    let row = |rgba: &[u8], y: usize| rgba[y * w * 4..(y + 1) * w * 4].to_vec();
    assert_ne!(row(&across, 20), row(&bare, 20));
    assert_eq!(row(&across, 10), row(&bare, 10));
}

#[test]
fn a_cancelled_shape_is_asked_for_again_and_a_failed_one_is_not() {
    let app = TestAppContext::single();
    app.update(|cx| {
        let no = |cancelled| Err::<Arc<Shape>, _>(("stopped".to_owned(), cancelled));
        put(ask(0), State::Making, cx);
        settle(ask(0), no(true), cx);
        assert!(cx.global::<Shapes>().kept.is_empty());
        settle(ask(0), no(false), cx);
        assert!(matches!(look(&ask(0), cx), Look::Failed));
    });
}

#[test]
fn made_shapes_are_kept_the_longest_unused_dropped_first() {
    let app = TestAppContext::single();
    app.update(|cx| {
        assert!(made(&ask(0), cx).is_none());
        assert!(matches!(look(&ask(0), cx), Look::NoEngine), "nothing can make it without a document");
        for n in 0..KEPT {
            keep(ask(n), small(), cx);
        }
        assert!(matches!(look(&ask(0), cx), Look::Made(_)));
        keep(ask(KEPT), small(), cx);
        assert!(made(&ask(0), cx).is_some(), "it was just shown");
        assert!(made(&ask(1), cx).is_none());
        let kept: &VecDeque<_> = &cx.global::<Shapes>().kept;
        assert_eq!(kept.len(), KEPT);
        let other =
            Ask { threads: vec![Thread { diameter: 1.0, pitch: 0.2, from: 0.0, to: 1.0, left: false }], ..ask(0) };
        assert!(made(&other, cx).is_none(), "another thread is another picture");
    });
}
