use gpui::{
    div, point, px, Context, InputEvent as _, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Pixels, PlatformInput, Point, Render, ScrollDelta, ScrollEvent, ScrollSource,
    StatefulInteractiveElement as _, Styled as _, TestAppContext, TouchDragEvent, TouchPhase, VisualTestContext,
    Window,
};

use crate::viewport::section_tool::tests::mounted;

fn drag(phase: TouchPhase, from: Point<Pixels>, to: Point<Pixels>) -> TouchDragEvent {
    TouchDragEvent { phase, start_position: from, position: to }
}

fn scroll(source: ScrollSource, x: f32, y: f32, phase: TouchPhase) -> ScrollEvent {
    ScrollEvent {
        position: point(px(60.), px(300.)),
        delta: ScrollDelta::Pixels(point(px(x), px(y))),
        touch_phase: phase,
        source,
        ..Default::default()
    }
}

#[gpui::test]
fn a_finger_orbits_and_a_mouse_does_not(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let (from, to) = (point(px(60.), px(300.)), point(px(110.), px(330.)));
    let turned = |cx: &mut VisualTestContext, finger: bool| {
        cx.update(|_, cx| v.update(cx, |v, _| v.nav = None));
        if finger {
            cx.simulate_event(drag(TouchPhase::Started, from, from));
        }
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        let orbiting = cx.update(|_, cx| v.read(cx).nav.is_some());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        if finger {
            cx.simulate_event(drag(TouchPhase::Ended, from, to));
        }
        assert!(cx.update(|_, cx| v.read(cx).nav.is_none() && v.read(cx).touched.is_none()));
        orbiting
    };
    assert!(!turned(cx, false));
    assert!(turned(cx, true));
    assert!(!turned(cx, false), "the finger is forgotten once it lifts");
}

#[gpui::test]
fn the_view_claims_a_finger_before_it_scrolls(app: &mut TestAppContext) {
    let (_, cx) = mounted(app);
    let at = point(px(60.), px(300.));
    let said =
        cx.update(|window, cx| window.dispatch_event(PlatformInput::TouchDrag(drag(TouchPhase::Started, at, at)), cx));
    assert!(said.default_prevented);
}

struct Rows(f32);

impl Render for Rows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("rows").w(px(200.)).h(px(400.)).overflow_y_scroll().child(div().w(px(100.)).h(px(self.0)))
    }
}

#[gpui::test]
fn a_list_with_room_claims_a_finger_going_its_way(app: &mut TestAppContext) {
    let claims = |app: &mut TestAppContext, tall: f32, e: ScrollEvent| {
        let (_, cx) = app.add_window_view(|_, _| Rows(tall));
        cx.run_until_parked();
        cx.update(|window, cx| window.dispatch_event(e.to_platform_input(), cx).default_prevented)
    };
    let (touch, pad, started) = (ScrollSource::Touch, ScrollSource::Pointer, TouchPhase::Started);
    assert!(claims(app, 900., scroll(touch, 0., -1., started)));
    assert!(!claims(app, 900., scroll(touch, -1., 0., started)), "a sideways drag is for the row's own controls");
    assert!(!claims(app, 300., scroll(touch, 0., -1., started)), "nothing to scroll");
    assert!(!claims(app, 900., scroll(pad, 0., -1., started)));
    assert!(!claims(app, 900., scroll(touch, 0., -9., TouchPhase::Moved)));
}

#[gpui::test]
fn automatic_says_what_the_last_scroll_looked_like(app: &mut TestAppContext) {
    use crate::prefs::navigation::{current, set, Wheel};
    let (_, cx) = mounted(app);
    let seen = |cx: &mut VisualTestContext| cx.update(|_, cx| current().seen(cx));
    let wheel = ScrollEvent {
        delta: ScrollDelta::Lines(point(0., 1.)),
        ..scroll(ScrollSource::Pointer, 0., 0., TouchPhase::Moved)
    };
    cx.simulate_event(scroll(ScrollSource::Touch, 0., 9., TouchPhase::Moved));
    cx.simulate_event(ScrollEvent { modifiers: Modifiers::control(), ..wheel.clone() });
    assert_eq!(seen(cx), "unseen", "a finger on the screen and Ctrl tell nothing about the device");
    cx.simulate_event(wheel);
    assert_eq!(seen(cx), "mouse");
    cx.simulate_event(scroll(ScrollSource::Pointer, 0., 9., TouchPhase::Moved));
    assert_eq!(seen(cx), if cfg!(target_os = "macos") { "touchpad" } else { "mouse" });
    cx.update(|_, cx| set(cx, |n| n.wheel = Wheel::Touchpad));
    assert_eq!(seen(cx), "none");
}
