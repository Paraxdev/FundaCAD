use gpui::{px, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::super::test_app::{open_shell, wait};
use super::super::Shell;
use crate::viewport::Viewport;

struct Rig<'a> {
    v: Entity<Viewport>,
    s: Entity<Shell>,
    cx: &'a mut VisualTestContext,
}

fn features() -> Value {
    json!([
        {"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0},
        {"id": "f2", "type": "fillet", "radius": 2.0,
         "edges": [{"kind": "edge", "by": "nearest", "point": [15.0, 9.0, 0.0], "body": "body1"}]},
        {"id": "f3", "type": "fillet", "radius": 1.5,
         "edges": [{"kind": "edge", "by": "nearest", "point": [-15.0, -9.0, 0.0], "body": "body1"}]},
        {"id": "f4", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0,
         "rx": 10.0, "ry": 20.0, "rz": 35.0},
        {"id": "s5", "type": "sketch", "plane": "XY",
         "entities": [{"type": "rectangle", "id": "r1", "x": 41.0, "y": -23.0, "width": 10.0, "height": 6.0}]}
    ])
}

fn rig(app: &mut TestAppContext) -> Option<Rig<'_>> {
    let (_files, v, s, cx) = open_shell(app, None)?;
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), features());
    doc.insert("bodyIds".into(), json!({"f1:0": "body1"}));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let mut r = Rig { v, s, cx };
    r.settle();
    Some(r)
}

impl Rig<'_> {
    fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    fn settle(&mut self) {
        let v = self.v.clone();
        wait("the model", self.cx, |cx| {
            let v = v.read(cx);
            v.shows_model() && !v.bodies().is_empty()
        });
        self.redraw();
    }
    /// The `count`th press of a run on `selector`, as Windows reports a double click.
    fn press(&mut self, selector: &'static str, count: usize) {
        let at = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
        let button = MouseButton::Left;
        let modifiers = Modifiers::none();
        self.cx.simulate_mouse_move(at, None, modifiers);
        self.cx.simulate_event(MouseDownEvent {
            position: at,
            button,
            modifiers,
            click_count: count,
            first_mouse: false,
        });
        self.cx.simulate_event(MouseUpEvent { position: at, button, modifiers, click_count: count });
        self.redraw();
    }
    fn double_click(&mut self, selector: &'static str) {
        self.press(selector, 1);
        self.press(selector, 2);
    }
    /// A single click, then the double click time passing.
    fn click_and_wait(&mut self, selector: &'static str) {
        self.press(selector, 1);
        self.cx.executor().advance_clock(std::time::Duration::from_secs(6));
        self.redraw();
    }
    fn editing(&mut self) -> Option<String> {
        self.cx.update(|_, cx| self.v.read(cx).editing_step().map(str::to_owned))
    }
    fn rows(&mut self) -> Vec<String> {
        self.cx.update(|_, cx| self.s.read(cx).timeline.rows.keys.clone())
    }
    fn radius(&mut self, id: &str) -> f64 {
        self.cx.update(|_, cx| {
            let doc = self.v.read(cx).doc().unwrap();
            crate::tools::feature(doc, id).unwrap()["radius"].as_f64().unwrap()
        })
    }
    fn status(&mut self) -> String {
        self.cx.update(|_, cx| self.v.read(cx).prompt().unwrap_or_default())
    }
    fn open(&mut self, selector: &'static str, id: &str) {
        self.double_click(selector);
        assert_eq!((self.editing().as_deref(), self.rows()), (Some(id), vec![id.to_owned()]), "{id} opens");
    }
}

#[gpui::test]
fn a_double_click_opens_any_step_with_nothing_open(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open("step-f2", "f2");
    r.click_and_wait("step-f2");
    assert_eq!((r.editing(), r.rows()), (None, vec![]), "a click on the edited row closes it");
    r.open("step-s5", "s5");
}

#[gpui::test]
fn a_double_click_ends_an_open_fillet_as_enter_and_opens_the_other_step(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open("step-f3", "f3");
    r.open("step-f2", "f2");
    assert_eq!((r.radius("f2"), r.radius("f3")), (2.0, 1.5), "an untouched edit writes nothing");

    r.cx.simulate_keystrokes("3");
    r.redraw();
    // The typed radius waits on the engine, then commits and the other step opens.
    r.double_click("step-f3");
    let v = r.v.clone();
    wait("f3 to open", r.cx, |cx| v.read(cx).editing_step() == Some("f3"));
    r.redraw();
    assert_eq!((r.rows(), r.radius("f2"), r.radius("f3")), (vec!["f3".to_string()], 3.0, 1.5));

    r.open("step-s5", "s5");
}

