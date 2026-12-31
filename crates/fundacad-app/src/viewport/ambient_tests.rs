use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::Vec3;
use gpui::{
    point, px, size, AppContext as _, Bounds, Entity, Modifiers, Pixels, Point, TestAppContext, VisualTestContext,
};
use serde_json::json;

use super::{all_bodies, centre_of};
use crate::engine::Opened;
use crate::selection::Pick;
use crate::viewport::display::{OverlayKind, Overlays};
use crate::viewport::gizmo::{Handle, Kind};
use crate::viewport::inspecting::Card;
use crate::viewport::scene::tests::block;
use crate::viewport::scene::Body;
use crate::viewport::visible::shown;
use crate::viewport::{GizmoGrab, ToolRun, Viewport};

fn named(id: &str, min: Vec3, max: Vec3) -> Arc<Body> {
    Arc::new(Body { id: id.into(), ..block(min, max, "ex1") })
}

/// Three uneven blocks off the origin, every corner a multiple of 0.25 so their centres are exact.
fn three(shift: Vec3) -> Vec<Arc<Body>> {
    vec![
        named("b1", Vec3::new(3.5, -7.25, 1.5) + shift, Vec3::new(9.0, 4.0, 2.5) + shift),
        named("b2", Vec3::new(-12.0, 2.25, -4.0) + shift, Vec3::new(-6.5, 5.0, 8.75) + shift),
        named("b3", Vec3::new(20.0, 10.5, 30.0) + shift, Vec3::new(21.0, 12.0, 30.5) + shift),
    ]
}

fn body(id: &str) -> Pick {
    Pick::Body { body: id.into() }
}

fn face(id: &str) -> Pick {
    Pick::Face { body: id.into(), face: 2, point: [4.0, -7.25, 2.0], normal: [0.0, -1.0, 0.0] }
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn moved(centre: Vec3) -> Option<(Kind, serde_json::Value, Vec3)> {
    Some((Kind::Move, json!({"type": "move"}), centre))
}

fn viewport(app: &mut TestAppContext) -> (&mut VisualTestContext, Entity<Viewport>) {
    let (cx, _overlay) = crate::overlay::test_window(app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            v.win.display.overlays = Overlays::default();
            load(v, three(Vec3::ZERO));
        })
    });
    (cx, v)
}

fn load(v: &mut Viewport, bodies: Vec<Arc<Body>>) {
    v.built = bodies.clone();
    v.show(&bodies);
}

#[test]
fn only_a_selection_of_whole_bodies_names_its_bodies() {
    assert_eq!(all_bodies(&[]), None);
    assert_eq!(all_bodies(&[body("b2")]), Some(ids(&["b2"])));
    assert_eq!(all_bodies(&[body("b3"), body("b1"), body("b3")]), Some(ids(&["b3", "b1"])));
    assert_eq!(all_bodies(&[body("b1"), face("b2")]), None);
    assert_eq!(all_bodies(&[face("b1"), body("b1")]), None);
    assert_eq!(all_bodies(&[body("b1"), Pick::Sketch { feature: "sk1".into() }]), None);
    assert_eq!(all_bodies(&[Pick::Plane { id: "XY".into() }]), None);
}

#[test]
fn the_centre_is_the_box_of_the_shown_bodies_only() {
    let bodies = three(Vec3::ZERO);
    assert_eq!(centre_of(&ids(&["b1"]), &bodies), Some(Vec3::new(6.25, -1.625, 2.0)));
    assert_eq!(centre_of(&ids(&["b2", "b1"]), &bodies), Some(Vec3::new(-1.5, -1.125, 2.375)));
    assert_eq!(centre_of(&ids(&["b9"]), &bodies), None);
    let doc = json!({"bodyVisibility": {"b1": false}}).as_object().unwrap().clone();
    let visible = shown(Some(&doc), &bodies);
    assert_eq!(centre_of(&ids(&["b1"]), &visible), None);
    assert_eq!(centre_of(&ids(&["b1", "b2"]), &visible), Some(Vec3::new(-9.25, 3.625, 2.375)));
}

#[test]
fn the_gizmo_sits_on_none_one_or_many_selected_bodies() {
    let mut app = TestAppContext::single();
    let (cx, v) = viewport(&mut app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            assert_eq!(v.ambient_target(), None);
            v.set_selection(vec![body("b1")], cx);
            assert_eq!(v.ambient_target(), moved(Vec3::new(6.25, -1.625, 2.0)));
            v.set_selection(vec![body("b1"), body("b2")], cx);
            assert_eq!(v.ambient_target(), moved(Vec3::new(-1.5, -1.125, 2.375)));
            v.set_selection(vec![body("b1"), body("b2"), body("b3")], cx);
            assert_eq!(v.ambient_target(), moved(Vec3::new(4.5, 2.375, 13.25)));
            assert_eq!(v.shown_gizmo(), moved(Vec3::new(4.5, 2.375, 13.25)));
        })
    });
}

