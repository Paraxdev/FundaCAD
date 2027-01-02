use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use super::{
    circle, hold_landing, hole, moved, nearest, on_floor, placement, rim, snaps, step, Carried, Hit, Placement,
    SceneBody, Snap, SHAPE_POLL,
};
use crate::viewport::scene::tests::block;
use crate::viewport::scene::Body;
use crate::viewport::section_tool::tests::mounted;
use crate::viewport::Viewport;
use glam::{Vec2, Vec3};
use gpui::{point, px, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::json;

/// A round wall about `centre` along `axis` from 0 to `depth`, `turn` of a full circle of it, as face 0, its normals
/// toward the axis when `hole`.
fn wall(centre: Vec3, axis: Vec3, r: f32, depth: f32, turn: f32, hole: bool) -> SceneBody {
    let u = axis.any_orthonormal_vector();
    let w = axis.cross(u);
    let (mut positions, mut normals, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    let steps = 24;
    for i in 0..=steps {
        let a = turn * std::f32::consts::TAU * i as f32 / steps as f32;
        let out = u * a.cos() + w * a.sin();
        for z in [0.0, depth] {
            positions.extend((centre + out * r + axis * z).to_array());
            normals.extend((if hole { -out } else { out }).to_array());
        }
        if i < steps {
            let b = 2 * i;
            indices.extend([b, b + 2, b + 3, b, b + 3, b + 1]);
        }
    }
    let tris = indices.len() / 3;
    SceneBody::new(Arc::new(Body {
        positions,
        normals: Some(normals),
        indices,
        face_ids: vec![0; tris],
        face_owners: vec![Some("ex1".into())],
        ..Default::default()
    }))
}

fn close(a: Vec3, b: Vec3) -> bool {
    a.distance(b) < 1e-3
}

#[test]
fn a_hole_seats_on_its_rim_along_its_axis() {
    let body = wall(Vec3::new(5.0, 5.0, 0.0), Vec3::Z, 2.5, 10.0, 1.0, true);
    let p = hole(&body, 0, -Vec3::Z).unwrap();
    assert!(close(p.origin, Vec3::new(5.0, 5.0, 10.0)), "{p:?}");
    assert!(close(p.z, Vec3::Z), "{p:?}");
    let below = hole(&body, 0, Vec3::Z).unwrap();
    assert!(close(below.origin, Vec3::new(5.0, 5.0, 0.0)) && close(below.z, -Vec3::Z), "{below:?}");
}

#[test]
fn a_tilted_half_hole_still_finds_its_axis() {
    let axis = Vec3::new(1.0, 0.0, 1.0).normalize();
    let body = wall(Vec3::new(1.0, 2.0, 3.0), axis, 4.0, 6.0, 0.5, true);
    let p = hole(&body, 0, -axis).unwrap();
    assert!(close(p.z, axis) && close(p.origin, Vec3::new(1.0, 2.0, 3.0) + axis * 6.0), "{p:?}");
}

#[test]
fn bosses_fillets_and_flat_faces_are_no_hole() {
    assert!(hole(&wall(Vec3::ZERO, Vec3::Z, 3.0, 5.0, 1.0, false), 0, -Vec3::Z).is_none());
    assert!(hole(&wall(Vec3::ZERO, Vec3::Z, 3.0, 5.0, 0.25, true), 0, -Vec3::Z).is_none());
    let flat = SceneBody::new(Arc::new(block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1")));
    assert!(hole(&flat, 5, -Vec3::Z).is_none());
}

#[test]
fn a_flat_face_takes_the_point_and_its_normal() {
    let body = SceneBody::new(Arc::new(block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1")));
    let hit = Hit { body: 0, face: 3, point: Vec3::new(2.0, 10.0, 1.0), normal: Vec3::Y };
    assert_eq!(placement(&body, &hit, -Vec3::Y), Placement { origin: hit.point, z: Vec3::Y });
}

#[test]
fn the_engine_reads_origin_and_z_axis() {
    let p = Placement { origin: Vec3::new(1.0, -0.0, 2.123456), z: Vec3::Z };
    assert_eq!(p.json(), json!({"origin": [1.0, 0.0, 2.1235], "zAxis": [0.0, 0.0, 1.0]}));
}

#[test]
fn the_circle_fit_is_exact_on_a_circle() {
    let pts: Vec<Vec2> = (0..7).map(|i| Vec2::new(3.0, -1.0) + Vec2::from_angle(i as f32 * 0.4) * 2.0).collect();
    let (c, r) = circle(&pts).unwrap();
    assert!(c.distance(Vec2::new(3.0, -1.0)) < 1e-4 && (r - 2.0).abs() < 1e-4, "{c} {r}");
}

#[test]
fn a_round_edge_seats_at_its_centre_toward_the_viewer() {
    let ring: Vec<Vec3> =
        (0..=24).map(|i| Vec3::new(5.0, 5.0, 10.0) + (Vec2::from_angle(i as f32 * 0.2618) * 2.5).extend(0.0)).collect();
    let p = rim(&ring, -Vec3::Z).unwrap();
    assert!(close(p.origin, Vec3::new(5.0, 5.0, 10.0)) && close(p.z, Vec3::Z), "{p:?}");
    assert!(close(rim(&ring, Vec3::Z).unwrap().z, -Vec3::Z));
    assert!(rim(&ring[..5], -Vec3::Z).is_none());
    assert!(rim(&[Vec3::ZERO, Vec3::X, Vec3::X * 2.0], -Vec3::Z).is_none());
}

/// A 10 by 10 by 5 block with the four edges round its top and one up its side.
fn edged() -> SceneBody {
    let mut b = block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1");
    let top = [[0.0, 0.0, 5.0], [10.0, 0.0, 5.0], [10.0, 10.0, 5.0], [0.0, 10.0, 5.0], [0.0, 0.0, 5.0]];
    for w in top.windows(2) {
        b.edges.points.extend(w[0].iter().chain(&w[1]));
        b.edges.counts.push(2);
    }
    b.edges.points.extend([0.0, 0.0, 0.0, 0.0, 0.0, 5.0]);
    b.edges.counts.push(2);
    SceneBody::new(Arc::new(b))
}

#[test]
fn a_flat_face_snaps_to_its_corners_edge_middles_and_centre() {
    let s = snaps(&edged(), 5);
    let has = |p: Vec3, k: Snap| s.iter().any(|&(q, j)| j == k && close(p, q));
    assert!(has(Vec3::new(5.0, 5.0, 5.0), Snap::Centre));
    assert!(has(Vec3::new(10.0, 10.0, 5.0), Snap::Corner));
    assert!(has(Vec3::new(5.0, 0.0, 5.0), Snap::Middle));
    assert!(!has(Vec3::new(0.0, 0.0, 2.5), Snap::Middle), "the side edge's middle is off the top's plane");
    assert_eq!(s.len(), 1 + 4 * 3 + 1, "the side edge's top end is a corner of the top");
}

#[test]
fn a_round_face_offers_no_snaps() {
    assert!(snaps(&wall(Vec3::ZERO, Vec3::Z, 3.0, 5.0, 1.0, true), 0).is_empty());
}

#[test]
fn the_strongest_snap_in_reach_wins_then_the_nearest() {
    let flat = |p: Vec3| Some(Vec2::new(p.x, p.y));
    let points = [
        (Vec3::new(0.0, 0.0, 0.0), Snap::Centre),
        (Vec3::new(8.0, 0.0, 0.0), Snap::Corner),
        (Vec3::new(3.0, 0.0, 0.0), Snap::Middle),
        (Vec3::new(-4.0, 0.0, 0.0), Snap::Middle),
    ];
    assert_eq!(nearest(&points, flat, Vec2::ZERO, 10.0).map(|s| s.1), Some(Snap::Corner));
    assert_eq!(nearest(&points, flat, Vec2::ZERO, 5.0).map(|s| s.0), Some(Vec3::new(3.0, 0.0, 0.0)));
    assert_eq!(nearest(&points, flat, Vec2::new(30.0, 0.0), 10.0), None);
    assert_eq!(nearest(&points, |_| None, Vec2::ZERO, 10.0), None);
}

#[test]
fn the_ghost_stands_where_the_drag_would_land() {
    let b = block(Vec3::ZERO, Vec3::ONE, "ex1");
    let from = Placement { origin: Vec3::ZERO, z: Vec3::Z };
    let to = Placement { origin: Vec3::new(5.0, 0.0, 0.0), z: Vec3::X };
    let m = moved(&b, from, to);
    let at = |v: &[f32]| (0..v.len() / 3).map(|i| Vec3::from_slice(&v[i * 3..])).collect::<Vec<_>>();
    for (p, q) in at(&b.positions).into_iter().zip(at(&m.positions)) {
        assert!(close(q, Vec3::new(5.0 + p.z, p.y, -p.x)), "{p} went to {q}");
    }
    let top = at(m.normals.as_ref().unwrap())[5 * 4];
    assert!(close(top, Vec3::X), "the +Z face now faces +X, {top}");
    assert_eq!(moved(&b, from, from), b);
}

#[test]
fn a_landing_keeps_its_moved_copy_in_place_of_the_built_body() {
    let built = Arc::new(block(Vec3::ZERO, Vec3::ONE, "ex1"));
    let other = Arc::new(block(Vec3::ONE, Vec3::splat(2.0), "ex2"));
    let from = Placement { origin: Vec3::ZERO, z: Vec3::Z };
    let ghost = Arc::new(moved(&built, from, Placement { origin: Vec3::X, z: Vec3::Z }));
    let mut bodies = vec![other.clone(), built.clone()];
    hold_landing(&mut bodies, None);
    assert!(Arc::ptr_eq(&bodies[1], &built));
    let landing = (built.clone(), ghost.clone());
    hold_landing(&mut bodies, Some(&landing));
    assert!(Arc::ptr_eq(&bodies[0], &other) && Arc::ptr_eq(&bodies[1], &ghost));
    let mut remade = vec![Arc::new(block(Vec3::X, Vec3::splat(2.0), "ex1"))];
    hold_landing(&mut remade, Some(&landing));
    assert!(!Arc::ptr_eq(&remade[0], &ghost), "a remade body is shown as the engine made it");
}

#[test]
fn a_part_on_the_floor_moves_in_steps_that_fit_the_zoom() {
    assert_eq!([0.001, 0.03, 0.05, 0.3, 0.5, 3.0, 4.0, 60.0].map(step), [0.1, 0.1, 1.0, 1.0, 10.0, 10.0, 100.0, 100.0]);
}

#[test]
fn the_floor_is_met_ahead_of_the_eye_and_not_along_the_horizon() {
    let eye = Vec3::new(10.0, 0.0, 40.0);
    let down = Vec3::new(3.0, 0.0, -4.0).normalize();
    assert!(close(on_floor(eye, down, 0.0, 1e3).unwrap(), Vec3::new(40.0, 0.0, 0.0)));
    assert!(close(on_floor(eye, down, 20.0, 1e3).unwrap(), Vec3::new(25.0, 0.0, 20.0)));
    assert_eq!(on_floor(eye, down, 0.0, 49.0), None, "too far off");
    assert_eq!(on_floor(eye, -down, 0.0, 1e3), None, "behind the eye");
    assert_eq!(on_floor(eye, Vec3::new(1.0, 0.0, -0.01).normalize(), 0.0, 1e9), None);
    assert!(on_floor(Vec3::new(0.0, 0.0, -5.0), Vec3::Z, 0.0, 1e3).is_some(), "from below too");
}

type Landed = Rc<RefCell<Vec<Option<Placement>>>>;

/// A part ten long, eight of it below where it stands, and where it was put down.
fn part() -> (Carried, Landed) {
    let mesh = crate::plugins::shapes::tests::boxed(Vec3::new(-2.0, -2.0, -8.0), Vec3::new(2.0, 2.0, 2.0));
    let shape = Arc::new(crate::plugins::shapes::Shape::new(mesh, vec![]));
    let landed = Landed::default();
    let log = landed.clone();
    let carried = Carried {
        key: "lib:insert".into(),
        label: "M4x8".into(),
        land: Rc::new(move |at, _, _| log.borrow_mut().push(at)),
        part: Some(Rc::new(move |_| Some(shape.clone()))),
    };
    (carried, landed)
}

fn arm(v: &Entity<Viewport>, cx: &mut VisualTestContext, c: &Carried) -> Result<(), String> {
    let r = cx.update(|_, cx| v.update(cx, |v, cx| v.arm_part(c.clone(), cx)));
    cx.run_until_parked();
    r
}

/// Where the slanted box's top middle is in the window, and a place off the box.
fn places(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> (Point<Pixels>, Point<Pixels>) {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let b = v.win.bounds;
        let (lo, hi) = v.scene.bodies[0].extent.unwrap();
        let on = v.to_screen((lo + hi) / 2.0).unwrap();
        let off = (1..40)
            .map(|i| point(on.x, on.y + px(8.0 * i as f32)))
            .find(|p| b.contains(p) && v.placement_at(*p, None).is_none())
            .expect("the box does not reach the foot of the view");
        (on, off)
    })
}

fn press(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn placing_a_part_blocks_live_replacement_until_cancelled(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    arm(&v, cx, &part().0).unwrap();
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            assert!(v.busy());
            assert!(v.disarm_part(cx));
            assert!(!v.busy());
        })
    });
}

#[gpui::test]
fn dragging_a_placed_part_blocks_live_replacement_until_cancelled(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let (on, _) = places(&v, cx);
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            v.carry.held = Some(super::Held {
                body: 0,
                at: on,
                land: part().0.land,
                from: None,
                low: -8.0,
                original: None,
                ghost: None,
            });
            assert!(v.busy());
        })
    });
    let outside = point(px(-30.0), px(-25.0));
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| v.read(cx).busy()), "releasing beside the view must end the drag");
    arm(&v, cx, &part().0).unwrap();
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.update(|_, cx| v.read(cx).placing()), "the panel button can still arm a part");
}

