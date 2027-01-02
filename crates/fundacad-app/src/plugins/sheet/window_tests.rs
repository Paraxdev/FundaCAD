//! A drawing's page and the Fasteners panel in a window of the whole shell, with a real engine behind it.

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::host::{self, OpenSheet};
use crate::plugins::logic::{Event, UiEvent};
use crate::plugins::running;
use crate::selection::Pick;
use crate::shell::test_app::{self, wait};
use crate::viewport::Viewport;

const DRAWINGS: &str = "FundaCAD.Drawings";
const PLUGINS: [&str; 2] = [DRAWINGS, "FundaCAD.Screws"];

fn run(command: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::commands::run(command, window, cx));
    cx.run_until_parked();
}

/// The shell with a box and its drawing on screen, the drawing's own panel beside it.
fn drawn(app: &mut TestAppContext) -> Option<(Entity<Viewport>, &mut VisualTestContext)> {
    let plugins = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    if !PLUGINS.iter().all(|id| plugins.join(id).join("logic.wasm").is_file()) {
        eprintln!("skipped: build {PLUGINS:?} with scripts/build-plugin-wasm.py");
        return None;
    }
    let (_, vp, cx) = test_app::open(app, None)?;
    cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(1400.)));
    let block = json!({"type": "box", "id": "f1", "length": 60, "width": 54, "height": 9});
    cx.update(|_, cx| vp.update(cx, |v, cx| v.edit(move |d| crate::tools::insert(d, block.clone()), cx)).unwrap());
    wait("the box", cx, |cx| !vp.read(cx).building() && vp.read(cx).body_count() == 1);
    run("drawing", cx);
    assert_eq!(panel(cx).as_deref(), Some("panel"), "a first drawing asks for its form");
    let create = UiEvent {
        surface: "panel".into(),
        node: "create".into(),
        action: "press".into(),
        value: Value::Null.to_string(),
    };
    cx.update(|_, cx| running::send(&running::running(cx, DRAWINGS).unwrap(), Event::Ui(create), cx));
    wait("the page", cx, host::is_open);
    cx.run_until_parked();
    Some((vp, cx))
}

fn open(cx: &VisualTestContext) -> bool {
    cx.read(host::is_open)
}

fn panel(cx: &VisualTestContext) -> Option<String> {
    cx.read(|cx| running::open_panel(cx).map(|(surface, _)| surface))
}

fn top() -> Pick {
    Pick::Face { body: "body1".into(), face: 5, point: [0., 0., 4.5], normal: [0., 0., 1.] }
}

fn click(id: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is not on screen")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn what_is_picked_on_the_model_closes_the_page(app: &mut TestAppContext) {
    let Some((vp, cx)) = drawn(app) else { return };
    type Start = fn(&mut Viewport, &mut gpui::Context<Viewport>);
    let starts: [(&str, Start); 5] = [
        ("section", |v, cx| v.aim_section(cx)),
        ("cut", |v, cx| v.section_across(0, cx)),
        ("points", |v, cx| v.start_point_pick("datum-point", 1, Vec::new(), cx).unwrap()),
        ("joint", |v, cx| v.start_mechanism(cx).unwrap()),
        ("sketch", |v, cx| v.new_sketch(json!("XY"), cx)),
    ];
    for (what, start) in starts {
        cx.update(|_, cx| vp.update(cx, start));
        cx.run_until_parked();
        assert!(!open(cx), "{what} leaves the page on top");
        assert_eq!(panel(cx), None, "{what}: the drawing's panel goes with its page");
        if what != "sketch" {
            run("drawing", cx);
            wait("the page again", cx, host::is_open);
            cx.run_until_parked();
            assert!(open(cx), "{what}: a page opened over it ends it and stays");
            assert!(!cx.read(|cx| vp.read(cx).uses_model()), "{what}");
        }
    }
    run("drawing", cx);
    assert!(!open(cx), "an open sketch refuses the page");
    assert!(cx.read(|cx| vp.read(cx).sketching()));
    assert_eq!(panel(cx), None);
}