/// The sketch palette takes History's place while a sketch is open, as in FundaCAD 1, so no row is there to click.
#[gpui::test]
fn an_open_sketch_has_no_history_and_the_rows_answer_once_it_is_done(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open("step-s5", "s5");
    assert!(r.cx.debug_bounds("step-f2").is_none());
    let v = r.v.clone();
    r.cx.update(|_, cx| v.update(cx, |v, cx| v.finish_sketch(cx)));
    r.settle();
    r.open("step-f2", "f2");
}

#[gpui::test]
fn a_fillet_whose_value_enter_refuses_stays_open_and_says_why(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open("step-f3", "f3");
    r.cx.simulate_keystrokes("2 +");
    r.redraw();
    r.double_click("step-f2");
    assert_eq!((r.editing().as_deref(), r.rows()), (Some("f3"), vec!["f3".to_string()]));
    let said = r.status();
    assert!(said.ends_with(&crate::i18n::t("field.problem.notMeasurement")), "{said}");
    r.cx.simulate_keystrokes("backspace backspace");
    r.redraw();
    r.open("step-f2", "f2");
    r.settle();
    assert_eq!(r.radius("f3"), 1.5);
}

#[gpui::test]
fn a_click_on_the_edited_row_closes_it_once_its_typed_value_is_answered(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open("step-f3", "f3");
    r.cx.simulate_keystrokes("2");
    r.redraw();
    // The first click moves the keys off the box, the value typed stays with the edit.
    r.click_and_wait("step-f3");
    let v = r.v.clone();
    wait("the edit to end", r.cx, |cx| v.read(cx).editing_step().is_none());
    r.redraw();
    assert_eq!((r.rows(), r.radius("f3")), (vec![], 2.0));
}

#[gpui::test]
fn a_condition_is_typed_in_the_row_and_a_wrong_one_stays_there(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let condition = |r: &mut Rig| {
        r.cx.update(|_, cx| {
            let doc = r.v.read(cx).doc().unwrap();
            crate::tools::feature(doc, "f2").unwrap().get("activeWhen").cloned()
        })
    };
    let act = |r: &mut Rig, entry: &'static str| {
        r.cx.update(|_, cx| r.s.update(cx, |s, cx| s.open_menu("f2", gpui::point(px(900.), px(200.)), cx)));
        r.redraw();
        r.press(entry, 1);
    };
    act(&mut r, "history-menu:Add condition");
    r.cx.simulate_keystrokes("n o p e enter");
    r.redraw();
    assert_eq!(condition(&mut r), None);
    assert_eq!(r.status(), crate::i18n::t("field.problem.notMeasurement"));
    r.cx.simulate_keystrokes("ctrl-a 0 enter");
    r.settle();
    assert_eq!(condition(&mut r), Some(json!(0)));
    act(&mut r, "history-menu:Edit condition");
    r.cx.simulate_keystrokes("ctrl-a 1 enter");
    r.settle();
    assert_eq!(condition(&mut r), Some(json!(1)));
    act(&mut r, "history-menu:Remove condition");
    assert_eq!(condition(&mut r), None);
}

#[gpui::test]
fn folders_keep_their_steps_editable_and_search_reveals_matches(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.press("history-group", 1);
    r.cx.simulate_keystrokes("r i m");
    r.redraw();
    r.press("step-f2", 1);
    r.press("step-f3", 1);
    r.press("history-group-save", 1);
    r.redraw();
    assert!(r.cx.debug_bounds("history-folder-f2").is_some());
    r.press("history-folder-f2", 1);
    assert!(r.cx.debug_bounds("step-f2").is_none());
    assert!(r.cx.debug_bounds("step-f3").is_none());
    assert!(r.cx.debug_bounds("step-f4").is_some());
    r.press("history-search", 1);
    r.cx.simulate_keystrokes("r i m");
    r.redraw();
    assert!(r.cx.debug_bounds("step-f2").is_some());
    assert!(r.cx.debug_bounds("step-f3").is_some());
    assert!(r.cx.debug_bounds("step-f4").is_none());
    r.cx.simulate_keystrokes("z");
    r.redraw();
    assert!(r.cx.debug_bounds("history-no-results").is_some());
    r.press("history-tools-close", 1);
    assert!(r.cx.debug_bounds("step-f2").is_none());
    r.press("history-folder-f2", 1);
    r.press("history-ungroup-1", 1);
    assert!(r.cx.debug_bounds("history-folder-f2").is_none());
    r.open("step-f3", "f3");
}

