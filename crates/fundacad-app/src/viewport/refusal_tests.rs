use fundacad_core::body_ids::same_but_map;
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{plain, stop_cause, MISSES, REASONS};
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
    let changing = "Fillet failed on Body 1: G3 needs faces that keep one shape along a curved edge. This edge's faces change along it, use G1 here.";
    assert_eq!(plain(changing), tr!("tool.fillet.continuityBlocked", level = "G3"));
    for level in ["G2", "G3"] {
        let message =
            format!("Fillet failed on Body 1: {level} cannot maintain continuity along this edge. Use G1 here.");
        assert_eq!(plain(&message), tr!("tool.fillet.continuityBlocked", level = level));
    }
    let blend = "Fillet failed on Body 1: at 12mm the fillet does not fit the edge through (1, 2, 3), it would run into the fillet on the neighboring edge. It fits up to 4.5mm, so try that or a smaller value.";
    assert_eq!(plain(blend), "Radius too large for the faces around this edge, it fits up to 4.5 mm");
    let away = "Pipe: a wall of 3 mm leaves no hole in a pipe 5 mm wide, it has to be thinner than 2.5 mm.";
    assert_eq!(plain(away), "The wall leaves no hole, it must be thinner than 2.5 mm");
    crate::i18n::speak("de");
    let large = "the document is too large to send to the engine: 129 MB, the limit is 128 MB";
    assert_eq!(plain(large), t("engine.tooLargeRefused"));
    let smooth = "can't chamfer here, 2 of the 3 selected edges are already smooth. The faces meet tangentially.";
    assert_eq!(plain(smooth), tr!("tool.fillet.smooth", kind = "chamfer", n = 2));
    assert_eq!(plain(away), "Die Wand lässt kein Loch, sie muss dünner als 2,5 mm sein");
    assert!(plain(blend).contains("4,5 mm") && !plain(blend).contains("Radius too"), "{}", plain(blend));
}

#[test]
fn a_geometry_kernel_that_ended_says_why_in_the_readers_words() {
    crate::i18n::speak("de");
    for raw in [
        "exit code: 0xc0000005",
        "signal: 11 (SIGSEGV)",
        "it did not stop when asked",
        "it ended itself over a stalled job",
        "it stopped taking requests",
        "the geometry kernel stopped while working on this",
        "the geometry kernel crashed on this operation",
        "one operation stalled for over 30 s, the geometry kernel was restarted",
    ] {
        let said = if raw.contains("geometry kernel") { plain(raw) } else { stop_cause(raw) };
        assert_ne!(said, raw);
        assert!(!said.contains("kernel") && !said.contains("exit"), "{said}");
    }
    assert!(stop_cause("exit code: 0xc0000005").contains("0xc0000005"));
}

