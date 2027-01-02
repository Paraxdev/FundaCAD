use std::prelude::v1::test;

use gpui::{point, px, size, Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::*;
use crate::shell::regions::tests::bare;

struct Win<'a> {
    vp: Entity<Viewport>,
    cx: &'a mut VisualTestContext,
}

fn win(app: &mut TestAppContext) -> Win<'_> {
    let (vp, _, cx) = bare(app);
    Win { vp, cx }
}

impl Win<'_> {
    fn send(&mut self, commands: Value) {
        self.cx.update(|_, cx| apply(commands.as_array().unwrap(), &self.vp, cx));
        self.draw();
    }

    fn point_at(&mut self, seq: i64, target: Value) -> Value {
        self.send(
            json!([{"kind": "highlight", "seq": seq, "step": seq, "of": 9, "caption": "Do this", "target": target}]),
        );
        self.told()["step"].clone()
    }

    fn told(&mut self) -> Value {
        self.cx.update(|_, cx| state(cx)).expect("the step was looked for")
    }

    /// Twice, a click or a step shows in the frame after the one it came in.
    fn draw(&mut self) {
        for _ in 0..2 {
            self.cx.update(|window, _| window.refresh());
            self.cx.run_until_parked();
        }
    }

    fn at(&mut self, name: &'static str) -> Option<Bounds<Pixels>> {
        self.cx.debug_bounds(name)
    }

    fn click(&mut self, name: &'static str) {
        let at = self.at(name).unwrap_or_else(|| panic!("{name} is not drawn")).center();
        self.cx.simulate_click(at, Modifiers::none());
        self.draw();
    }

    fn spot(&mut self, name: &str) -> Bounds<Pixels> {
        let seen = self.cx.update(|_, _| spots::seen());
        seen.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("{name} was not noted")).at
    }
}

#[test]
fn a_step_rings_its_control_and_next_answers_the_wait() {
    let mut app = TestAppContext::single();
    let mut w = win(&mut app);
    assert_eq!(w.at("guide-bubble"), None);
    let step = w.point_at(1, json!({"ui": "pick:sketch"}));
    assert_eq!((&step["found"], &step["missing"]), (&json!(true), &Value::Null));
    let (ring, tile) = (w.at("guide-ring").unwrap(), w.spot("rail-tile:sketch"));
    assert_eq!(ring.intersect(&tile), tile, "{ring:?} is around {tile:?}");
    assert!(!w.at("guide-bubble").unwrap().intersects(&ring));

    w.send(json!([{"kind": "wait", "seq": 2, "until": ["next", "tool"]}]));
    w.click("guide-next");
    let told = w.told();
    assert_eq!((&told["wait"]["done"], &told["step"]["next"]), (&json!("next"), &json!(true)));
    assert_eq!(w.at("guide-bubble"), None);
}

#[test]
fn a_bubble_that_is_gone_no_longer_holds_presses() {
    let mut app = TestAppContext::single();
    let mut w = win(&mut app);
    w.point_at(1, json!({}));
    w.send(json!([{"kind": "wait", "seq": 2, "until": ["tool"]}]));
    let at = w.at("guide-bubble").unwrap().center();
    assert!(holds(at));
    w.click("guide-next");
    assert!(w.cx.update(|_, cx| on(cx)), "the wait goes on");
    assert!(!holds(at));
}

#[test]
fn escape_and_stop_clear_the_step_and_say_so() {
    let mut app = TestAppContext::single();
    let mut w = win(&mut app);
    w.point_at(1, json!({}));
    assert!(w.at("guide-ring").is_none() && w.at("guide-bubble").is_some());
    w.send(json!([{"kind": "wait", "seq": 2, "until": ["next"]}]));
    w.cx.simulate_keystrokes("escape");
    w.draw();
    assert_eq!(w.at("guide-bubble"), None);
    let told = w.told();
    assert_eq!((&told["wait"]["done"], &told["stopped"]["n"]), (&json!("stopped"), &json!(1)));

    w.point_at(3, json!({}));
    w.click("guide-stop");
    assert_eq!(w.told()["stopped"], json!({"n": 2, "step": 3, "of": 9}));
}