#[gpui::test]
fn a_step_takes_the_icon_an_updated_plugin_brings(cx: &mut TestAppContext) {
    const TY: &str = "historyicontest";
    let dir = std::env::temp_dir().join(format!("funda-history-icon-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("ui")).unwrap();
    let bring = |icon: &str| {
        let json =
            format!(r#"{{"type": "column", "id": "n", "label": "n", "form": {{"glyph": "{icon}"}}, "children": []}}"#);
        std::fs::write(dir.join(format!("ui/{TY}.json")), json).unwrap();
        crate::plugins::forms::register(crate::plugins::forms::read(&dir, &[TY.to_owned()], "en").remove(0).unwrap());
    };
    let Some(mut r) = rig(cx) else { return };
    bring("toolbox/teardrop");
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), json!([{"id": "f1", "type": TY}]));
    r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    r.redraw();
    let glyph = |r: &mut Rig| r.cx.update(|_, cx| r.s.read(cx).doc.features[0].glyph);
    assert_eq!(glyph(&mut r), "toolbox/teardrop");
    bring("gears/gear");
    r.cx.update(|_, cx| r.v.update(cx, |_, cx| cx.notify()));
    r.redraw();
    assert_eq!(glyph(&mut r), "gears/gear");
    let _ = std::fs::remove_dir_all(dir);
}

#[gpui::test]
fn a_linked_import_is_updated_or_unlinked_from_its_row_in_one_step_each(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let dir = std::env::temp_dir().join(format!("funda-link-menu-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("lid.funda");
    let mut lid = crate::files::new_document();
    lid.insert("features".into(), json!([{"id": "f1", "type": "box", "length": 4.0, "width": 5.0, "height": 6.0}]));
    std::fs::write(&path, Value::Object(lid).to_string()).unwrap();
    let fundacad_client::transfer::insert::LinkStat::Found(is) =
        fundacad_client::transfer::insert::stat_file(&path.to_string_lossy())
    else {
        panic!("the file was just written")
    };
    // Not stale, or opening the document asks about it.
    let file = json!({"path": path.to_string_lossy(), "size": is.size, "mtime": is.mtime_ms});
    let step = json!({"id": "f9", "type": "import", "format": "brep", "link": file});
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), json!([features()[0], step]));
    r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    r.settle();

    let v = r.v.clone();
    let link = |cx: &gpui::App, key: &str| {
        let f = crate::tools::feature(v.read(cx).doc().unwrap(), "f9").unwrap();
        f.get("link").and_then(|l| l.get(key)).cloned()
    };
    let act = |r: &mut Rig, entry: &'static str| {
        r.cx.update(|_, cx| r.s.update(cx, |s, cx| s.open_menu("f9", gpui::point(px(900.), px(200.)), cx)));
        r.redraw();
        r.press(entry, 1);
    };
    let undo = |r: &mut Rig| r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.undo(cx)));
    act(&mut r, "history-menu:Update from linked file");
    wait("the linked file", r.cx, |cx| link(cx, "stamp").is_some());
    r.redraw();
    undo(&mut r);
    r.cx.update(|_, cx| assert!(link(cx, "path").is_some() && link(cx, "stamp").is_none()));

    act(&mut r, "history-menu:Unlink");
    r.cx.update(|_, cx| assert_eq!(link(cx, "path"), None));
    undo(&mut r);
    r.cx.update(|_, cx| assert!(link(cx, "path").is_some() && !v.read(cx).can_undo()));

    // A step of the source failed: the whole body stays unless the user says otherwise.
    let mut lid = crate::files::new_document();
    let gone = json!({"id": "f2", "type": "extrude", "sketch": "f7", "distance": 3.0, "operation": "new"});
    lid.insert(
        "features".into(),
        json!([{"id": "f1", "type": "box", "length": 4.0, "width": 5.0, "height": 6.0}, gone]),
    );
    std::fs::write(&path, Value::Object(lid).to_string()).unwrap();
    for (choice, replaced) in [("escape", false), ("right enter", true)] {
        act(&mut r, "history-menu:Update from linked file");
        wait("the question", r.cx, |cx| crate::overlay::asking(cx).is_some());
        r.cx.update(|_, cx| assert!(link(cx, "stamp").is_none(), "nothing is replaced before the answer"));
        r.redraw();
        r.cx.simulate_keystrokes(choice);
        wait("the answer", r.cx, |cx| crate::overlay::asking(cx).is_none());
        r.cx.update(|_, cx| assert_eq!(link(cx, "stamp").is_some(), replaced, "after {choice}"));
    }
    undo(&mut r);

    std::fs::remove_dir_all(&dir).unwrap();
    act(&mut r, "history-menu:Update from linked file");
    let said = |cx: &gpui::App| crate::overlay::notice(cx).is_some_and(|n| n.0.contains("lid.funda"));
    wait("the reason", r.cx, said);
    r.cx.update(|_, cx| assert!(link(cx, "path").is_some() && !v.read(cx).can_undo()));
}
