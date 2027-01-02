//! What a touch laptop sends the app, from pointer messages recorded for the window procedure.

#[path = "../../../../third_party/gpui/gpui-pre-windows/src/pointer_tests.rs"]
mod recorded;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    canvas, div, px, zoomed, Context, DispatchPhase, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, PlatformInput, Point, Render, ScrollHandle, StatefulInteractiveElement as _,
    Styled as _, TestAppContext, TouchDragEvent, VisualTestContext, Window,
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

/// A list of one long button, and beside it a button in something that takes a finger's drag as the view does.
struct Panel {
    list: ScrollHandle,
    pressed: Rc<Cell<usize>>,
    clicked: Rc<Cell<usize>>,
    beside: Rc<Cell<usize>>,
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let count = |n: &Rc<Cell<usize>>| {
            let n = n.clone();
            move || n.set(n.get() + 1)
        };
        let (pressed, clicked, beside) = (count(&self.pressed), count(&self.clicked), count(&self.beside));
        let row = div().id("row").w(px(100.)).h(px(4000.)).flex_shrink_0();
        let row = row.on_mouse_down(MouseButton::Left, move |_, _, _| pressed()).on_click(move |_, _, _| clicked());
        let claims = canvas(
            |bounds, _, _| bounds,
            |_, bounds, window, _| {
                window.on_mouse_event(move |e: &TouchDragEvent, phase, window, _| {
                    if phase == DispatchPhase::Bubble && bounds.contains(&e.start_position) {
                        window.prevent_default();
                    }
                })
            },
        );
        let list = div().id("list").w(px(100.)).h(px(150.)).overflow_y_scroll().track_scroll(&self.list);
        let view = div().id("view").w(px(100.)).h(px(150.)).relative().on_click(move |_, _, _| beside());
        div().size_full().flex().child(list.child(row)).child(view.child(claims.absolute().size_full()))
    }
}

/// How often the list's button was pressed and clicked, and the one beside it clicked.
fn panel(app: &mut TestAppContext) -> (ScrollHandle, impl Fn() -> (usize, usize, usize), &mut VisualTestContext) {
    let (list, [a, b, c]) = (ScrollHandle::new(), [0; 3].map(|n| Rc::new(Cell::new(n))));
    let (scroll, counts) = (list.clone(), [a.clone(), b.clone(), c.clone()]);
    let (_, cx) = app.add_window_view(|_, _| Panel { list, pressed: a, clicked: b, beside: c });
    (scroll, move || (counts[0].get(), counts[1].get(), counts[2].get()), cx)
}

#[gpui::test]
fn a_press_the_pen_cuts_short_clicks_nothing(app: &mut TestAppContext) {
    let (_, counts, cx) = panel(app);
    let mut glass = glass();
    play(cx, |s| {
        glass.down(10, (30., 50.), s);
        glass.moved(&[(10, (40., 50.))], s);
        glass.up(10, (40., 50.), s);
    });
    assert_eq!(counts(), (1, 1, 0), "a finger that lifts on the button clicks it");
    play(cx, |s| {
        glass.down(11, (30., 50.), s);
        glass.moved(&[(11, (40., 50.))], s);
        glass.pen_down((300., 50.), s);
    });
    assert_eq!(counts(), (2, 1, 0));
    gpui::note_pointer(gpui::PointerKind::Mouse);
}

#[gpui::test]
fn a_short_scroll_at_twice_the_size_presses_nothing(app: &mut TestAppContext) {
    let (list, counts, cx) = panel(app);
    cx.update(|window, cx| window.set_ui_zoom(2., cx));
    cx.run_until_parked();
    let mut glass = glass();
    play(cx, |s| {
        glass.down(10, (60., 100.), s);
        glass.moved(&[(10, (60., 88.))], s);
        glass.up(10, (60., 88.), s);
    });
    assert!(list.offset().y <= px(-6.));
    assert_eq!(counts(), (0, 0, 0));
}

#[gpui::test]
fn a_tap_after_a_list_that_stopped_is_a_click(app: &mut TestAppContext) {
    let (list, counts, cx) = panel(app);
    let mut glass = glass();
    play(cx, |s| {
        glass.down(10, (50., 100.), s);
        glass.moved(&[(10, (50., 60.))], s);
        // The glide goes by the real clock.
        std::thread::sleep(std::time::Duration::from_millis(150));
        glass.up(10, (50., 60.), s);
    });
    assert!(list.offset().y < px(-30.));
    play(cx, |s| {
        glass.down(11, (150., 50.), s);
        glass.up(11, (150., 50.), s);
    });
    assert_eq!(counts(), (0, 0, 1));
}

struct DropAndText(Rc<Cell<usize>>, Rc<Cell<usize>>);
impl Render for DropAndText {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use gpui::AppContext as _;
        let (d, t) = (self.0.clone(), self.1.clone());
        let text = gpui::InteractiveText::new("t", gpui::StyledText::new("Clickable text"))
            .on_click(vec![0..14], move |_, _, _| t.set(t.get() + 1));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().id("a").size(gpui::rems(6.)).on_drag(7usize, |_, _, _, cx| cx.new(|_| gpui::Empty)))
            .child(div().id("b").size(gpui::rems(6.)).on_drop(move |_: &usize, _, _| d.set(d.get() + 1)))
            .child(text)
    }
}

#[gpui::test]
fn a_finger_cut_short_neither_drops_nor_clicks_text(app: &mut TestAppContext) {
    let (d, t) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let (d2, t2) = (d.clone(), t.clone());
    let (_, cx) = app.add_window_view(|_, _| DropAndText(d2, t2));
    let mut glass = glass();
    for (cut, want) in [(false, 1), (true, 1), (false, 2)] {
        play(cx, |s| {
            glass.down(10, (50., 50.), s);
            glass.moved(&[(10, (50., 90.))], s);
        });
        play(cx, |s| {
            glass.moved(&[(10, (50., 150.))], s);
            if cut {
                glass.pen_down((300., 50.), s);
                glass.pen_hovers((300., 50.), s);
            }
            glass.up(10, (50., 150.), s);
        });
        assert_eq!(d.get(), want, "drop {cut}");
        play(cx, |s| {
            glass.down(11, (20., 197.), s);
            glass.moved(&[(11, (30., 197.))], s);
        });
        play(cx, |s| {
            if cut {
                glass.pen_down((300., 50.), s);
                glass.pen_hovers((300., 50.), s);
            }
            glass.up(11, (30., 197.), s);
        });
        assert_eq!(t.get(), want, "text {cut}");
    }
    gpui::note_pointer(gpui::PointerKind::Mouse);
}