/// Whole sentences of the engine, so a generic line above the right one shows up here.
#[test]
fn the_rarer_refusals_come_out_in_german_too() {
    crate::i18n::speak("de");
    let apart = "mechanism: the joints cannot all be met, j2 stays less than 0.001 mm apart (body1 to body2)";
    let reach = "mechanism: the linkage cannot reach angle 90 deg on j1, it locks near 41.5 deg";
    let gives =
        "mechanism: the linkage cannot reach offset 90 mm on j1, it locks near 41.5 mm where j2 stays 3 mm apart";
    for (english, german) in [
        ("3D Curve: points 2 and 3 are at the same place, move or remove one of them.", tr!("tool.refused.curveSame", a = 2, b = 3)),
        ("3D Curve: a closed curve needs at least 3 points, it has 2.", tr!("tool.refused.curvePoints", n = 3)),
        ("Bridge Curve: the start strength must be more than 0 and at most 10, it is 12.", tr!("tool.refused.bridgeStrength", most = 10)),
        ("Bridge Curve: two curves meet at the first end, pick an end that is free.", t("tool.refused.bridgeMeets")),
        ("Intersection Curve: the two do not cross. Move one of them or pick another one.", t("tool.refused.crossMisses")),
        ("Hole: a position is past the edge of the curved face, where the hole would be a closed hollow. Move it onto the face.", t("tool.refused.holePast")),
        ("Pattern: countX times countY makes 90000 copies, at most 400 are possible, lower one of them", tr!("tool.refused.copiesMany", n = 400)),
        ("Pattern: Fillet 1 is a fillet, which cannot be patterned. Only a feature that cuts or joins material can be patterned. To repeat a whole body, pattern the body instead.", t("tool.refused.copiesKind")),
        ("Cut split Body 1 into 3 pieces", tr!("tool.refused.bodyPieces", n = 3)),
        ("the plane does not reach Body 2, move the plane to split there", t("tool.refused.splitSome")),
        ("Body 1 is not a closed solid, 4 of its edges bound only one face, so it has no inside", t("tool.refused.surface")),
        ("mechanism: joints[j1].a is on body4, which is missing or was consumed", t("tool.refused.bodyGone")),
        ("mechanism: the angle 20 deg on j1 is below its lowest value, 30.5 deg", "Der Antrieb liegt unter seinem kleinsten Wert, 30,5°".into()),
        ("mechanism: with no value set j1 rests at 0 mm, which is below its lowest value, 5 mm", "Der Antrieb liegt unter seinem kleinsten Wert, 5 mm".into()),
        (apart, tr!("tool.refused.mechApart", joint = "j2")),
        (reach, "Das Gestänge erreicht diesen Wert nicht, es sperrt bei etwa 41,5°".into()),
        (gives, "Das Gestänge erreicht diesen Wert nicht, es sperrt bei etwa 41,5 mm".into()),
        ("Fillet failed on Body 1: the blend came back with a hollow inside the body filled in, so it was refused. Try a smaller size.", "Radius zu groß für die Flächen an dieser Kante".into()),
        ("Fillet failed on Body 1: at 2mm the fillet comes out rippled where the selected edges run up into a seam whose faces turn tangent, and none of the smaller sizes tried, down to 0.5mm, did either. Leave out the edge that runs up into that seam.", tr!("tool.fillet.noEnd", kind = "fillet", n = 2)),
        ("Pattern: startOffset must be 0 or more (got -2)", t("tool.refused.notNegative")),
        ("Spur Gear: the backlash must be 0 or more", "Spur Gear: the backlash must be 0 or more".into()),
        ("Chamfer failed on Body 1: 2 of the edges could not be blended at this size", tr!("pick.blendNotAtSize", kind = "chamfer", n = 2)),
    ] {
        assert_eq!(plain(english), german, "{english}");
    }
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

/// Accepts the running shell at `thickness` and undoes it, before a build of either can answer.
fn accept_and_undo(v: &Entity<Viewport>, cx: &mut VisualTestContext, thickness: f64) {
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let typed = move |d: &mut Doc| {
                d["features"][1]["thickness"] = json!(thickness);
                Ok(())
            };
            v.edit_in_tool(typed, cx).unwrap();
            v.finish(true, cx);
            assert!(v.running().is_none() && v.can_undo());
            v.undo(cx);
        })
    });
    settled(v, cx);
}

#[gpui::test]
fn a_step_undone_before_its_build_answers_is_still_proved_on_redo(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let top = json!({"kind": "face", "by": "nearest", "point": [0.0, 0.0, 10.0], "body": "body1"});
    let step = json!({"id": "f2", "type": "shell", "thickness": 2.0, "faces": [top]});
    let redo = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| v.update(cx, |v, cx| v.redo(cx)));
        settled(&v, cx);
    };
    begun(&v, cx, &step);
    accept_and_undo(&v, cx, 40.0);
    assert!(same_but_map(&doc(&v, cx), &box_and(step.clone())));
    assert!(!open_tool(&v, cx), "the undo stays");
    redo(cx);
    assert_eq!(doc(&v, cx)["features"][1]["thickness"], json!(40.0));
    assert!(open_tool(&v, cx) && !can_undo(&v, cx), "the refused step went in");
    assert_eq!(refusal(&v, cx), Some(t("tool.refused.wallSolid")));

    begun(&v, cx, &step);
    accept_and_undo(&v, cx, 3.0);
    redo(cx);
    assert!(!open_tool(&v, cx) && can_undo(&v, cx));
    assert_eq!(doc(&v, cx)["features"][1]["thickness"], json!(3.0));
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

/// A rounded corner and a 3 mm chamfer along the top edge there, which a corner of 2 mm is too tight for.
fn corner_and_rim(radius: f64) -> Doc {
    let edge = |x: f64, z: f64| json!([{"kind": "edge", "by": "nearest", "point": [x, 12.0, z], "body": "body1"}]);
    let mut doc = box_and(json!({"id": "f2", "type": "fillet", "radius": radius, "edges": edge(15.0, 0.0)}));
    let rim = json!({"id": "f3", "type": "chamfer", "distance": 3.0, "edges": edge(14.0, 10.0)});
    doc["features"].as_array_mut().unwrap().push(rim);
    doc
}

fn load(v: &Entity<Viewport>, cx: &mut VisualTestContext, doc: Doc) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    settled(v, cx);
}

fn begin(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    let begun = cx.update(|_, cx| {
        v.update(cx, |v, cx| v.begin_tool("Step".into(), "Edit Step".into(), "f2".into(), Vec::new(), |_| Ok(()), cx))
    });
    assert_eq!(begun, Ok(()));
    settled(v, cx);
}