#[gpui::test]
fn dragging_a_part_over_the_view_blocks_live_replacement_until_cancelled(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let (on, _) = places(&v, cx);
    cx.update(|w, cx| {
        v.update(cx, |v, cx| {
            v.drag_over(on, &part().0, cx);
            assert!(v.busy());
            v.paint_guest(false, w, cx);
            assert!(!v.busy());
        })
    });
}

#[gpui::test]
fn an_armed_part_follows_the_pointer_and_a_click_puts_it_there(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let (c, landed) = part();
    let (on, off) = places(&v, cx);
    arm(&v, cx, &c).unwrap();
    assert!(!cx.update(|_, cx| v.read(cx).guest_shown()), "nothing until the pointer is over the view");

    cx.simulate_mouse_move(on, None, Modifiers::none());
    cx.run_until_parked();
    let want = cx.update(|_, cx| {
        let v = v.read(cx);
        assert!(v.guest_shown());
        assert!(v.hover.is_none(), "no face lights under it");
        let spot = v.carry.shown.unwrap();
        assert!(!spot.free);
        assert_eq!(Some((spot.place, spot.snap)), v.placement_at(on, None));
        spot.place
    });
    press(cx, on);
    assert_eq!(*landed.borrow(), [Some(want)]);
    cx.update(|_, cx| {
        let v = v.read(cx);
        assert!(!v.placing() && v.carry.shown.is_none());
        assert!(v.picking.selection.picks.is_empty(), "the click selects nothing");
        assert!(v.carry.guest.borrow().shape().is_none(), "its picture is gone");
    });

    arm(&v, cx, &c).unwrap();
    cx.simulate_mouse_move(off, None, Modifiers::none());
    press(cx, off);
    let at = landed.borrow()[1].unwrap();
    let floor = cx.update(|_, cx| v.read(cx).scene.bodies[0].extent.unwrap().0.z);
    assert_eq!(at.z, Vec3::Z);
    assert!((at.origin.z - (floor + 8.0)).abs() < 1e-3, "it stands on the floor, {at:?} over {floor}");
}