#[gpui::test]
fn digits_over_a_page_never_reach_the_model(app: &mut TestAppContext) {
    let Some((vp, cx)) = drawn(app) else { return };
    let before = cx.read(|cx| vp.read(cx).doc().unwrap().clone());
    let edge = Pick::Edge { body: "body1".into(), edge: 0, mid: [-30., -27., 0.], dir: None };
    cx.update(|_, cx| vp.update(cx, |v, cx| v.set_selection(vec![edge], cx)));
    cx.run_until_parked();
    assert!(open(cx));
    cx.simulate_keystrokes("4 2");
    cx.run_until_parked();
    assert!(!cx.read(|cx| vp.read(cx).len_open()), "the edge's length box opened under the page");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| vp.read(cx).doc().unwrap().clone()), before);
    cx.update(|_, cx| host::dismiss(cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        let canvas = vp.update(cx, |v, cx| v.canvas_focus(cx));
        window.focus(&canvas, cx);
    });
    cx.simulate_keystrokes("4");
    cx.run_until_parked();
    assert!(cx.read(|cx| vp.read(cx).len_open()), "without the page the same key opens it");
}

#[gpui::test]
fn a_panel_that_gave_its_place_comes_back_with_its_button(app: &mut TestAppContext) {
    let Some((_, cx)) = drawn(app) else { return };
    assert_eq!(panel(cx).as_deref(), Some("panel"));
    run("fasteners", cx);
    assert_eq!(panel(cx).as_deref(), Some("library"));
    assert!(open(cx), "the page stays beside another panel");
    run("drawing", cx);
    assert_eq!(panel(cx).as_deref(), Some("panel"));
    assert!(open(cx), "the button brought the panel back and kept the page");
    run("fasteners", cx);
    assert_eq!(panel(cx).as_deref(), Some("library"), "one press is enough for the other one too");
}

#[gpui::test]
fn insert_over_a_page_shows_the_model_and_keeps_the_part_in_the_hand(app: &mut TestAppContext) {
    let Some((vp, cx)) = drawn(app) else { return };
    run("fasteners", cx);
    click("plugin-ui:FundaCAD.Screws:library:insert:button", cx);
    assert!(!open(cx));
    assert!(cx.read(|cx| vp.read(cx).placing()), "the page's own panel closing let go of the part");
    assert_eq!(panel(cx).as_deref(), Some("library"));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.disarm_part(cx)));

    run("drawing", cx);
    wait("the page again", cx, host::is_open);
    run("fasteners", cx);
    cx.update(|_, cx| vp.update(cx, |v, cx| v.set_selection(vec![top()], cx)));
    cx.run_until_parked();
    assert!(open(cx));
    click("plugin-ui:FundaCAD.Screws:library:insert:button", cx);
    assert!(!open(cx), "the part lands on the picked face in sight");
    assert!(cx.read(|cx| cx.global::<OpenSheet>().0.is_none()));
    wait("the part", cx, |cx| vp.read(cx).body_count() == 2);
}

#[gpui::test]
fn a_part_of_a_plugin_turned_off_meanwhile_never_lands(app: &mut TestAppContext) {
    let Some((vp, cx)) = drawn(app) else { return };
    run("fasteners", cx);
    cx.update(|_, cx| vp.update(cx, |v, cx| v.set_selection(vec![top()], cx)));
    cx.run_until_parked();
    let before = cx.read(|cx| vp.read(cx).doc().unwrap().clone());
    let at = cx.debug_bounds("plugin-ui:FundaCAD.Screws:library:insert:button").expect("the button").center();
    cx.update(|window, cx| {
        let (button, position) = (gpui::MouseButton::Left, at);
        let down = gpui::MouseDownEvent { button, position, click_count: 1, ..Default::default() };
        let up = gpui::MouseUpEvent { button, position, click_count: 1, ..Default::default() };
        window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
        window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx);
        running::stop("FundaCAD.Screws", cx);
    });
    for _ in 0..40 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        cx.run_until_parked();
    }
    assert_eq!(cx.read(|cx| vp.read(cx).doc().unwrap().clone()), before);
    assert_eq!(cx.read(|cx| vp.read(cx).body_count()), 1);
}