#[gpui::test]
fn a_value_that_breaks_a_later_step_is_refused_with_its_name(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    load(&v, cx, corner_and_rim(4.0));
    begin(&v, cx);
    assert_eq!(refusal(&v, cx), None);
    enter(&v, cx, "2");
    let why = refusal(&v, cx).expect("the chamfer no longer fits the corner");
    assert!(why.starts_with("Chamfer 1 fails with this value: "), "{why}");
    finish(&v, cx, true);
    assert!(open_tool(&v, cx), "OK keeps the tool open");
    assert!(!can_undo(&v, cx));
    enter(&v, cx, "5");
    assert!(!open_tool(&v, cx));
    assert_eq!(doc(&v, cx)["features"][1]["radius"], json!(5));
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    settled(&v, cx);
    assert_eq!(doc(&v, cx)["features"], corner_and_rim(4.0)["features"], "one step back");
}

#[gpui::test]
fn a_later_step_that_failed_before_does_not_hold_the_tool(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    load(&v, cx, corner_and_rim(2.0));
    begin(&v, cx);
    enter(&v, cx, "2.5");
    assert!(!open_tool(&v, cx));
    assert_eq!(doc(&v, cx)["features"][1]["radius"], json!(2.5));
}

#[gpui::test]
fn a_size_opened_from_history_goes_back_when_it_breaks_a_later_step(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    load(&v, cx, corner_and_rim(4.0));
    assert!(cx.update(|w, cx| v.update(cx, |v, cx| v.open_blend_step("f2", w, cx))));
    settled(&v, cx);
    cx.simulate_keystrokes("2 enter");
    settled(&v, cx);
    settled(&v, cx);
    let said = cx.update(|_, cx| v.read(cx).step_said()).unwrap_or_default();
    assert!(said.starts_with("Chamfer 1 fails with this value: "), "{said}");
    assert_eq!(doc(&v, cx)["features"], corner_and_rim(4.0)["features"]);
    assert!(!can_undo(&v, cx));
}

#[gpui::test]
fn a_value_written_in_history_names_the_later_step_it_breaks_until_the_next_edit(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    load(&v, cx, corner_and_rim(4.0));
    let write = |v: &Entity<Viewport>, cx: &mut VisualTestContext, r: f64| {
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                let failing = v.failing();
                let set = move |d: &mut Doc| {
                    d["features"][1]["radius"] = json!(r);
                    Ok(())
                };
                let revision = v.edit_step(None, None, set, cx).unwrap().unwrap();
                v.watch_value("f2".into(), revision, failing);
            })
        });
        settled(v, cx);
        cx.update(|_, cx| v.read(cx).value_refusal("f2"))
    };
    assert!(write(&v, cx, 2.0).is_some_and(|w| w.starts_with("Chamfer 1 fails with this value: ")));
    assert!(write(&v, cx, 1.5).is_some(), "the next value that breaks it says so too");
    assert_eq!(write(&v, cx, 5.0), None);
}

#[gpui::test]
fn a_step_broken_by_an_edit_beside_the_tool_does_not_hold_it(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let mut with = corner_and_rim(4.0);
    let post = json!({"id": "f4", "type": "cylinder", "radius": 2.0, "height": 50.0, "operation": "new"});
    with["features"].as_array_mut().unwrap().push(post);
    load(&v, cx, with);
    let beside = |v: &Entity<Viewport>, cx: &mut VisualTestContext, radius: i32| {
        let set = move |d: &mut Doc| {
            d["features"][3]["radius"] = json!(radius);
            Ok(())
        };
        cx.update(|_, cx| v.update(cx, |v, cx| v.edit_step(None, None, set, cx))).unwrap().unwrap();
        settled(v, cx);
        assert_eq!(cx.update(|_, cx| v.read(cx).failing()).unwrap().contains(&"f4".to_owned()), radius == 0);
    };
    begin(&v, cx);
    beside(&v, cx, 0);
    assert_eq!(refusal(&v, cx), None, "the tool did not break it");
    enter(&v, cx, "2");
    let why = refusal(&v, cx).expect("the tool's own value breaks the chamfer");
    assert!(why.starts_with("Chamfer 1 "), "{why}");
    beside(&v, cx, 3);
    assert!(refusal(&v, cx).is_some_and(|w| w.starts_with("Chamfer 1 ")), "another edit does not excuse it");
    beside(&v, cx, 0);
    enter(&v, cx, "5");
    assert!(!open_tool(&v, cx));
    assert_eq!(doc(&v, cx)["features"][1]["radius"], json!(5));
}
