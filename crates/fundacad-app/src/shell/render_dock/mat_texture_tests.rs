use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{frac_of, value_at};
use crate::shell::test_app;
use crate::viewport::placement::Row;
use crate::viewport::Viewport;

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn typed(name: &'static str, keys: &str, cx: &mut VisualTestContext) {
    click(name, cx);
    for k in keys.chars() {
        cx.simulate_keystrokes(&k.to_string());
    }
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

fn entry(vp: &Entity<Viewport>, cx: &VisualTestContext) -> Value {
    cx.read(|cx| vp.read(cx).doc().unwrap()["materials"][0].clone())
}

fn mapping(m: &Value) -> Value {
    let nodes = m["surfaceGraph"]["nodes"].as_array().unwrap();
    let found: Vec<&Value> = nodes.iter().filter(|n| n["type"] == "mapping").collect();
    assert_eq!(found.len(), 1, "one node holds all rows");
    found[0]["params"].clone()
}

#[test]
fn the_size_slider_runs_by_factors_about_the_made_size() {
    assert_eq!((value_at(Row::Size, 0.), value_at(Row::Size, 0.5), value_at(Row::Size, 1.)), (0.1, 1., 10.));
    for (row, v) in [(Row::Size, 2.5), (Row::Tilt, -35.), (Row::MoveX, 120.)] {
        assert!((value_at(row, frac_of(row, v)) - v).abs() < 1e-3, "{row:?}");
    }
}

#[gpui::test]
fn the_texture_rows_write_one_node_and_each_value_is_one_undo_step(app: &mut TestAppContext) {
    let Some((_files, vp, cx)) = test_app::open(app, None) else { return };
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(2400.)));
    let start = json!({ "id": "m-a", "name": "A", "color": "#336699", "surfaceGraph": { "output": "out", "nodes": [
        { "id": "out", "type": "output", "in": { "surface": "bsdf" }, "x": 268, "y": 0 },
        { "id": "bsdf", "type": "principled", "in": { "roughness": "noise" }, "x": 0, "y": 0 },
        { "id": "noise", "type": "noise", "x": -300, "y": 0 }
    ] } });
    let plain = json!({ "id": "m-b", "name": "B", "color": "#996633" });
    let mut doc = crate::files::new_document();
    doc.insert("materials".into(), json!([start.clone(), plain]));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    cx.update(|window, cx| crate::commands::run("materials", window, cx));
    cx.run_until_parked();
    click("rd-mat-m-b", cx);
    assert!(cx.debug_bounds("rd-sec-texture").is_none(), "no pattern, nothing to place");
    click("rd-mat-m-a", cx);
    click("rd-sec-texture", cx);
    typed("rd-val-tex-scaleX", "2.5", cx);
    let sized = entry(&vp, cx);
    assert_eq!(mapping(&sized), json!({ "scaleX": 2.5, "scaleY": 2.5, "scaleZ": 2.5 }));
    typed("rd-val-tex-turnZ", "90", cx);
    typed("rd-val-tex-moveX", "12", cx);
    let all = mapping(&entry(&vp, cx));
    assert_eq!((&all["turnZ"], &all["moveX"], &all["scaleX"]), (&json!(1.571), &json!(12), &json!(2.5)));
    let undo = if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" };
    for _ in 0..2 {
        cx.simulate_keystrokes(undo);
        cx.run_until_parked();
    }
    assert_eq!(entry(&vp, cx), sized);
    cx.simulate_keystrokes(undo);
    cx.run_until_parked();
    assert_eq!(entry(&vp, cx), start, "the first value and the node it needs are one step");
}