#[gpui::test]
fn a_part_dragged_off_the_panel_shows_the_model(app: &mut TestAppContext) {
    let Some((vp, cx)) = drawn(app) else { return };
    run("fasteners", cx);
    let id = "plugin-ui:FundaCAD.Screws:library:insert:button";
    let from = cx.debug_bounds(id).expect("the button").center();
    let none = Modifiers::none();
    cx.simulate_mouse_down(from, gpui::MouseButton::Left, none);
    let near = from + gpui::point(gpui::px(0.), gpui::px(-12.));
    cx.simulate_mouse_move(near, gpui::MouseButton::Left, none);
    cx.simulate_mouse_move(near, gpui::MouseButton::Left, none);
    cx.run_until_parked();
    assert!(open(cx), "still over its panel");
    let view = gpui::point(gpui::px(700.), gpui::px(700.));
    for _ in 0..3 {
        cx.simulate_mouse_move(view, gpui::MouseButton::Left, none);
        cx.run_until_parked();
    }
    assert!(!open(cx), "the page covers where the part would land");
    cx.simulate_mouse_up(view, gpui::MouseButton::Left, none);
    wait("the part", cx, |cx| vp.read(cx).body_count() == 2);
}

#[gpui::test]
fn a_page_ends_a_typed_edge_length(app: &mut TestAppContext) {
    let Some((vp, cx)) = drawn(app) else { return };
    cx.update(|_, cx| host::dismiss(cx));
    let edge = Pick::Edge { body: "body1".into(), edge: 0, mid: [-30., -27., 0.], dir: None };
    cx.update(|window, cx| {
        let canvas = vp.update(cx, |v, cx| {
            v.set_selection(vec![edge], cx);
            v.canvas_focus(cx)
        });
        window.focus(&canvas, cx);
    });
    cx.simulate_keystrokes("4");
    cx.run_until_parked();
    assert!(cx.read(|cx| vp.read(cx).len_open()));
    run("drawing", cx);
    wait("the page", cx, host::is_open);
    assert!(!cx.read(|cx| vp.read(cx).len_open()));
}

#[gpui::test]
fn a_closed_section_opens_under_its_title(app: &mut TestAppContext) {
    let Some((_, cx)) = drawn(app) else { return };
    let (sheet, title) =
        ("plugin-ui:FundaCAD.Drawings:panel:s-sheet:fold", "plugin-ui:FundaCAD.Drawings:panel:s-title:fold");
    let below = |cx: &mut VisualTestContext| {
        let of = |id: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(id).expect(id).origin.y;
        of(title, cx) - of(sheet, cx)
    };
    let closed = below(cx);
    click(sheet, cx);
    let open = below(cx);
    assert!(open > closed + gpui::px(150.), "paper, scale and units show: {closed} then {open}");
    click(sheet, cx);
    assert_eq!(below(cx), closed);
}

#[gpui::test]
fn plugins_follow_the_language_while_they_run(app: &mut TestAppContext) {
    let Some((_, cx)) = drawn(app) else { return };
    let texts = |cx: &VisualTestContext| {
        cx.read(|cx| {
            let panel = running::running(cx, DRAWINGS).unwrap().text("panel.title");
            let commands = crate::commands::available(cx);
            let command = commands.iter().find(|c| c.id == "fasteners").unwrap().label.to_string();
            (panel, command)
        })
    };
    let speak = |code: &str, cx: &mut VisualTestContext| {
        cx.update(|_, cx| crate::i18n::choose(cx, code));
        cx.run_until_parked();
    };
    speak("en", cx);
    let english = texts(cx);
    speak("de", cx);
    let german = texts(cx);
    speak("en", cx);
    assert_eq!(german.0, "Zeichnung");
    assert_ne!(german.1, english.1);
    assert_eq!(texts(cx), english);
}
