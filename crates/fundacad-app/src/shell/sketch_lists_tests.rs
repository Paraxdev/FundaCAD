use gpui::{px, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::super::test_app::open_shell;
use super::super::Shell;
use crate::viewport::Viewport;

struct Rig<'a> {
    v: Entity<Viewport>,
    s: Entity<Shell>,
    cx: &'a mut VisualTestContext,
}

fn rig(app: &mut TestAppContext, entities: Value, constraints: Value) -> Option<Rig<'_>> {
    let (_files, v, s, cx) = open_shell(app, None)?;
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut doc = crate::files::new_document();
    let sketch = json!({"id": "s1", "type": "sketch", "plane": "XY", "entities": entities, "constraints": constraints});
    doc.insert("features".into(), json!([sketch]));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.open_doc(doc, cx).unwrap();
            v.edit_sketch("s1", cx);
        })
    });
    let mut r = Rig { v, s, cx };
    r.redraw();
    Some(r)
}

fn rectangle() -> Value {
    json!([
        {"type": "rectangle", "id": "r1", "x": 0, "y": 0, "width": 30, "height": 18},
        {"type": "circle", "id": "c1", "x": 60, "y": 0, "radius": 5}
    ])
}

impl Rig<'_> {
    fn redraw(&mut self) {
        for _ in 0..3 {
            self.cx.update(|window, _| window.refresh());
            self.cx.run_until_parked();
        }
    }
    fn click(&mut self, selector: &'static str, held: Modifiers) {
        let at = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
        self.cx.simulate_mouse_move(at, None, held);
        self.cx.simulate_mouse_down(at, MouseButton::Left, held);
        self.cx.simulate_mouse_up(at, MouseButton::Left, held);
        self.redraw();
    }
    fn press(&mut self, selector: &'static str) {
        self.click(selector, Modifiers::none());
    }
    fn typed(&mut self, selector: &'static str, value: &str) {
        self.press(selector);
        let keys: Vec<String> = value.chars().map(String::from).collect();
        self.cx.simulate_keystrokes(&format!("ctrl-a {}", keys.join(" ")));
        self.redraw();
    }
    fn selected(&mut self) -> Vec<String> {
        self.cx.update(|_, cx| self.v.read(cx).sketch_editor().unwrap().selected.clone())
    }
    fn shape(&mut self, id: &str) -> Value {
        self.cx.update(|_, cx| {
            let doc = self.v.read(cx).doc().unwrap();
            let shapes = doc["features"][0]["entities"].as_array().unwrap();
            shapes.iter().find(|e| e["id"] == id).cloned().unwrap_or_default()
        })
    }
    fn text(&mut self, key: &str) -> String {
        self.cx.update(|_, cx| self.s.read(cx).fields[key].input.read(cx).value().to_string())
    }
    fn undo(&mut self) {
        self.cx.update(|_, cx| self.v.update(cx, |v, cx| v.undo(cx)));
        self.redraw();
    }
}

#[gpui::test]
fn a_shape_row_selects_in_the_view_and_shows_what_the_view_selects(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, rectangle(), json!([])) else { return };
    assert!(r.cx.debug_bounds("shape-row:r1").is_none(), "the shapes start folded");
    r.press("palette-shapes");
    r.press("shape-row:c1");
    assert_eq!(r.selected(), ["c1"]);
    r.click("shape-row:r1", Modifiers::shift());
    assert_eq!(r.selected(), ["c1", "r1"]);
    r.press("shape-row:r1");
    assert_eq!(r.selected(), ["r1"]);
    r.press("shape-del:c1");
    assert!(r.shape("c1").is_null());
    assert_eq!(r.selected(), ["r1"]);
    r.undo();
    assert_eq!(r.shape("c1")["radius"], 5);
}

#[gpui::test]
fn a_size_typed_in_its_row_is_one_undo_step_and_a_wrong_one_says_why(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, rectangle(), json!([])) else { return };
    r.typed("dim-box-r1.width", "banana + 2");
    r.cx.simulate_keystrokes("enter");
    r.redraw();
    assert!(r.cx.debug_bounds("palette-dim-problem").is_some());
    assert_eq!(r.shape("r1")["width"], 30);
    r.typed("dim-box-r1.width", "42.50");
    r.cx.simulate_keystrokes("enter");
    r.redraw();
    assert!(r.cx.debug_bounds("palette-dim-problem").is_none());
    assert_eq!(r.text("dim:r1.width"), "42.5");
    let wide = r.cx.update(|_, cx| r.v.read(cx).sketch_editor().unwrap().dim_rows()[0].dim.value);
    assert!((wide - 42.5).abs() < 1e-6);
    r.undo();
    assert_eq!((r.shape("r1")["width"].as_f64(), r.text("dim:r1.width").as_str()), (Some(30.), "30"));
}

