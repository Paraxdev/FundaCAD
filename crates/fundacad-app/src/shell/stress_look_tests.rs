//! The Colour map select and the Bands switch under the legend, worked by keyboard.

use gpui::{AppContext as _, KeyDownEvent, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
use serde_json::json;

use super::model::Setup;
use super::{verdict, view, Step, StressPanel};
use crate::viewport::stress_overlay::colouring::{Colouring, Ramp};
use crate::viewport::Viewport;

fn key(cx: &mut VisualTestContext, name: &'static str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let keystroke = Keystroke::parse(name).unwrap();
    cx.simulate_event(KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false });
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

#[test]
fn the_look_rows_change_the_colours_by_keyboard_and_are_kept() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        crate::theme::kit::bind(cx);
    });
    let mut made = None;
    let (_, cx) = app.add_window_view(|window, cx| {
        let v = cx.new(|_| Viewport::new());
        let panel = cx.new(|cx| StressPanel::new(v, window, cx));
        made = Some(panel.clone());
        gpui_kit::base::Root::new(panel, window, cx)
    });
    let panel = made.unwrap();
    cx.update(|window, cx| {
        window.activate_window();
        panel.update(cx, |p, cx| {
            let reply = json!({"body": "body1", "surface": {
                "positions": [5, 7, 0, 35, 47, 2, 5, 47, 1], "indices": [0, 1, 2], "vonMises": [3, 8, 13],
            }});
            p.open = true;
            p.setup = Some(Setup::new(Some("body1".into())));
            p.step = Step::Results;
            p.result =
                Some(verdict::format_result(&Default::default(), crate::shell::view_controls::units::unit(), &[]));
            p.drawn = view::Drawn::from_reply(reply.as_object().unwrap());
            cx.notify();
        })
    });
    cx.run_until_parked();
    let colours = |cx: &mut VisualTestContext| cx.update(|_, cx| panel.read(cx).drawn.mesh().unwrap().colors[0]);
    let perceptual = colours(cx);

    key(cx, "tab");
    key(cx, "enter");
    key(cx, "down");
    key(cx, "enter");
    assert_eq!(Colouring::saved(), Colouring { ramp: Ramp::Rainbow, bands: false });
    let rainbow = colours(cx);
    assert_ne!(rainbow, perceptual);

    key(cx, "tab");
    key(cx, "space");
    assert_eq!(Colouring::saved(), Colouring { ramp: Ramp::Rainbow, bands: true });
    assert_ne!(colours(cx), rainbow);
}
