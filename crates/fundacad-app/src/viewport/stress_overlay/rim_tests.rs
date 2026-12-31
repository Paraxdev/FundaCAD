use glam::{Vec2, Vec3};
use gpui::{point, px, size, AppContext as _, Bounds, Modifiers, MouseButton, MouseMoveEvent, TestAppContext};

use super::{radius_at, radius_label, rim_at, rim_point, still_held, RimEvent, GRAB_R, SPOT_MIN};
use crate::viewport::stress_overlay::probe::Spot;
use crate::viewport::{Camera, OverlayKind, Viewport};

fn spot(at: [f64; 3], radius: f64) -> Spot {
    Spot { at, normal: [0., 0., 1.], radius, color: 0x22aa44 }
}

#[test]
fn the_handle_stands_to_the_camera_right_by_the_radius() {
    let p = rim_point(&spot([1., 2., 3.], 4.), Vec3::new(0., 2., 0.));
    assert!(p.distance(Vec3::new(1., 6., 3.)) < 1e-6);
}

#[test]
fn a_press_takes_the_nearest_handle_within_the_grab_ball() {
    let handles = [Some(Vec2::new(100., 100.)), None, Some(Vec2::new(108., 100.))];
    assert_eq!(rim_at(&handles, Vec2::new(105., 100.)), Some(2));
    assert_eq!(rim_at(&handles, Vec2::new(100., 100. + GRAB_R)), Some(0));
    assert_eq!(rim_at(&handles, Vec2::new(100., 100. + GRAB_R + 0.5)), None);
    assert_eq!(rim_at(&[], Vec2::ZERO), None);
}

#[test]
fn the_radius_is_the_distance_in_the_plane_facing_the_camera_to_two_figures() {
    let view = Vec3::new(0., 0., -1.);
    let r = radius_at(Vec3::ZERO, view, Vec3::new(3.456, 0., 10.), view).unwrap();
    assert_eq!(r, 3.5);
    assert_eq!(radius_at(Vec3::ZERO, view, Vec3::new(2.25, 0., 10.), view), Some(2.3), "a tie rounds up as FundaCAD 1");
    let slanted = radius_at(Vec3::ZERO, view, Vec3::new(0., 0., 10.), Vec3::new(0.3, 0., -1.)).unwrap();
    assert_eq!(slanted, 3.);
    assert_eq!(radius_at(Vec3::ZERO, view, Vec3::new(0.01, 0., 10.), view), Some(SPOT_MIN), "never under the floor");
    assert_eq!(radius_at(Vec3::ZERO, view, Vec3::new(0., 0., 10.), Vec3::X), None, "along the plane");
    assert_eq!(radius_label(2.5), "radius 2.5 mm");
    assert_eq!(radius_label(3.), "radius 3 mm");
}

fn moved(at: gpui::Point<gpui::Pixels>, held: bool) -> MouseMoveEvent {
    MouseMoveEvent { position: at, pressed_button: held.then_some(MouseButton::Left), modifiers: Modifiers::default() }
}

/// A spot of radius 5 at the origin, seen from straight above.
fn setup(v: &mut Viewport, cx: &mut gpui::Context<Viewport>) -> gpui::Point<gpui::Pixels> {
    v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
    v.win.camera = Camera { target: Vec3::ZERO, yaw: 0.3, pitch: 1.5, distance: 60.0 };
    v.set_stress_spots(vec![spot([0., 0., 0.], 5.)], cx);
    let h = v.rim_handles()[0].unwrap();
    point(px(h.x), px(h.y))
}

#[test]
fn dragging_a_rim_hands_the_panel_each_radius_and_the_end() {
    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let at = setup(v, cx);
            assert!(v.rim_move(&moved(at, false), cx), "hovering the ball is the rim's");
            assert!(v.stress_rim_cursor(), "ew-resize over the rim");
            let off = point(at.x + px(200.), at.y);
            assert!(!v.rim_move(&moved(off, false), cx) && !v.stress_rim_cursor());

            assert!(!v.rim_press(off, cx), "a press away from the ball is not the rim's");
            assert!(v.rim_press(at, cx));
            assert!(v.rim_move(&moved(point(at.x + px(2.), at.y), true), cx));
            assert!(v.take_stress_rim_events().is_empty(), "a tremble leaves the spot as it is");
            let right = v.win.camera.view().row(0).truncate();
            let far = v.screen()(right * 8.).unwrap();
            v.rim_move(&moved(point(px(far.x), px(far.y)), true), cx);
            assert_eq!(v.take_stress_rim_events(), vec![RimEvent::Radius { spot: 0, radius: 8. }]);
            assert!(
                v.stress_rim_layer(crate::theme::ActiveTheme::theme(&**cx)).is_some(),
                "the radius shows beside the cursor"
            );
            assert!(v.rim_release(cx));
            assert_eq!(v.take_stress_rim_events(), vec![RimEvent::End { spot: 0, cancelled: false }]);
            assert!(!v.rim_release(cx) && !v.stress_rim_dragging());

            assert!(v.rim_press(at, cx));
            v.stress_rim_cancel(cx);
            assert_eq!(v.take_stress_rim_events(), vec![RimEvent::End { spot: 0, cancelled: true }]);
        })
    });
}

#[test]
fn leaving_the_view_takes_the_rim_hover_off() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let at = setup(v, cx);
            v.rim_move(&moved(at, false), cx);
            v.stress_left(cx);
            assert!(!v.stress_rim_cursor());
        })
    });
}

#[test]
fn a_hidden_rim_cannot_be_grabbed() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let at = setup(v, cx);
            v.win.display.overlays.set(OverlayKind::Stress, false);
            assert!(!v.rim_move(&moved(at, false), cx) && !v.rim_press(at, cx));
            v.win.display.overlays.set(OverlayKind::Stress, true);
            assert!(v.rim_press(at, cx));
        })
    });
}

#[test]
fn a_drag_holds_only_while_its_spot_is_where_it_was() {
    let spots = [spot([0., 0., 0.], 5.), spot([10., 0., 0.], 2.)];
    assert!(still_held(&spots, 1, Vec3::new(10., 0., 0.)));
    assert!(!still_held(&spots, 1, Vec3::ZERO), "another spot in its place");
    assert!(!still_held(&spots, 2, Vec3::ZERO), "gone");
}

#[test]
fn a_drag_whose_spot_goes_ends_and_resizes_no_other() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let at = setup(v, cx);
            v.rim_move(&moved(at, false), cx);
            assert!(v.rim_press(at, cx));
            v.set_stress_spots(vec![spot([0., 0., 0.], 6.)], cx);
            assert!(v.stress_rim_dragging(), "its own radius handed back keeps the drag");
            v.set_stress_spots(vec![spot([20., 0., 0.], 5.)], cx);
            assert!(!v.stress_rim_dragging());
            assert_eq!(v.take_stress_rim_events(), vec![RimEvent::End { spot: 0, cancelled: false }]);
            let far = point(at.x + px(100.), at.y);
            assert!(!v.rim_move(&moved(far, true), cx));
            assert!(v.take_stress_rim_events().is_empty());
            v.set_stress_spots(Vec::new(), cx);
            assert!(!v.stress_rim_cursor(), "no hover past the last spot");
        })
    });
}
