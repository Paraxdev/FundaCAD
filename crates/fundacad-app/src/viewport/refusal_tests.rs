use fundacad_core::body_ids::same_but_map;
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{plain, MISSES, REASONS};
use crate::i18n::{t, tr};
use crate::shell::test_app::{open, wait};
use crate::tools::Doc;
use crate::viewport::Viewport;

fn box_and(more: Value) -> Doc {
    let mut doc = crate::files::new_document();
    let body = json!({"id": "f1", "type": "box", "length": 30.0, "width": 24.0, "height": 20.0});
    doc.insert("features".into(), json!([body, more]));
    doc
}

fn settled(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    wait("the engine", cx, |cx| v.read(cx).shows_model() && !v.read(cx).building());
}

/// The tool on the second step of a box and `step`.
fn begun(v: &Entity<Viewport>, cx: &mut VisualTestContext, step: &Value) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(box_and(step.clone()), cx)).unwrap());
    settled(v, cx);
    let begun = cx.update(|_, cx| {
        v.update(cx, |v, cx| v.begin_tool("Step".into(), "Edit Step".into(), "f2".into(), Vec::new(), |_| Ok(()), cx))
    });
    assert_eq!(begun, Ok(()));
    settled(v, cx);
}

/// Types into the value box and presses Enter, which does not wait for the build.
fn enter(v: &Entity<Viewport>, cx: &mut VisualTestContext, value: &str) {
    let field = cx.debug_bounds("tool:f2:field:0").expect("the value box");
    cx.simulate_click(field.center(), Default::default());
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input(value);
    cx.simulate_keystrokes("enter");
    settled(v, cx);
}

fn finish(v: &Entity<Viewport>, cx: &mut VisualTestContext, ok: bool) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(ok, cx)));
    settled(v, cx);
}

fn refusal(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| v.read(cx).tool_refusal())
}

fn can_undo(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| v.read(cx).can_undo())
}

fn doc(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Doc {
    cx.update(|_, cx| v.read(cx).doc().unwrap().clone())
}

fn open_tool(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| v.read(cx).running().is_some())
}

#[test]
fn the_engines_sentences_come_out_in_the_readers_words() {
    for (part, key) in REASONS {
        assert_ne!(t(key), *key, "{part}");
    }
    assert_eq!(plain("Hole: every hole misses the body where its face now puts it, re-pick the face"), t(MISSES));
    let wall = "Shell failed with a wall of 12.5mm, this is usually thicker than it can be. [RuntimeError]";
    assert_eq!(plain(wall), "A wall of 12.5 mm does not fit inside this body, make it thinner");
    assert_eq!(plain("Fillet failed on f3: the faces do not meet"), "Fillet failed on f3: the faces do not meet");
    let blend = "Fillet failed on Body 1: at 12mm the fillet does not fit the edge through (1, 2, 3), it would run into the fillet on the neighboring edge. It fits up to 4.5mm, so try that or a smaller value.";
    assert_eq!(plain(blend), "Radius too large for the faces around this edge, it fits up to 4.5 mm");
    let away = "Pipe: a wall of 3 mm leaves no hole in a pipe 5 mm wide, it has to be thinner than 2.5 mm.";
    assert_eq!(plain(away), "The wall leaves no hole, it must be thinner than 2.5 mm");
    crate::i18n::speak("de");
    let smooth = "can't chamfer here, 2 of the 3 selected edges are already smooth. The faces meet tangentially.";
    assert_eq!(plain(smooth), tr!("tool.fillet.smooth", kind = "chamfer", n = 2));
    assert_eq!(plain(away), "Die Wand lässt kein Loch, sie muss dünner als 2,5 mm sein");
}

/// A sentence that lost its place in the table would show the wrong reason, so each one finds its own line.
#[test]
fn every_known_sentence_is_said_by_its_own_line() {
    for (shape, key) in REASONS {
        let mut sentence = shape.to_owned();
        while let Some((head, tail)) = sentence.split_once('{') {
            sentence = format!("{head}7{}", tail.split_once('}').unwrap().1);
        }
        let own = crate::i18n::sentences::said(&[(shape, key)], &sentence);
        assert_eq!(Some(plain(&sentence)), own, "{shape}");
    }
}

