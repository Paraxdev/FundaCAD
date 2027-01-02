use gpui::{px, Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::super::test_app::open_shell;
use super::super::Shell;
use super::question;
use crate::timeline::fixture::{doc, strings};
use crate::viewport::Viewport;

#[test]
fn the_question_names_the_whole_chain_and_only_when_there_is_one() {
    let d = doc();
    let ask = |ids: &[&str]| question(&d, &strings(ids));
    assert_eq!(
        ask(&["base"]).as_deref(),
        Some("Delete Outline?\nThese 3 later steps can then fail: Extrude 1, Extrude 2 and Fillet 1")
    );
    assert_eq!(
        ask(&["base", "pad", "bore"]).as_deref(),
        Some("Delete these 3 steps?\nThis later step can then fail: Fillet 1")
    );
    assert_eq!(ask(&["base", "pad", "bore", "round"]), None);
    assert_eq!(ask(&["lid"]), None);
}

#[test]
fn a_long_list_is_cut_short() {
    let mut features = vec![json!({"id": "s", "type": "sketch", "name": "S", "plane": "XY"})];
    features.extend(
        (1..=11).map(|i| json!({"id": format!("e{i}"), "type": "extrude", "name": format!("E{i}"), "sketch": "s"})),
    );
    let d = json!({"features": features}).as_object().unwrap().clone();
    let ask = question(&d, &strings(&["s"])).unwrap();
    assert!(ask.ends_with("These 11 later steps can then fail: E1, E2, E3, E4, E5, E6, E7 and 4 more"), "{ask}");
}

struct Rig<'a> {
    s: Entity<Shell>,
    v: Entity<Viewport>,
    cx: &'a mut VisualTestContext,
}

impl Rig<'_> {
    fn ids(&mut self) -> Vec<String> {
        self.cx.update(|_, cx| crate::timeline::ids(self.v.read(cx).doc().unwrap()))
    }
    fn delete(&mut self, id: &str) -> bool {
        let targets = strings(&[id]);
        self.cx.update(|w, cx| self.s.update(cx, |s, cx| s.ask_delete_rows(targets, w, cx)));
        self.redraw();
        self.cx.debug_bounds("confirm-card").is_some()
    }
    fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    fn press(&mut self, selector: &'static str) {
        let at = self.cx.debug_bounds(selector).expect("asked").center();
        self.cx.simulate_click(at, Default::default());
        self.redraw();
    }
}

fn features() -> Value {
    json!([
        {"id": "s1", "type": "sketch", "plane": "XY",
         "entities": [{"type": "rectangle", "id": "r1", "x": 41.0, "y": -23.0, "width": 10.0, "height": 6.0}]},
        {"id": "e1", "type": "extrude", "sketch": "s1", "distance": 7.0, "operation": "new"},
        {"id": "b1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0}
    ])
}

#[gpui::test]
fn a_used_step_goes_only_after_a_yes_and_comes_back_with_one_undo(app: &mut TestAppContext) {
    let Some((_files, v, s, cx)) = open_shell(app, None) else { return };
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), features());
    doc.insert("bodyIds".into(), json!({"e1:0": "body1", "b1:0": "body2"}));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let mut r = Rig { s, v, cx };
    r.redraw();
    let all = strings(&["s1", "e1", "b1"]);

    assert!(r.delete("s1"));
    r.cx.simulate_keystrokes("enter");
    r.redraw();
    assert_eq!(r.ids(), all, "Enter is Cancel");
    assert!(r.delete("s1"));
    r.press("confirm-choice-1");
    assert_eq!(r.ids(), all);

    assert!(r.delete("s1"));
    r.press("confirm-choice-0");
    assert_eq!(r.ids(), strings(&["e1", "b1"]));
    r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.undo(cx)));
    r.redraw();
    assert_eq!(r.ids(), all);

    assert!(!r.delete("b1"), "nothing needs the box");
    assert_eq!(r.ids(), strings(&["s1", "e1"]));
}

#[gpui::test]
fn the_menu_that_counts_bodies_leaves_a_picked_prop_and_the_delete_key_takes_both(app: &mut TestAppContext) {
    let Some((_files, v, s, cx)) = open_shell(app, None) else { return };
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), features());
    doc.insert("bodyIds".into(), json!({"e1:0": "body1", "b1:0": "body2"}));
    let prop = json!({"id": "prop-1", "kind": "box", "position": [1, 2, 3], "size": [4, 5, 6]});
    doc.insert("renderProps".into(), json!([prop]));
    doc.insert("bodyMaterial".into(), json!({"prop-1": "m-a"}));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let mut r = Rig { s, v, cx };
    r.redraw();
    let left = |r: &mut Rig| {
        r.cx.update(|_, cx| {
            let d = r.v.read(cx).doc().unwrap();
            let props = d.get("renderProps").and_then(Value::as_array).map_or(0, Vec::len);
            (crate::timeline::ids(d).len(), props, d.get("bodyMaterial").cloned().unwrap_or_default())
        })
    };
    let before = left(&mut r);
    let keys = strings(&["b:body2", "pr:prop-1"]);

    let menu = keys.clone();
    r.cx.update(|w, cx| r.s.update(cx, |s, cx| s.ask_delete_items(menu, w, cx)));
    r.redraw();
    assert_eq!(left(&mut r), (before.0 + 1, 1, before.2.clone()), "a Remove Body step and nothing else");
    r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.undo(cx)));
    r.redraw();
    assert_eq!(left(&mut r), before);

    r.cx.update(|w, cx| {
        r.s.update(cx, |s, cx| {
            s.items.selection.keys = keys;
            w.focus(&s.items.focus, cx);
            assert!(s.delete_items_picked(w, cx));
        })
    });
    r.redraw();
    let after = left(&mut r);
    assert_eq!((after.0, after.1), (before.0 + 1, 0));
}
