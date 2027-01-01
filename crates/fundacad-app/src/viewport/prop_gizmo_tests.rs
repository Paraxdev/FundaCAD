use gpui::{point, px, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::json;

use super::super::{context::CanvasTarget, props, studio, Viewport};
use super::*;
use crate::shell::test_app::{open, wait};

const NONE: Modifiers = Modifiers { control: false, alt: false, shift: false, platform: false, function: false };

fn show(v: &Entity<Viewport>, cx: &mut VisualTestContext, workspace: studio::Workspace) {
    cx.update(|window, cx| {
        v.update(cx, |v, cx| {
            v.win.display.workspace = workspace;
            cx.notify();
        });
        window.refresh();
    });
    cx.run_until_parked();
}

/// A box with a ball prop beside it, in Render.
fn staged(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), json!([{"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0}]));
    doc.insert(
        props::KEY.into(),
        json!([{"id": "prop-1", "name": "Ball", "kind": "sphere", "position": [0, 0, 25], "size": [16, 16, 16]}]),
    );
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    wait("the box", cx, |cx| v.read(cx).shows_model() && v.read(cx).resting());
    show(v, cx, studio::Workspace::Render);
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, NONE);
    cx.simulate_mouse_down(at, MouseButton::Left, NONE);
    cx.simulate_mouse_up(at, MouseButton::Left, NONE);
    cx.run_until_parked();
}

fn read<T>(v: &Entity<Viewport>, cx: &mut VisualTestContext, f: impl Fn(&Viewport) -> T) -> T {
    cx.update(|_, cx| f(v.read(cx)))
}

/// Where on the view the ray meets the prop, near its middle.
fn on_prop(v: &Viewport) -> Option<Point<Pixels>> {
    let b = v.win.bounds;
    let spots = (0..100).flat_map(|j| (0..100).map(move |i| (i as f32 / 100.0, j as f32 / 100.0)));
    let met: Vec<_> = spots
        .map(|(x, y)| point(b.origin.x + b.size.width * x, b.origin.y + b.size.height * y))
        .filter(|at| {
            let (o, d) = v.ray_at(*at);
            v.prop_on_ray(o, d).is_some()
        })
        .collect();
    met.get(met.len() / 2).copied()
}

#[test]
fn a_prop_is_picked_in_render_alone_and_never_counts_as_a_body() {
    let mut app = TestAppContext::single();
    let Some((_files, v, cx)) = open(&mut app, None) else { return };
    staged(&v, cx);
    let at = read(&v, cx, on_prop).expect("the ball is in view");
    click(cx, at);
    assert_eq!(read(&v, cx, |v| v.selected_prop().map(str::to_owned)).as_deref(), Some("prop-1"));
    assert!(read(&v, cx, |v| v.picking.selection.picks.is_empty()));
    assert_eq!(read(&v, cx, |v| v.bodies().len()), 1);
    show(&v, cx, studio::Workspace::Model);
    assert!(read(&v, cx, |v| v.win.props.is_empty() && v.selected_prop().is_none() && on_prop(v).is_none()));
    click(cx, at);
    assert!(read(&v, cx, |v| v.selected_prop().is_none()));
}

#[test]
fn a_right_click_on_a_prop_offers_nothing_for_the_body_behind_it() {
    let mut app = TestAppContext::single();
    let Some((_files, v, cx)) = open(&mut app, None) else { return };
    staged(&v, cx);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.win.camera.pitch = 1.5;
            cx.notify();
        })
    });
    cx.run_until_parked();
    let at = read(&v, cx, on_prop).expect("the ball is in view");
    assert_eq!(read(&v, cx, |v| v.canvas_target(at)), CanvasTarget::Empty);
    show(&v, cx, studio::Workspace::Model);
    assert_ne!(read(&v, cx, |v| v.canvas_target(at)), CanvasTarget::Empty, "the box is behind the ball");
}

#[test]
fn a_drag_of_a_handle_is_one_undo_step_and_escape_puts_the_prop_back() {
    let mut app = TestAppContext::single();
    let Some((_files, v, cx)) = open(&mut app, None) else { return };
    staged(&v, cx);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.win.camera.distance *= 3.0;
            v.select_prop(Some("prop-1".into()), cx)
        })
    });
    cx.run_until_parked();
    let place = |v: &Viewport| props::find(v.doc(), "prop-1").unwrap().position;
    let start = read(&v, cx, place);
    let pull = |cx: &mut VisualTestContext, drop: bool| {
        let (from, to) = read(&v, cx, |v| {
            let up = v.prop_shapes().unwrap().into_iter().find(|(h, _)| *h == Handle::Arrow(2)).unwrap().1;
            let mid = (up[0] + up[up.len() - 1]) * 0.5;
            let at = |p: Vec2| point(px(p.x), px(p.y));
            (at(mid), at(mid - Vec2::new(0.0, 60.0)))
        });
        cx.simulate_mouse_move(from, None, NONE);
        cx.simulate_mouse_down(from, MouseButton::Left, NONE);
        for k in 1..=6 {
            cx.simulate_mouse_move(from + (to - from) * (k as f32 / 6.0), MouseButton::Left, NONE);
        }
        assert!(read(&v, cx, |v| v.prop_dragging()));
        if drop {
            cx.simulate_mouse_up(to, MouseButton::Left, NONE);
        }
        cx.run_until_parked();
        to
    };
    let whole = |v: &Viewport| props::find(v.doc(), "prop-1");
    let first = read(&v, cx, whole);
    pull(cx, true);
    let moved = read(&v, cx, whole);
    assert_ne!(moved, first);
    let to = pull(cx, false);
    assert_ne!(read(&v, cx, whole), moved);
    assert!(cx.update(|_, cx| v.update(cx, |v, cx| v.escape_local(cx))));
    cx.simulate_mouse_up(to, MouseButton::Left, NONE);
    cx.run_until_parked();
    assert_eq!(read(&v, cx, whole), moved, "Esc takes back this drag alone");
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(read(&v, cx, whole), first);
    assert_eq!(read(&v, cx, place), start);
}

#[test]
fn a_shape_goes_next_to_the_model_whatever_carries_it() {
    let mut app = TestAppContext::single();
    let Some((_files, v, cx)) = open(&mut app, None) else { return };
    staged(&v, cx);
    let add = |cx: &mut VisualTestContext, preset: props::Preset| {
        cx.update(|_, cx| v.update(cx, |v, cx| v.insert_prop(preset, cx)));
        read(&v, cx, |v| props::find(v.doc(), v.selected_prop().unwrap()).unwrap())
    };
    let alone = add(cx, props::Preset::Sphere);
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    add(cx, props::Preset::Shelf);
    assert_eq!(add(cx, props::Preset::Sphere).position, alone.position);
    assert!(add(cx, props::Preset::Sphere).position.x > alone.position.x + alone.size.x, "side by side");
}
