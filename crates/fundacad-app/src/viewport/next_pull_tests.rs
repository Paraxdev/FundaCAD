use glam::{Vec2, Vec3};
use gpui::TestAppContext;

use super::feel::{away, turned_box};
use super::{bench, bored, round_of};
use crate::plastic::Shape;
use crate::viewport::next_pull::Seen;

#[gpui::test]
fn a_pull_right_after_a_release_starts_on_the_finished_build(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let start = b.doc();
    let top = b.find(|s| s.shape == Shape::Flat && s.normal.z > 0.8);
    let first_to = b.hold(&top, 3.0);
    b.drop_at(first_to);
    let first = b.doc();
    let value = |d: &fundacad_client::Doc| {
        let all = d["features"].as_array().unwrap();
        all.iter().filter_map(|f| f["distance"].as_f64()).sum::<f64>()
    };
    assert!(b.act(|v, _| v.push.as_ref().is_some_and(|p| p.released)), "the first still builds");

    // The face is on screen where the first pull left it, a little off the pointer's own line.
    let on = top.point + top.normal * value(&first) as f32;
    let (from, to) = b.act(|v, _| (v.to_screen(on).unwrap(), v.to_screen(on + top.normal * 2.0).unwrap()));
    b.down(from);
    b.to(from + (to - from) * 0.5);
    assert_eq!(b.doc(), first, "it waits for the build");
    b.to(to);
    b.built();
    let second = value(&b.doc());
    assert!((second - value(&first) - 2.0).abs() < 0.15, "{second} after {}", value(&first));
    assert!(b.act(|v, _| v.push.as_ref().is_some_and(|p| !p.released)), "still held");
    b.drop_at(to);
    b.built();
    assert_eq!(value(&b.doc()), second);

    b.act(|v, cx| v.undo(cx));
    assert_eq!(b.doc(), first, "two pulls are two undo steps");
    b.act(|v, cx| v.undo(cx));
    assert_eq!(b.doc(), start);
}

#[gpui::test]
fn a_pull_let_go_before_the_build_is_in_still_counts(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let top = b.find(|s| s.shape == Shape::Flat && s.normal.z > 0.8);
    let side = b.find(|s| s.shape == Shape::Flat && s.normal.z < 0.5);
    let to = b.hold(&top, 3.0);
    b.drop_at(to);
    let first = b.doc();
    let to = b.hold(&side, 2.0);
    b.drop_at(to);
    assert_eq!(b.doc(), first);
    b.built();
    b.built();
    assert_ne!(b.doc(), first);
    assert!(b.act(|v, _| v.push.is_none() && v.next_pull.is_none()));
    b.act(|v, cx| v.undo(cx));
    assert_eq!(b.doc(), first);
}

#[gpui::test]
fn a_pull_on_what_the_build_moved_away_ends_quietly(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, bored()) else { return };
    let before = b.doc();
    let bore = b.find(round_of(6.0, true));
    let top = b.find(|s| s.shape == Shape::Flat && s.normal.z > 0.8);
    let to = b.hold(&top, 4.0);
    b.drop_at(to);
    let first = b.doc();
    assert_ne!(first, before);
    let old = b.act(|v, _| v.to_screen(bore.point).unwrap());
    b.act(|v, cx| {
        let seen = v.next_pull_start(old, Default::default(), away(old, Vec2::new(0.0, -20.0)), false);
        assert!(seen, "the waiting pull takes the drag");
        if let Some(n) = v.next_pull.as_mut() {
            n.seen = Seen::Face { body: "body1".into(), point: Vec3::ZERO, normal: Vec3::Z, flat: true };
        }
        cx.notify();
    });
    b.built();
    assert_eq!(b.doc(), first, "nothing lost and nothing added");
    assert!(b.act(|v, _| v.push.is_none() && v.next_pull.is_none() && v.said.is_none()));
    b.act(|v, cx| v.undo(cx));
    assert_eq!(b.doc(), before);
}

#[gpui::test]
fn esc_drops_the_waiting_pull_and_keeps_the_first(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let top = b.find(|s| s.shape == Shape::Flat && s.normal.z > 0.8);
    let side = b.find(|s| s.shape == Shape::Flat && s.normal.z < 0.5);
    let to = b.hold(&top, 3.0);
    b.drop_at(to);
    let first = b.doc();
    let to = b.hold(&side, 2.0);
    assert!(b.act(|v, _| v.next_pull_held()));
    b.cx.simulate_keystrokes("escape");
    b.drop_at(to);
    b.built();
    assert_eq!(b.doc(), first);
}

#[gpui::test]
fn an_edge_pull_right_after_a_face_pull_rounds_the_finished_edge(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let top = b.find(|s| s.shape == Shape::Flat && s.normal.z > 0.8);
    let (edge, along) = b.low_edge_spot();
    let to = b.hold(&top, 1.0);
    b.drop_at(to);
    let first = b.doc();
    b.down(edge);
    b.to(away(edge, along.perp() * 30.0));
    let seen = b.act(|v, _| v.next_pull.as_ref().map(|n| n.seen.clone()));
    assert!(matches!(seen, Some(Seen::Edge { .. })), "{seen:?}");
    b.built();
    while b.act(|v, _| v.next_pull.is_some()) {
        std::thread::sleep(std::time::Duration::from_millis(5));
        b.built();
    }
    let made = b.doc()["features"].as_array().unwrap().len();
    b.drop_at(away(edge, along.perp() * 30.0));
    b.built();
    assert_eq!(made, 4, "the box, its move, the pull and the round, {:?}", b.doc());
    b.act(|v, cx| v.undo(cx));
    assert_eq!(b.doc(), first);
}
