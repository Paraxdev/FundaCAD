use gpui::{point, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use glam::DVec2;

use super::Viewport;
use crate::commands;
use crate::i18n;
use crate::shell::test_app::{open, wait};
use crate::sketch::{Editor, Tool};

type View = Entity<Viewport>;

/// A flight moves only as frames are drawn.
fn settle(v: &View, cx: &mut VisualTestContext) {
    for _ in 0..200 {
        cx.update(|window, _| window.refresh());
        cx.executor().advance_clock(std::time::Duration::from_millis(120));
        cx.run_until_parked();
        if !cx.update(|_, cx| v.read(cx).motion.moving()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    panic!("the camera never came to rest");
}

fn sketch_on_xy(v: &View, cx: &mut VisualTestContext) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.new_sketch(json!("XY"), cx)));
    settle(v, cx);
}

fn spot(v: &View, cx: &mut VisualTestContext, x: f64, y: f64) -> Point<Pixels> {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let plane = v.sketch.as_ref().expect("a sketch is open").plane;
        v.to_screen(plane.to_3d(DVec2::new(x, y)).as_vec3()).expect("on screen")
    })
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn click_on(v: &View, cx: &mut VisualTestContext, x: f64, y: f64) {
    let at = spot(v, cx, x, y);
    click(cx, at);
}

fn keys(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn run(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| commands::run(id, window, cx));
    cx.run_until_parked();
}

fn read<R>(v: &View, cx: &mut VisualTestContext, f: impl FnOnce(&Viewport) -> R) -> R {
    cx.update(|_, cx| f(v.read(cx)))
}

fn editor<R>(v: &View, cx: &mut VisualTestContext, f: impl FnOnce(&Editor) -> R) -> R {
    read(v, cx, |v| f(v.sketch.as_ref().expect("a sketch is open")))
}

fn features(v: &View, cx: &mut VisualTestContext) -> Vec<Value> {
    read(v, cx, |v| v.session.as_ref().unwrap().doc["features"].as_array().unwrap().clone())
}

fn shapes(v: &View, cx: &mut VisualTestContext) -> usize {
    editor(v, cx, |e| e.entities.len())
}

/// Two joined lines, the chain then dropped with the Line tool still armed.
fn corner(v: &View, cx: &mut VisualTestContext) {
    keys(cx, "l");
    click_on(v, cx, -31.0, -12.0);
    click_on(v, cx, 3.0, 9.0);
    click_on(v, cx, 27.0, -16.0);
    keys(cx, "escape");
    assert_eq!(shapes(v, cx), 2);
}

#[gpui::test]
fn undo_in_a_sketch_stops_where_it_was_opened(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let drawn = features(&v, cx);

    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(shapes(&v, cx), 0);
    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(features(&v, cx).len(), 1, "the sketch itself stays");
    assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t("sketch.mode.nothingToUndo")));
    keys(cx, "ctrl-y ctrl-y");
    assert_eq!(features(&v, cx), drawn);
    keys(cx, "ctrl-y");
    assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t("sketch.mode.nothingToRedo")));

    run(cx, "finish-sketch");
    let id = drawn[0]["id"].as_str().unwrap().to_string();
    cx.update(|_, cx| v.update(cx, |v, cx| v.edit_sketch(&id, cx)));
    settle(&v, cx);
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), drawn, "work from before this edit is not undone from inside it");
    assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t("sketch.mode.nothingToUndo")));

    keys(cx, "escape");
    assert!(read(&v, cx, |v| v.sketch.is_none()));
    keys(cx, "ctrl-z");
    assert_ne!(features(&v, cx), drawn, "outside the sketch the document history is open again");

    sketch_on_xy(&v, cx);
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    cx.run_until_parked();
    assert!(read(&v, cx, |v| v.sketch.is_none() && !v.can_undo() && !v.can_redo()));
}

#[gpui::test]
fn a_badge_takes_the_click_only_in_select(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let at = spot(&v, cx, 3.0, 9.0);
    let constraints = editor(&v, cx, |e| e.constraints.clone());
    assert_eq!(editor(&v, cx, |e| e.tool), Tool::Line);
    assert_eq!(read(&v, cx, |v| v.glyph_at(at)), None);
    click(cx, at);
    assert_eq!(editor(&v, cx, |e| (e.clicks.len(), e.constraints.clone())), (1, constraints.clone()));

    keys(cx, "escape escape");
    assert_eq!(editor(&v, cx, |e| e.tool), Tool::Select);
    let badge = read(&v, cx, |v| v.glyph_at(at));
    assert!(badge.is_some(), "a badge sits on the corner");
    click(cx, at);
    assert_ne!(editor(&v, cx, |e| e.constraints.clone()), constraints);
    keys(cx, "ctrl-z");
    assert_eq!(editor(&v, cx, |e| e.constraints.clone()), constraints);
}

#[gpui::test]
fn changing_the_tool_drops_the_open_dimension_field(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    keys(cx, "escape");
    for command in ["line", "horizontal", "midpoint"] {
        let key = editor(&v, cx, |e| e.dims(0.0).first().map(|d| d.key.clone())).unwrap_or_else(|| "d".into());
        cx.update(|_, cx| v.update(cx, |v, _| v.sketch_ui.typing = Some((key, "25".into()))));
        assert!(read(&v, cx, Viewport::sketch_typing));
        run(cx, command);
        assert!(!read(&v, cx, Viewport::sketch_typing), "{command}");
    }
    run(cx, "line");
    keys(cx, "r");
    assert_eq!(editor(&v, cx, |e| e.tool), Tool::Rectangle);
}
