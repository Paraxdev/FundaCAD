use std::sync::Arc;

use glam::{Quat, Vec3};
use gpui::{AppContext as _, TestAppContext};

use super::*;
use crate::viewport::scene::tests::block;

fn tilt() -> Quat {
    Quat::from_rotation_x(0.4) * Quat::from_rotation_z(0.7)
}

/// A slanted body off the origin.
fn slanted(size: Vec3) -> Body {
    let mut b = block(Vec3::ZERO, size, "ex1");
    let turned: Vec<f32> = b
        .positions
        .chunks_exact(3)
        .flat_map(|p| (tilt() * Vec3::from_slice(p) + Vec3::new(31.0, -7.0, 12.0)).to_array())
        .collect();
    b.positions = turned;
    b
}

/// Face 0 the wall of a rod or a ball's band, its points and outward normals from `f(along, turn)`.
fn round(rows: usize, turns: usize, f: impl Fn(f32, f32) -> (Vec3, Vec3)) -> Body {
    let mut b = Body { id: "body1".into(), ..Default::default() };
    let mut normals = Vec::new();
    for r in 0..=rows {
        for t in 0..=turns {
            let (p, n) = f(r as f32 / rows as f32, t as f32 / turns as f32 * 4.0);
            b.positions.extend((tilt() * p + Vec3::new(31.0, -7.0, 12.0)).to_array());
            normals.extend((tilt() * n).to_array());
        }
    }
    let w = turns as u32 + 1;
    for r in 0..rows as u32 {
        for t in 0..turns as u32 {
            let i = r * w + t;
            b.indices.extend([i, i + 1, i + w, i + 1, i + w + 1, i + w]);
            b.face_ids.extend([0, 0]);
        }
    }
    b.normals = Some(normals);
    b
}

fn face(b: &Arc<Body>, f: u32) -> Subject {
    Subject::Face(b.clone(), vec![f])
}

fn edge(points: &[[f32; 3]]) -> Subject {
    Subject::Edge(points.iter().map(|p| tilt() * Vec3::from(*p) + Vec3::new(5.0, 9.0, -3.0)).collect())
}

fn near(got: Option<Size>, want: Size) {
    let values = |s: Size| match s {
        Size::Length(v) | Size::Diameter(v) | Size::Distance(v) | Size::Area(v) | Size::Angle(v) => [v, 0.0, 0.0],
        Size::Box(v) => v,
    };
    let got = got.unwrap_or_else(|| panic!("nothing measured, wanted {want:?}"));
    assert_eq!(std::mem::discriminant(&got), std::mem::discriminant(&want), "{got:?} is not {want:?}");
    let off = values(got).iter().zip(values(want)).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(off < 2e-3, "{got:?} is not {want:?}");
}

#[test]
fn faces_measure_as_what_they_are() {
    let b = Arc::new(slanted(Vec3::new(8.0, 5.0, 3.0)));
    near(read(&[face(&b, 5)]), Size::Area(40.0));
    near(read(&[face(&b, 0), face(&b, 1)]), Size::Distance(8.0));
    near(read(&[face(&b, 1), face(&b, 4)]), Size::Angle(90.0));
    let rod = round(3, 24, |a, t| {
        let n = Vec3::new(t.cos(), t.sin(), 0.0);
        (n * 3.25 + Vec3::Z * a * 10.0, n)
    });
    near(read(&[face(&Arc::new(rod), 0)]), Size::Diameter(6.5));
    let ball = round(12, 24, |a, t| {
        let h = a * 2.0 - 1.0;
        let n = Vec3::new(t.cos() * h.cos(), t.sin() * h.cos(), h.sin());
        (n * 4.0, n)
    });
    near(read(&[face(&Arc::new(ball), 0)]), Size::Diameter(8.0));
}

#[test]
fn edges_measure_as_what_they_are() {
    let a = edge(&[[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [12.5, 0.0, 0.0]]);
    near(read(&[edge(&[[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [12.5, 0.0, 0.0]])]), Size::Length(12.5));
    let arc: Vec<[f32; 3]> = (0..=16).map(|i| i as f32 * 0.1).map(|t| [7.0 * t.cos(), 7.0 * t.sin(), 1.0]).collect();
    near(read(&[edge(&arc)]), Size::Diameter(14.0));
    let wave: Vec<[f32; 3]> = (0..=4).map(|i| [i as f32 * 3.0, if i % 2 == 0 { 0.0 } else { 4.0 }, 0.0]).collect();
    near(read(&[edge(&wave)]), Size::Length(20.0));
    near(read(&[a, edge(&[[1.0, 3.0, 4.0], [20.0, 3.0, 4.0]])]), Size::Distance(5.0));
}

#[test]
fn two_edges_read_the_corner_they_make_whichever_way_they_run() {
    let far = [-3.0, 3.0 * 3f32.sqrt(), 0.0];
    let base = || edge(&[[0.0; 3], [9.0, 0.0, 0.0]]);
    near(read(&[base(), edge(&[[0.0; 3], far])]), Size::Angle(120.0));
    near(read(&[base(), edge(&[far, [0.0; 3]])]), Size::Angle(120.0));
    let apart = |p: [f32; 3]| [p[0], p[1], p[2] + 2.0];
    near(read(&[base(), edge(&[apart([0.0; 3]), apart(far)])]), Size::Angle(60.0));
}

#[test]
fn a_body_reads_its_box_and_what_does_not_compare_reads_nothing() {
    let b = Arc::new(block(Vec3::new(-3.0, 40.0, 2.0), Vec3::new(9.0, 45.5, 5.0), "ex1"));
    near(read(&[Subject::Body(b.clone())]), Size::Box([12.0, 5.5, 3.0]));
    assert_eq!(read(&[face(&b, 0), edge(&[[0.0; 3], [9.0, 0.0, 0.0]])]), None);
}

#[test]
fn the_words_are_in_the_documents_units() {
    let words = [Size::Length(25.4), Size::Angle(89.999999), Size::Box([25.4, 50.8, 12.7])].map(|s| s.words(Unit::In));
    let says = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(words, [says("Length", "1 in"), says("Angle", "90°"), says("Size", "1 × 2 × 0.5 in")]);
}

#[gpui::test]
fn the_line_follows_the_selection_and_the_switch(app: &mut TestAppContext) {
    let v = app.update(|cx| cx.new(|_| Viewport::new()));
    let pick = |f: u32| Pick::Face { body: "body1".into(), face: f, point: [0.0; 3], normal: [0.0, 0.0, 1.0] };
    let read = |app: &mut TestAppContext, picks: Vec<Pick>| {
        v.update(app, |v, cx| {
            v.set_selection(picks, cx);
            v.quick_watch(cx);
            assert_eq!(v.quick_readout(), None, "the last selection's size does not show for this one");
        });
        app.run_until_parked();
        v.read_with(app, |v, _| v.quick.size)
    };
    v.update(app, |v, _| v.show(&[Arc::new(block(Vec3::ZERO, Vec3::new(8.0, 5.0, 3.0), "ex1"))]));
    near(read(app, vec![pick(5)]), Size::Area(40.0));
    near(read(app, vec![pick(0), pick(1)]), Size::Distance(8.0));
    assert_eq!(read(app, vec![pick(0), pick(1), pick(5)]), None);
    assert_eq!(read(app, vec![]), None);
    quick_measure::put(false);
    assert_eq!(read(app, vec![pick(5)]), None);
    quick_measure::put(true);
}