#[test]
fn a_face_a_plane_or_a_sketch_in_the_selection_shows_no_gizmo() {
    let mut app = TestAppContext::single();
    let (cx, v) = viewport(&mut app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.set_selection(vec![body("b1"), face("b2")], cx);
            assert_eq!(v.ambient_target(), None);
            v.set_selection(vec![Pick::Plane { id: "XZ".into() }], cx);
            assert_eq!(v.ambient_target(), None);
            v.set_selection(vec![Pick::Sketch { feature: "sk1".into() }, body("b3")], cx);
            assert_eq!(v.ambient_target(), None);
            assert!(!v.ambient_shown());
        })
    });
}

#[test]
fn handles_off_or_clean_view_hides_it_and_turning_them_on_brings_it_back() {
    let mut app = TestAppContext::single();
    let (cx, v) = viewport(&mut app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.set_selection(vec![body("b2")], cx);
            let on = moved(Vec3::new(-9.25, 3.625, 2.375));
            assert_eq!(v.ambient_target(), on);
            v.win.display.overlays.set(OverlayKind::Handles, false);
            assert_eq!(v.ambient_target(), None);
            v.win.display.overlays.set(OverlayKind::Handles, true);
            v.win.display.overlays.on = false;
            assert_eq!(v.ambient_target(), None);
            v.win.display.overlays.set(OverlayKind::Edges, false);
            assert_eq!(v.ambient_target(), None);
            v.win.display.overlays.on = true;
            assert_eq!(v.ambient_target(), on);
        })
    });
}

#[test]
fn a_running_tool_or_an_inspect_card_takes_the_gizmo_away() {
    let mut app = TestAppContext::single();
    let (cx, v) = viewport(&mut app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.set_selection(vec![body("b1"), body("b3")], cx);
            let on = moved(Vec3::new(12.25, 2.375, 16.0));
            assert_eq!(v.ambient_target(), on);
            v.tool = Some(ToolRun::new(Default::default(), "Fillet".into(), "Fillet".into(), "fillet1".into(), vec![]));
            assert_eq!(v.ambient_target(), None);
            assert_eq!(v.shown_gizmo(), None);
            v.tool = None;
            assert_eq!(v.ambient_target(), on);
            v.inspect.card = Some(Card::Measure);
            assert_eq!(v.ambient_target(), None);
            v.inspect.card = None;
            assert_eq!(v.shown_gizmo(), on);
        })
    });
}

#[test]
fn the_pivot_is_taken_once_per_selection_and_follows_a_moved_scene() {
    let mut app = TestAppContext::single();
    let (cx, v) = viewport(&mut app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.set_selection(vec![body("b1"), body("b2")], cx);
            for _ in 0..100 {
                assert_eq!(v.ambient_target(), moved(Vec3::new(-1.5, -1.125, 2.375)));
            }
            assert_eq!(v.ambient.computed, 1);
            v.set_selection(vec![body("b2")], cx);
            assert_eq!(v.ambient_target(), moved(Vec3::new(-9.25, 3.625, 2.375)));
            assert_eq!(v.ambient.computed, 2);
            v.set_selection(vec![body("b2")], cx);
            v.ambient_target();
            assert_eq!(v.ambient.computed, 2);
            load(v, three(Vec3::new(7.0, -3.0, 2.0)));
            assert_eq!(v.ambient_target(), moved(Vec3::new(-2.25, 0.625, 4.375)));
            assert_eq!(v.ambient.computed, 3);
        })
    });
}

#[test]
fn a_second_document_keeps_nothing_of_the_first_gizmo() {
    let mut app = TestAppContext::single();
    let (cx, v) = viewport(&mut app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.set_selection(vec![body("b1")], cx);
            assert_eq!(v.ambient_target(), moved(Vec3::new(6.25, -1.625, 2.0)));
            let next = named("b1", Vec3::new(-40.0, 15.5, -2.25), Vec3::new(-36.0, 16.0, 7.75));
            v.load(|_| Ok(Opened::Stl((*next).clone())), cx).unwrap();
            load(v, vec![next]);
            assert_eq!(v.ambient_target(), None);
            v.set_selection(vec![body("b1")], cx);
            assert_eq!(v.ambient_target(), moved(Vec3::new(-38.0, 15.75, 2.75)));
        })
    });
}