#[gpui::test]
fn an_ok_the_build_refuses_opens_its_tool_again_and_says_why(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let top = json!({"kind": "face", "by": "nearest", "point": [0.0, 0.0, 10.0], "body": "body1"});
    let side = json!({"kind": "face", "by": "nearest", "point": [15.0, 0.0, 0.0], "body": "body1"});
    let draft = json!({"id": "f2", "type": "draft", "angle": 5.0, "axis": "Z", "faces": [side]});
    let shell = json!({"id": "f2", "type": "shell", "thickness": 2.0, "faces": [top]});
    for (step, field, bad, why) in
        [(draft, "angle", 60, t("tool.refused.draftFolds")), (shell, "thickness", 40, t("tool.refused.wallSolid"))]
    {
        begun(&v, cx, &step);
        enter(&v, cx, &bad.to_string());
        assert_eq!(refusal(&v, cx), Some(why), "{field}");
        finish(&v, cx, true);
        assert!(open_tool(&v, cx), "{field}: another OK changes nothing");
        assert_eq!(doc(&v, cx)["features"][1][field], json!(bad), "its value stays");
        assert!(!can_undo(&v, cx), "no step is made");
        cx.simulate_input("7");
        finish(&v, cx, false);
        assert!(same_but_map(&doc(&v, cx), &box_and(step)), "{field}: Cancel leaves the document as it was");
    }
}

#[gpui::test]
fn a_refused_step_is_taken_once_its_value_builds(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let step = json!({"id": "f2", "type": "shell", "thickness": 2.0});
    begun(&v, cx, &step);
    enter(&v, cx, "40");
    assert!(open_tool(&v, cx));
    enter(&v, cx, "3");
    assert!(!open_tool(&v, cx));
    assert_eq!(doc(&v, cx)["features"][1]["thickness"], json!(3));
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    settled(&v, cx);
    assert!(same_but_map(&doc(&v, cx), &box_and(step)), "one step back");
    assert!(!can_undo(&v, cx));
}

#[gpui::test]
fn a_hole_beside_the_body_is_refused_while_it_previews(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let top = json!({"kind": "face", "by": "nearest", "point": [0.0, 0.0, 10.0], "body": "body1"});
    let hole = json!({"id": "f2", "type": "hole", "face": top, "points": [[4.0, 3.0, 10.0]], "holeType": "simple",
        "standard": "custom", "diameter": 5.0, "extent": "through"});
    begun(&v, cx, &hole);
    assert_eq!(refusal(&v, cx), None);
    let away = json!([[90.0, 3.0, 10.0]]);
    let to = away.clone();
    cx.update(|_, cx| v.update(cx, |v, cx| v.run_edit(|_, d| d["features"][1]["points"] = to, cx)));
    settled(&v, cx);
    assert_eq!(refusal(&v, cx), Some(t(MISSES)));
    finish(&v, cx, true);
    assert!(open_tool(&v, cx));
    assert_eq!(doc(&v, cx)["features"][1]["points"], away);
}

#[gpui::test]
fn a_step_broken_before_can_still_be_changed(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    begun(&v, cx, &json!({"id": "f2", "type": "shell", "thickness": 50.0}));
    assert!(refusal(&v, cx).is_some());
    enter(&v, cx, "40");
    assert!(!open_tool(&v, cx));
    assert_eq!(doc(&v, cx)["features"][1]["thickness"], json!(40));
}

#[test]
fn a_body_without_faces_is_told_with_its_way_out() {
    let empty = "The body came out with no faces, so there is nothing to show.";
    let far = format!("{empty} Move the sketch within 1 km of the origin.");
    crate::i18n::speak("de");
    assert_eq!(plain(empty), tr!("document.faceless", far = "no"));
    assert_eq!(plain(&far), tr!("document.faceless", far = "yes"));
    assert!(plain(&far).starts_with(&plain(empty)) && plain(empty) != empty);
    crate::i18n::speak("en");
    assert_eq!((plain(empty), plain(&far)), (empty.to_owned(), far));
}