#[gpui::test]
fn a_part_let_go_before_its_shape_is_made_waits_to_stand_on_the_floor(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let (mut c, landed) = part();
    let (on, off) = places(&v, cx);
    let (made, ready) = (c.part.take().unwrap(), Rc::new(std::cell::Cell::new(false)));
    let now = ready.clone();
    c.part = Some(Rc::new(move |cx| made(cx).filter(|_| now.get())));
    let put = |cx: &mut VisualTestContext, at| {
        arm(&v, cx, &c).unwrap();
        cx.simulate_mouse_move(at, None, Modifiers::none());
        press(cx, at);
    };
    put(cx, on);
    assert_eq!(landed.borrow().len(), 1, "on a face its height does not matter");

    put(cx, off);
    assert_eq!(landed.borrow().len(), 1);
    ready.set(true);
    cx.executor().advance_clock(SHAPE_POLL * 2);
    cx.run_until_parked();
    let floor = cx.update(|_, cx| v.read(cx).scene.bodies[0].extent.unwrap().0.z);
    let at = landed.borrow()[1].unwrap();
    assert!((at.origin.z - (floor + 8.0)).abs() < 1e-3, "{at:?} over {floor}");

    ready.set(false);
    put(cx, off);
    cx.update(|_, cx| v.update(cx, |v, _| v.win.opened += 1));
    ready.set(true);
    cx.executor().advance_clock(SHAPE_POLL * 2);
    cx.run_until_parked();
    assert_eq!(landed.borrow().len(), 2, "it does not land in another document");
}