#[test]
fn eleven_hundred_selected_bodies_cost_one_pass_then_nothing() {
    let mut app = TestAppContext::single();
    let (cx, v) = viewport(&mut app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let bodies: Vec<_> = (0..1100)
                .map(|i| {
                    let at = Vec3::new(i as f32 * 2.5 - 300.0, (i % 7) as f32 * 1.25 + 4.0, -(i % 13) as f32);
                    named(&format!("b{i}"), at, at + Vec3::new(1.5, 0.75, 2.25))
                })
                .collect();
            load(v, bodies);
            v.set_selection((0..1100).map(|i| body(&format!("b{i}"))).collect(), cx);
            let first = Instant::now();
            let target = v.ambient_target();
            let first = first.elapsed();
            assert_eq!(target, moved(Vec3::new(1074.5, 8.125, -4.875)));
            let again = Instant::now();
            for _ in 0..1000 {
                v.ambient_target();
            }
            let again = again.elapsed();
            assert_eq!(v.ambient.computed, 1);
            assert!(first < Duration::from_millis(100), "first pass took {first:?}");
            assert!(again < Duration::from_millis(5), "1000 cached calls took {again:?}");
        })
    });
}

#[test]
fn marking_ambient_flips_only_a_running_tool() {
    let mut app = TestAppContext::single();
    let (cx, v) = viewport(&mut app);
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            v.mark_ambient(true);
            assert!(v.running().is_none());
            v.tool = Some(ToolRun::new(Default::default(), "Move".into(), "Add Move 3".into(), "move3".into(), vec![]));
            assert!(!v.running().unwrap().ambient);
            v.mark_ambient(true);
            assert!(v.running().unwrap().ambient);
            v.mark_ambient(true);
            assert!(v.running().unwrap().ambient);
            v.mark_ambient(false);
            assert!(!v.running().unwrap().ambient);
        })
    });
}

/// A pixel on the X arrow of the gizmo on the selection, found the way a press finds it.
fn on_arrow(v: &mut Viewport) -> Point<Pixels> {
    let (kind, f, at) = v.shown_gizmo().unwrap();
    let shapes = v.gizmo_shapes(kind, &f, at).unwrap();
    let arrow = &shapes.iter().find(|(h, _)| *h == Handle::Arrow(0)).unwrap().1;
    arrow
        .iter()
        .map(|p| point(px(p.x), px(p.y)))
        .find(|p| v.gizmo_hit(kind, &shapes, at, *p) == Some(Handle::Arrow(0)))
        .unwrap()
}

#[test]
fn a_press_on_a_handle_of_the_selection_asks_once_for_a_move_and_keeps_the_selection() {
    let mut app = TestAppContext::single();
    let (cx, v) = viewport(&mut app);
    let grabs: Rc<RefCell<Vec<(Point<Pixels>, bool)>>> = Rc::default();
    let seen = grabs.clone();
    cx.update(|_, cx| {
        cx.subscribe(&v, move |_, g: &GizmoGrab, _| seen.borrow_mut().push((g.at, g.mods.shift))).detach();
    });
    let shift = Modifiers { shift: true, ..Default::default() };
    let at = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
            v.set_selection(vec![body("b2"), body("b1")], cx);
            let at = on_arrow(v);
            assert!(v.gizmo_press(at, &shift, cx));
            assert_eq!(v.picking.selection.picks, vec![body("b2"), body("b1")]);
            assert!(!v.gizmo_dragging());
            assert!(!v.gizmo_press(point(at.x + px(200.), at.y - px(150.)), &shift, cx));
            at
        })
    });
    assert_eq!(*grabs.borrow(), vec![(at, true)]);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.set_selection(vec![face("b1")], cx);
            assert!(!v.gizmo_press(at, &shift, cx));
            v.set_selection(vec![body("b2"), body("b1")], cx);
            v.win.display.overlays.set(OverlayKind::Handles, false);
            assert!(!v.gizmo_press(at, &shift, cx));
            v.win.display.overlays.set(OverlayKind::Handles, true);
            v.tool = Some(ToolRun::new(Default::default(), "Move".into(), "Add Move 3".into(), "move3".into(), vec![]));
            assert!(!v.gizmo_press(at, &shift, cx));
            assert!(!v.grab_gizmo(&GizmoGrab { at, mods: shift }, cx));
            v.tool = None;
            assert!(!v.grab_gizmo(&GizmoGrab { at, mods: shift }, cx));
        })
    });
    assert_eq!(grabs.borrow().len(), 1);
}

#[test]
fn the_selected_face_arrow_needs_visible_faces_on_one_body_and_handles_enabled() {
    let mut app = TestAppContext::single();
    let (cx, v) = viewport(&mut app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let arrow = Some((Vec3::new(4., -7.25, 2.), Vec3::NEG_Y));
            v.set_selection(vec![face("b1")], cx);
            assert_eq!(v.area_handle(), arrow);
            v.win.display.overlays.set(OverlayKind::Handles, false);
            assert_eq!(v.area_handle(), None);
            v.win.display.overlays.set(OverlayKind::Handles, true);
            assert_eq!(v.area_handle(), arrow);
            v.set_selection(vec![face("b1"), face("b2")], cx);
            assert_eq!(v.area_handle(), None);
            v.set_selection(vec![face("b1"), body("b2")], cx);
            assert_eq!(v.area_handle(), None);
            v.set_selection(vec![face("hidden")], cx);
            assert_eq!(v.area_handle(), None);
        })
    });
}