#[gpui::test]
fn a_click_elsewhere_keeps_the_typed_size_and_escape_drops_it(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, rectangle(), json!([])) else { return };
    r.typed("dim-box-c1.diameter", "14");
    r.press("dim-name-r1.height");
    assert_eq!(r.shape("c1")["radius"].as_f64(), Some(7.));
    assert_eq!(r.selected(), ["r1"], "the press still does its own work");
    r.typed("dim-box-c1.diameter", "3");
    r.cx.simulate_keystrokes("escape");
    r.redraw();
    assert_eq!(r.shape("c1")["radius"].as_f64(), Some(7.));
    assert_eq!(r.text("dim:c1.diameter"), "14");
}

#[gpui::test]
fn tab_into_the_next_size_replaces_the_old_number(app: &mut TestAppContext) {
    let Some(mut r) = rig(app, rectangle(), json!([])) else { return };
    r.typed("dim-box-r1.width", "42");
    r.cx.simulate_keystrokes("tab 7 5 enter");
    r.redraw();
    let r1 = r.shape("r1");
    assert_eq!((r1["width"].as_f64(), r1["height"].as_f64()), (Some(42.), Some(75.)));
}

#[gpui::test]
fn a_dimension_turns_into_a_measured_one_and_back_or_goes(app: &mut TestAppContext) {
    let lines = json!([
        {"id": "a", "type": "line", "x1": 0, "y1": 0, "x2": 30, "y2": 0},
        {"id": "b", "type": "line", "x1": 0, "y1": 20, "x2": 30, "y2": 20}
    ]);
    let gap = json!([{"type": "p2pDistance", "id": "d1", "e1": "a", "p1": 0, "e2": "b", "p2": 0, "value": 20}]);
    let Some(mut r) = rig(app, lines, gap) else { return };
    let held = |r: &mut Rig| {
        r.cx.update(|_, cx| r.v.read(cx).doc().unwrap()["features"][0]["constraints"].as_array().cloned())
            .unwrap_or_default()
    };
    r.press("dim-driven:constraints.d1.value");
    assert_eq!(held(&mut r)[0]["driven"], true);
    assert!(!r.cx.update(|_, cx| r.s.read(cx).fields.contains_key("dim:constraints.d1.value")));
    r.press("dim-driven:constraints.d1.value");
    assert!(held(&mut r)[0]["driven"].is_null());
    r.press("dim-del:constraints.d1.value");
    assert!(held(&mut r).is_empty());
}

#[gpui::test]
fn two_thousand_shapes_draw_only_the_rows_in_view(app: &mut TestAppContext) {
    let shapes: Vec<Value> = (0..2000)
        .map(|i| match i % 2 {
            0 => json!({"id": format!("l{i}"), "type": "line", "x1": i * 40, "y1": 0, "x2": i * 40 + 30, "y2": 9}),
            _ => json!({"id": format!("c{i}"), "type": "circle", "x": i * 40, "y": 0, "radius": 5}),
        })
        .collect();
    let Some(mut r) = rig(app, json!(shapes), json!([])) else { return };
    r.press("palette-shapes");
    assert!(r.cx.debug_bounds("shape-row:l0").is_some());
    assert!(r.cx.debug_bounds("shape-row:l40").is_none());
    assert!(r.cx.update(|_, cx| r.s.read(cx).fields.keys().filter(|k| super::is_dim(k)).count()) < 30);
    r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.pick_sketch_shape("l1500", false, cx)));
    r.redraw();
    assert!(r.cx.debug_bounds("shape-row:l1500").is_some(), "the list goes to what the view selects");
}

#[gpui::test]
fn the_wheel_moves_the_list_first_and_the_card_once_the_list_is_at_its_end(app: &mut TestAppContext) {
    let lines: Vec<Value> = (0..12)
        .map(|i| json!({"id": format!("l{i}"), "type": "line", "x1": 0, "y1": i * 9, "x2": 30, "y2": i * 9 + 2}))
        .collect();
    let Some(mut r) = rig(app, json!(lines), json!([])) else { return };
    r.cx.simulate_resize(gpui::size(px(1600.), px(700.)));
    r.press("palette-shapes");
    let head = |r: &mut Rig| r.cx.debug_bounds("palette-shapes").unwrap().origin.y;
    let (began, over) =
        (head(&mut r), r.cx.debug_bounds("palette-shapes").unwrap().center() + gpui::point(px(0.), px(40.)));
    let wheel = |r: &mut Rig| {
        let delta = gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-90.)));
        r.cx.simulate_event(gpui::ScrollEvent { position: over, delta, ..Default::default() });
        r.redraw();
    };
    wheel(&mut r);
    assert_eq!(head(&mut r), began);
    assert!(r.cx.debug_bounds("shape-row:l0").is_none_or(|b| b.origin.y < began));
    wheel(&mut r);
    wheel(&mut r);
    assert!(head(&mut r) < began);
}