#[gpui::test]
fn escape_or_a_press_from_before_puts_nothing_down(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let (c, landed) = part();
    let (on, _) = places(&v, cx);
    arm(&v, cx, &c).unwrap();
    cx.simulate_mouse_up(on, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.update(|_, cx| v.read(cx).placing()), "the click on the panel's button is not the one that places");

    cx.simulate_mouse_move(on, None, Modifiers::none());
    assert!(cx.update(|_, cx| v.update(cx, |v, cx| v.carry_cancel(cx))));
    cx.run_until_parked();
    press(cx, on);
    assert!(landed.borrow().is_empty());
    assert!(!cx.update(|_, cx| v.update(cx, |v, cx| v.carry_cancel(cx))), "nothing left to end");
}

#[gpui::test]
fn a_running_tool_keeps_the_hand_and_one_that_starts_empties_it(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let (c, _) = part();
    let tool = || crate::viewport::ToolRun::new(Default::default(), "Move".into(), "Add".into(), "m1".into(), vec![]);
    cx.update(|_, cx| v.update(cx, |v, _| v.tool = Some(tool())));
    assert!(arm(&v, cx, &c).is_err());
    cx.update(|_, cx| v.update(cx, |v, _| v.tool = None));
    arm(&v, cx, &c).unwrap();
    cx.update(|_, cx| v.update(cx, |v, _| v.end_pick_run()));
    assert!(!cx.update(|_, cx| v.read(cx).placing()));
}

#[gpui::test]
fn a_drag_from_a_panel_shows_the_part_only_over_the_view(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let (c, _) = part();
    let (on, off) = places(&v, cx);
    let mut over = |at: Point<Pixels>| {
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                v.drag_over(at, &c, cx);
                (v.guest_shown(), v.carry.shown.map(|s| s.free))
            })
        })
    };
    assert_eq!(over(on), (true, Some(false)));
    assert_eq!(over(off), (true, Some(true)));
    assert_eq!(over(point(px(-40.0), px(-40.0))), (false, None));
}
