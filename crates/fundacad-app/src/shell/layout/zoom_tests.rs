use std::{cell::RefCell, rc::Rc};

use gpui::{
    anchored, deferred, div, point, prelude::*, px, size, zoomed, App, Bounds, Context, Modifiers, MouseButton,
    MouseDownEvent, Pixels, Point, Render, TestAppContext, VisualTestContext, Window,
};

type Seen = Rc<RefCell<Vec<(Point<Pixels>, Point<Pixels>, f32)>>>;

struct Area {
    factor: f32,
    seen: Seen,
}

impl Render for Area {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let seen = self.seen.clone();
        let listen = move |e: &MouseDownEvent, window: &mut Window, _: &mut App| {
            seen.borrow_mut().push((e.position, window.mouse_position(), window.area_zoom()));
        };
        let menu =
            anchored().position(point(px(30.), px(40.))).child(div().size(px(20.)).debug_selector(|| "MENU".into()));
        let inner = div()
            .ml(px(10.))
            .mt(px(5.))
            .w(px(100.))
            .debug_selector(|| "INNER".into())
            .on_mouse_down(MouseButton::Left, listen)
            .child(div().h(px(50.)))
            .child(div().debug_selector(|| "TEXT".into()).child("The quick brown fox jumps over the lazy dog"))
            .child(deferred(menu));
        div()
            .size_full()
            .flex()
            .items_start()
            .child(zoomed(self.factor, inner))
            .child(div().size(px(7.)).debug_selector(|| "AFTER".into()))
    }
}

#[gpui::test]
fn an_area_lays_out_and_listens_in_its_own_pixels(cx: &mut TestAppContext) {
    let seen = Seen::default();
    let (area, cx) = cx.add_window_view(|_, _| Area { factor: 1., seen: seen.clone() });
    let at = |cx: &mut VisualTestContext, id: &'static str| cx.debug_bounds(id).unwrap();
    let plain = ["INNER", "TEXT", "MENU"].map(|id| at(cx, id));
    assert_eq!(at(cx, "AFTER").left(), px(110.));

    area.update(cx, |a, cx| {
        a.factor = 2.;
        cx.notify();
    });
    cx.run_until_parked();
    for (id, was) in ["INNER", "TEXT", "MENU"].into_iter().zip(plain) {
        let doubled = Bounds::new(was.origin.map(|v| v * 2.), was.size.map(|v| v * 2.));
        assert_eq!(at(cx, id), doubled, "{id} wraps and stands as before, twice the size");
    }
    assert_eq!(at(cx, "AFTER").left(), px(220.), "what stands beside it makes room");
    assert_eq!(at(cx, "AFTER").size, size(px(7.), px(7.)));

    cx.simulate_mouse_down(point(px(60.), px(50.)), MouseButton::Left, Modifiers::default());
    let own = point(px(30.), px(25.));
    assert_eq!(*seen.borrow(), [(own, own, 2.)]);
    cx.update(|window, _| {
        assert_eq!((window.area_zoom(), window.mouse_position()), (1., point(px(60.), px(50.))));
    });
    cx.simulate_mouse_down(point(px(215.), px(50.)), MouseButton::Left, Modifiers::default());
    assert_eq!(seen.borrow().len(), 2, "pressed where it is drawn");
    cx.simulate_mouse_down(point(px(225.), px(50.)), MouseButton::Left, Modifiers::default());
    assert_eq!(seen.borrow().len(), 2);
}
