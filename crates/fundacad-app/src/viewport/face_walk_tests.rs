use std::sync::Arc;

use glam::Vec3;
use gpui::{point, px, size, AppContext as _, Bounds, Context, TestAppContext};

use crate::viewport::scene::tests::block;
use crate::viewport::{Camera, Viewport};

const LOW: Vec3 = Vec3::new(3.0, 2.0, -4.0);
const HIGH: Vec3 = Vec3::new(13.0, 10.0, 1.0);

fn with(f: impl FnOnce(&mut Viewport, &mut Context<Viewport>)) {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.show(&[Arc::new(block(LOW, HIGH, "ex1"))]);
            v.win.bounds = Bounds { origin: point(px(20.), px(30.)), size: size(px(800.), px(600.)) };
            v.win.camera = Camera { target: (LOW + HIGH) * 0.5, yaw: 0.6, pitch: 0.5, distance: 50.0 };
            f(v, cx)
        })
    });
}

/// The face of the block whose normal is `n`.
fn facing(v: &Viewport, n: Vec3) -> u32 {
    let body = &v.scene.bodies[0];
    body.vertices.iter().find(|x| x.normal().dot(n) > 0.99).expect("a face that way").face
}

#[test]
fn the_neighbors_of_a_face_come_in_order_round_it() {
    with(|v, _| {
        let (top, bottom) = (facing(v, Vec3::Z), facing(v, -Vec3::Z));
        let round = v.face_neighbors("body1", top);
        assert_eq!(round.len(), 4);
        assert!(!round.contains(&top) && !round.contains(&bottom), "{round:?}");
        let at = round.iter().position(|f| *f == facing(v, Vec3::X)).unwrap();
        let next = [-Vec3::Y, -Vec3::X, Vec3::Y].map(|n| facing(v, n));
        assert_eq!([1, 2, 3].map(|i| round[(at + i) % 4]), next, "clockwise from above");
        assert_eq!(v.face_neighbors("gone", top), Vec::<u32>::new());
    });
}

#[test]
fn a_face_in_sight_leaves_the_camera_and_a_hidden_one_turns_it() {
    with(|v, cx| {
        let before = v.camera().clone();
        for n in [Vec3::Z, Vec3::X, Vec3::Y] {
            v.bring_into_view("body1", facing(v, n), cx);
            assert_eq!(*v.camera(), before, "{n}");
        }
        for n in [-Vec3::Z, -Vec3::X] {
            v.win.camera = before.clone();
            v.bring_into_view("body1", facing(v, n), cx);
            let cam = v.win.motion.heading().unwrap_or(v.camera()).clone();
            assert!((cam.eye() - cam.target).normalize().dot(n) > 0.3, "{n}: {cam:?}");
            assert_eq!(cam.distance, before.distance, "{n}");
        }
    });
}

#[test]
fn a_face_beside_the_view_is_panned_to_and_not_turned_to() {
    with(|v, cx| {
        v.win.camera.target += Vec3::new(-90.0, 70.0, 0.0);
        let before = v.camera().clone();
        v.bring_into_view("body1", facing(v, Vec3::Z), cx);
        let cam = v.win.motion.heading().unwrap_or(v.camera()).clone();
        assert_eq!((cam.yaw, cam.pitch, cam.distance), (before.yaw, before.pitch, before.distance));
        assert!(cam.target.z == HIGH.z && cam.target.cmpge(LOW).all() && cam.target.cmple(HIGH).all(), "{cam:?}");
    });
}
