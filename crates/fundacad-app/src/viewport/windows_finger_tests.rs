//! What a touch laptop sends the app, from pointer messages recorded for the window procedure.

#[path = "../../../../third_party/gpui/gpui-pre-windows/src/pointer_tests.rs"]
mod recorded;

use gpui::{
    div, px, zoomed, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, PlatformInput, Point,
    Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _, TestAppContext, VisualTestContext, Window,
};
use gpui_windows::pointer::{with_keys, Pointers, Screen};

use super::{beside, boxing, camera, on_top, orbiting, pushing, show_box};
use crate::prefs::direct_edit::DirectEdit;
use crate::shell::test_app::open;
use recorded::{Glass, Send};

const ZOOM: f32 = 1.25;

/// A monitor to the left at 150 percent.
fn glass() -> Glass {
    Glass::new((-1800, 90), 1.5)
}

fn play<R>(cx: &mut VisualTestContext, run: impl FnOnce(Send) -> R) -> R {
    let done = run(&mut |e: PlatformInput| cx.update(|window, cx| window.dispatch_event(e, cx).default_prevented));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    done
}

/// Where the app's `at` is in the window's pixels, with the interface at `ZOOM`.
fn on(at: Point<Pixels>, x: f32, y: f32) -> (f32, f32) {
    ((at.x.as_f32() + x) * ZOOM, (at.y.as_f32() + y) * ZOOM)
}

#[gpui::test]
fn fingers_on_a_scaled_screen_turn_pan_zoom_and_ask_for_the_menu(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    cx.update(|window, cx| window.set_ui_zoom(ZOOM, cx));
    cx.run_until_parked();
    show_box(&v, cx);
    let (at, mut glass) = (beside(&v, cx), glass());

    play(cx, |s| {
        glass.down(10, on(at, 0., 0.), s);
        glass.moved(&[(10, on(at, 40., 20.))], s);
        glass.moved(&[(10, on(at, 80., 40.))], s);
    });
    assert!(orbiting(&v, cx) && !boxing(&v, cx));
    play(cx, |s| glass.up(10, on(at, 80., 40.), s));
    assert!(!orbiting(&v, cx));

    for (a, b) in [((40., 30.), (40., 30.)), ((-30., 0.), (30., 0.))] {
        let before = camera(&v, cx);
        play(cx, |s| {
            glass.down(20, on(at, 0., 0.), s);
            glass.down(21, on(at, 90., 0.), s);
            for k in [0.5, 1.] {
                let (x, y) = (on(at, a.0 * k, a.1 * k), on(at, 90. + b.0 * k, b.1 * k));
                glass.moved(&[(20, x), (21, y)], s);
            }
            glass.up(20, on(at, a.0, a.1), s);
            glass.up(21, on(at, 90. + b.0, b.1), s);
        });
        assert!(!orbiting(&v, cx));
        assert_ne!(camera(&v, cx), before);
    }

    glass.wait(2000);
    play(cx, |s| {
        glass.down(30, on(at, 0., 0.), s);
        glass.rest(500, s);
        glass.up(30, on(at, 0., 0.), s);
    });
    assert!(cx.read(crate::overlay::menu_open));
}

#[gpui::test]
fn a_hand_beside_the_pen_does_nothing_and_a_finger_after_it_turns_the_view(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    cx.update(|window, cx| window.set_ui_zoom(ZOOM, cx));
    cx.run_until_parked();
    show_box(&v, cx);
    cx.update(|_, _| DirectEdit { face_drag: true, edge_drag: true }.put());
    let (at, mut glass) = (on_top(&v, cx), glass());
    let before = camera(&v, cx);
    play(cx, |s| {
        glass.pen_hovers(on(at, 0., 0.), s);
        glass.palm(40, on(at, 90., 60.), s);
        glass.moved(&[(40, on(at, 90., 90.))], s);
        glass.up(40, on(at, 90., 90.), s);
    });
    assert_eq!(camera(&v, cx), before);
    assert!(!orbiting(&v, cx) && !pushing(&v, cx));

    play(cx, |s| {
        glass.down(41, on(at, 0., 0.), s);
        glass.moved(&[(41, on(at, 0., -40.))], s);
    });
    assert!(orbiting(&v, cx) && !pushing(&v, cx));
    play(cx, |s| glass.up(41, on(at, 0., -40.), s));
    gpui::note_pointer(gpui::PointerKind::Mouse);
}

struct Rows(ScrollHandle);

impl Render for Rows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rows = div().id("rows").w(px(200.)).h(px(300.)).overflow_y_scroll().track_scroll(&self.0);
        div().size_full().child(zoomed(2., rows.child(div().w(px(100.)).h(px(4000.)))))
    }
}

#[gpui::test]
fn a_flicked_list_in_a_scaled_panel_glides_on_until_a_finger_stops_it(app: &mut TestAppContext) {
    let scroll = ScrollHandle::new();
    let (_, cx) = app.add_window_view(|_, _| Rows(scroll.clone()));
    let mut glass = glass();
    play(cx, |s| {
        glass.down(10, (100., 500.), s);
        for k in 1..=6 {
            // The glide goes by the real clock.
            std::thread::sleep(std::time::Duration::from_millis(8));
            glass.moved(&[(10, (100., 500. - 40. * k as f32))], s);
        }
        glass.up(10, (100., 260.), s);
    });
    let let_go = scroll.offset().y;
    assert!((let_go.as_f32() + 120.).abs() < 2., "the panel at 200 percent moves half as far, {let_go:?}");
    let frames = |cx: &mut VisualTestContext| {
        for _ in 0..4 {
            std::thread::sleep(std::time::Duration::from_millis(8));
            cx.update(|window, cx| window.simulate_next_frame(cx));
        }
        scroll.offset().y
    };
    let gliding = frames(cx);
    assert!(gliding < let_go - px(4.), "{let_go:?} {gliding:?}");
    play(cx, |s| glass.down(11, (100., 300.), s));
    let held = scroll.offset().y;
    assert_eq!(frames(cx), held);
    play(cx, |s| glass.up(11, (100., 300.), s));
}