#[test]
fn the_ring_goes_from_a_menu_title_to_its_row_and_the_bubble_leaves_the_menu_open() {
    let mut app = TestAppContext::single();
    let mut w = win(&mut app);
    let step = w.point_at(1, json!({"ui": "menu:File/Export..."}));
    assert_eq!(step["via"], json!("menu:File"));
    assert!(w.at("guide-hint").is_some());

    w.cx.update(|window, cx| crate::overlay::open_bar(window, cx, 0));
    w.draw();
    let (menu, bubble, ring) = (w.at("menu-card").unwrap(), w.at("guide-bubble").unwrap(), w.at("guide-ring").unwrap());
    assert!(!bubble.intersects(&menu), "{bubble:?} is off {menu:?}");
    assert!(menu.contains(&ring.center()));
    assert_eq!(w.told()["step"]["via"], Value::Null);
    w.cx.simulate_click(bubble.origin + point(px(8.), px(8.)), Modifiers::none());
    w.draw();
    assert!(w.at("menu-card").is_some());
}

#[test]
fn a_control_that_is_not_there_says_what_is_near() {
    let mut app = TestAppContext::single();
    let mut w = win(&mut app);
    let step = w.point_at(1, json!({"ui": "pick:filet"}));
    assert_eq!(step["found"], json!(false));
    assert!(w.at("guide-ring").is_none() && w.at("guide-hint").is_some());
    let step = w.point_at(2, json!({"model": "body1:top"}));
    assert_eq!(step["found"], json!(false));
}

#[test]
fn a_running_tool_answers_its_wait() {
    let mut app = TestAppContext::single();
    let mut w = win(&mut app);
    w.send(json!([{"kind": "wait", "seq": 1, "until": ["value"], "field": "radius"}]));
    assert!(w.cx.update(|_, cx| on(cx)));
    w.cx.update(|_, cx| typed("f1:radius", "4", cx));
    w.draw();
    assert_eq!(w.told()["wait"]["what"], json!("value typed: radius = 4"));
}

#[test]
fn on_a_phone_the_ring_stands_on_the_button_that_opens_the_sheet() {
    let mut app = TestAppContext::single();
    let mut w = win(&mut app);
    crate::ui::compact::INSETS.set(Some(Default::default()));
    for at in [(412., 891.), (891., 412.)] {
        w.cx.simulate_resize(size(px(at.0), px(at.1)));
        w.draw();
        let seq = at.0 as i64;
        let step = w.point_at(seq, json!({"ui": "#timeline"}));
        assert_eq!(step["found"], json!(true), "{at:?} {step}");
        let window = Bounds::new(point(px(0.), px(0.)), size(px(at.0), px(at.1)));
        let (ring, bubble) = (w.at("guide-ring").unwrap(), w.at("guide-bubble").unwrap());
        assert!(!ring.intersects(&bubble) && window.intersect(&bubble) == bubble, "{at:?} {ring:?} {bubble:?}");
    }
    crate::ui::compact::INSETS.set(None);
}

#[test]
fn a_guide_ends_where_another_document_is_opened() {
    if fundacad_client::WorkerCommand::locate().is_err() {
        return eprintln!("skipped: no fundacad-engine");
    }
    let mut app = TestAppContext::single();
    let mut w = win(&mut app);
    w.point_at(1, json!({}));
    w.send(json!([{"kind": "wait", "seq": 2, "until": ["feature"]}]));
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), json!([{"id": "f1", "type": "box", "length": 4.0, "width": 5.0, "height": 6.0}]));
    w.cx.update(|_, cx| w.vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    w.draw();
    let told = w.told();
    assert_eq!((&told["wait"]["done"], &told["step"]), (&json!("cleared"), &Value::Null), "{told}");
    assert_eq!(w.at("guide-bubble"), None);
}
