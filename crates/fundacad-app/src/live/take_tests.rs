use gpui::TestAppContext;
use serde_json::{json, Value};

use super::{take, Live, Mode};
use crate::files::{new_document, write};
use crate::refimage::blob_path;
use crate::shell::test_app::{open, wait};

/// The document the window opened, with `width` as its one parameter.
fn proposal(id: &str, base: i64, width: f64) -> serde_json::Map<String, Value> {
    let mut doc = new_document();
    doc.insert("parameters".into(), json!({"width": width}));
    let p = json!({"id": id, "doc": "part", "baseRevision": base, "document": doc, "name": "an assistant"});
    p.as_object().cloned().unwrap()
}

#[gpui::test]
fn an_edit_made_on_an_older_document_is_refused_and_the_users_change_stays(app: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-take", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("part.funda");
    write(&path, &new_document(), None).unwrap();
    let Some((files, viewport, cx)) = open(app, Some(path)) else { return };
    wait("the document", cx, |cx| files.read(cx).path().is_some());
    cx.update(|_, cx| {
        cx.set_global(Live::default());
        let publish = |cx: &mut gpui::App| {
            let doc = viewport.read(cx).doc().unwrap().clone();
            cx.global_mut::<Live>().state.show("part", &doc, "part", true, None);
        };
        let width = |cx: &gpui::App| viewport.read(cx).doc().unwrap()["parameters"]["width"].as_f64();
        let take = |p, cx: &mut gpui::App| take(p, Mode::Edit, Some("part"), None, &viewport, cx);
        let refused = |id: &str, cx: &gpui::App| {
            let list = &cx.global::<Live>().state.refused;
            list.iter().any(|r| r["id"] == json!(id) && r["message"].as_str().unwrap().contains("doc_get"))
        };

        publish(cx);
        take(proposal("fresh", 1, 11.5), cx);
        assert_eq!(width(cx), Some(11.5));
        take(proposal("second", 1, 12.5), cx);
        assert_eq!(width(cx), Some(11.5), "two edits of the same document, and the later one undid the first");

        publish(cx);
        take(proposal("older", 1, 13.5), cx);
        let by_hand = |d: &mut fundacad_client::Doc| {
            d.insert("parameters".into(), json!({"width": -7.25}));
            Ok(())
        };
        viewport.update(cx, |v, cx| v.edit(by_hand, cx)).unwrap();
        take(proposal("unseen", 2, 14.5), cx);
        assert_eq!(width(cx), Some(-7.25), "the user's change went with an assistant's older copy");

        publish(cx);
        take(proposal("again", 3, 15.5), cx);
        assert_eq!(width(cx), Some(15.5));
        assert_eq!(cx.global::<Live>().state.applied, ["fresh", "again"]);
        for id in ["second", "older", "unseen"] {
            assert!(refused(id, cx), "{id} was not refused by name");
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
}

#[gpui::test]
fn geometry_an_assistant_imported_comes_along_or_the_edit_is_refused(app: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = open(app, None) else { return };
    let store = std::env::temp_dir().join(format!("fundacad-app-test-{}-live-store", std::process::id()));
    std::fs::create_dir_all(&store).unwrap();
    let hash = |bytes: &[u8]| fundacad_format::container::hash_bytes(bytes);
    let (held, lost) = (hash(b"a bracket"), hash(b"a lid"));
    std::fs::write(blob_path(&store, &held), b"a bracket").unwrap();
    cx.update(|_, cx| {
        cx.set_global(Live::default());
    });
    let mut propose = |id: &str, geom: &str| {
        let mut doc = new_document();
        doc.insert("features".into(), json!([{"id": id, "type": "import", "name": id, "geom": geom}]));
        cx.update(|_, cx| {
            let now = viewport.read(cx).doc().unwrap().clone();
            let state = &mut cx.global_mut::<Live>().state;
            state.show("d", &now, "d", true, None);
            let p = json!({"id": id, "doc": "d", "baseRevision": state.revision, "document": doc});
            let p = p.as_object().unwrap().clone();
            take(p, Mode::Edit, Some("d"), Some(&store), &viewport, cx);
            let state = &cx.global::<Live>().state;
            let v = viewport.read(cx);
            let there = blob_path(v.blob_dir().unwrap(), geom).is_file();
            (state.refused.last().cloned(), there, v.doc().unwrap()["features"][0]["id"].clone())
        })
    };
    assert_eq!(propose("bracket", &held), (None, true, json!("bracket")));
    let (refused, there, shown) = propose("lid", &lost);
    assert!(refused.is_some_and(|r| r["message"].as_str().unwrap().contains("lid")));
    assert_eq!((there, shown), (false, Value::from("bracket")), "nothing was applied");
    std::fs::remove_dir_all(&store).unwrap();
}

/// Such files exist, and the material's own node says that its picture is missing.
#[gpui::test]
fn a_document_whose_material_lost_its_picture_is_taken_as_it_is(app: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = open(app, None) else { return };
    let store = std::env::temp_dir().join(format!("fundacad-app-test-{}-live-looks", std::process::id()));
    std::fs::create_dir_all(&store).unwrap();
    let [held, lost] = [&b"some oak"[..], b"some ash"].map(fundacad_format::container::hash_bytes);
    std::fs::write(blob_path(&store, &held), b"some oak").unwrap();
    let material = |id: &str, image: &str| {
        let graph = json!({"nodes": [{"id": "n1", "type": "picture", "params": {"image": image}}]});
        json!({"id": id, "name": id, "surfaceGraph": graph})
    };
    let mut p = proposal("looks", 1, 21.5);
    p["document"]["materials"] = json!([material("m1", &held), material("m2", &lost)]);
    cx.update(|_, cx| {
        cx.set_global(Live::default());
        let doc = viewport.read(cx).doc().unwrap().clone();
        cx.global_mut::<Live>().state.show("part", &doc, "part", true, None);
        take(p, Mode::Edit, Some("part"), Some(&store), &viewport, cx);
        assert_eq!(cx.global::<Live>().state.refused, Vec::<Value>::new());
        let v = viewport.read(cx);
        assert_eq!(v.doc().unwrap()["parameters"]["width"], json!(21.5));
        assert!(blob_path(v.blob_dir().unwrap(), &held).is_file());
    });
    std::fs::remove_dir_all(&store).unwrap();
}

/// A proposal to put `doc` in the place of the open one, as `doc_open` sends it.
fn replacement(id: &str, base: i64, doc: serde_json::Map<String, Value>) -> serde_json::Map<String, Value> {
    let p = json!({"id": id, "doc": "part", "baseRevision": base, "document": doc, "name": "an assistant", "note": "doc_open", "replaces": true});
    p.as_object().cloned().unwrap()
}

#[gpui::test]
fn a_document_an_assistant_opens_numbers_its_bodies_by_its_own_map(app: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = open(app, None) else { return };
    let boxes = |ids: [&str; 2]| {
        let mut doc = new_document();
        let size = |id| json!({"id": id, "type": "box", "length": 11.0, "width": 7.0, "height": 3.5});
        doc.insert("features".into(), ids.into_iter().map(size).collect());
        doc
    };
    let ids = |cx: &gpui::App| viewport.read(cx).doc().unwrap()["bodyIds"].clone();
    cx.update(|_, cx| viewport.update(cx, |v, cx| v.open_doc(boxes(["f1", "f2"]), cx)).unwrap());
    wait("the numbers", cx, |cx| ids(cx) == json!({"f1:0": "body1", "f2:0": "body2"}));
    cx.update(|_, cx| {
        cx.set_global(Live::default());
        let doc = viewport.read(cx).doc().unwrap().clone();
        cx.global_mut::<Live>().state.show("part", &doc, "part", true, None);
        take(replacement("open", 1, boxes(["f2", "f1"])), Mode::Edit, Some("part"), None, &viewport, cx);
        assert_eq!(ids(cx), json!({}), "the closed document's numbers");
    });
    wait("its numbers", cx, |cx| ids(cx) == json!({"f2:0": "body1", "f1:0": "body2"}));
}

#[gpui::test]
fn undo_and_redo_publish_the_document_that_the_replacement_restored(app: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = open(app, None) else { return };
    cx.update(|_, cx| {
        cx.set_global(Live::default());
        let publish = |cx: &mut gpui::App| {
            let v = viewport.read(cx);
            let doc = v.doc().unwrap().clone();
            let id = v.replacement().map(str::to_owned);
            let state = &mut cx.global_mut::<Live>().state;
            state.show("part", &doc, "part", true, id.as_deref());
            let sent: Value = serde_json::from_str(&state.request().unwrap().full).unwrap();
            sent["status"]["replacement"].clone()
        };
        let open = |id, size, cx: &mut gpui::App| {
            let base = cx.global::<Live>().state.revision;
            let mut other = new_document();
            other.insert("parameters".into(), json!({"unused": size}));
            take(replacement(id, base, other), Mode::Edit, Some("part"), None, &viewport, cx);
        };
        assert_eq!(publish(cx), Value::Null);
        open("b", 12.5, cx);
        assert_eq!(publish(cx), "b");
        open("c", 17.5, cx);
        assert_eq!(publish(cx), "c");
        viewport.update(cx, |v, cx| v.undo(cx));
        assert_eq!(publish(cx), "b");
        viewport.update(cx, |v, cx| v.redo(cx));
        assert_eq!(publish(cx), "c");
        viewport.update(cx, |v, cx| {
            v.undo(cx);
            v.undo(cx);
        });
        assert_eq!(publish(cx), Value::Null);
    });
}

#[gpui::test]
fn no_other_document_comes_in_while_a_file_is_read_into_the_open_one(app: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = open(app, None) else { return };
    cx.update(|_, cx| {
        cx.set_global(Live::default());
        let publish = |cx: &mut gpui::App| {
            let doc = viewport.read(cx).doc().unwrap().clone();
            let state = &mut cx.global_mut::<Live>().state;
            state.show("part", &doc, "part", true, None);
            state.revision
        };
        let width = |cx: &gpui::App| viewport.read(cx).doc().unwrap()["parameters"]["width"].as_f64();
        let take = |p, cx: &mut gpui::App| take(p, Mode::Edit, Some("part"), None, &viewport, cx);
        let other = |width: f64| {
            let mut doc = new_document();
            doc.insert("parameters".into(), json!({"width": width}));
            doc
        };

        let reading = viewport.read(cx).arriving();
        let base = publish(cx);
        take(replacement("early", base, other(11.5)), cx);
        assert_eq!(width(cx), None);
        let why = cx.global::<Live>().state.refused[0]["message"].clone();
        assert!(why.as_str().unwrap().contains("still reading a file"), "{why}");
        take(proposal("edit", base, 12.5), cx);
        assert_eq!(width(cx), Some(12.5));

        drop(reading);
        let base = publish(cx);
        take(replacement("late", base, other(13.5)), cx);
        assert_eq!(width(cx), Some(13.5));
    });
}

#[gpui::test]
fn a_guide_command_in_flight_only_reaches_its_own_document(app: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = open(app, None) else { return };
    cx.update(|_, cx| {
        cx.set_global(Live::default());
        let show = |id: &str, cx: &mut gpui::App| {
            let doc = viewport.read(cx).doc().unwrap().clone();
            let live = cx.global_mut::<Live>();
            live.state.show(id, &doc, id, true, None);
            live.publish();
            live.shared.request.lock().unwrap().clone().unwrap()
        };
        let old = show("first", cx);
        viewport.update(cx, |v, cx| v.open_doc(new_document(), cx)).unwrap();
        let current = show("second", cx);
        let wait = json!({"kind": "wait", "seq": 1, "until": ["feature"]});
        old.guide.lock().unwrap().commands.push(wait.clone());
        super::guide(&viewport, cx);
        assert!(!crate::guide::on(cx), "the previous document started a wait here");

        current.guide.lock().unwrap().commands.push(wait);
        super::guide(&viewport, cx);
        assert!(crate::guide::on(cx));
    });
}

#[gpui::test]
fn an_edit_for_the_previous_body_numbers_cannot_cross_a_replacement(app: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = open(app, None) else { return };
    cx.update(|_, cx| {
        cx.set_global(Live::default());
        let publish = |cx: &mut gpui::App| {
            let v = viewport.read(cx);
            let doc = v.doc().unwrap().clone();
            let id = v.replacement().map(str::to_owned);
            let state = &mut cx.global_mut::<Live>().state;
            state.show("part", &doc, "part", true, id.as_deref());
            state.revision
        };
        let base = publish(cx);
        let mut other = viewport.read(cx).doc().unwrap().clone();
        other.insert("bodyIds".into(), json!({"f1:0": "body7"}));
        take(replacement("open", base, other), Mode::Edit, Some("part"), None, &viewport, cx);
        assert_eq!(viewport.read(cx).replacement(), Some("open"));
        take(proposal("queued", base, 12.5), Mode::Edit, Some("part"), None, &viewport, cx);
        assert_eq!(publish(cx), base + 1);
        take(proposal("late", base, 13.5), Mode::Edit, Some("part"), None, &viewport, cx);
        assert_eq!(cx.global::<Live>().state.applied, ["open"]);
        assert_eq!(viewport.read(cx).doc().unwrap()["bodyIds"], json!({"f1:0": "body7"}));
    });
}

fn versioned(name: &str, width: f64) -> fundacad_client::Doc {
    let mut doc = new_document();
    doc.insert("parameters".into(), json!({"width":width}));
    assert!(crate::home::versions::commit(&mut doc, name, 41).unwrap());
    doc
}

#[gpui::test]
fn live_replacement_keeps_each_files_versions_through_edits_undo_and_redo(app: &mut TestAppContext) {
    let Some((_, viewport, cx)) = open(app, None) else { return };
    cx.update(|_, cx| {
        cx.set_global(Live::default());
        let a = versioned("plate", 17.25);
        let b = versioned("cap", 11.5);
        viewport.update(cx, |v, cx| v.open_doc(a.clone(), cx)).unwrap();
        let publish = |cx: &mut gpui::App| {
            let v = viewport.read(cx);
            let doc = v.doc().unwrap().clone();
            let id = v.replacement().map(str::to_owned);
            let state = &mut cx.global_mut::<Live>().state;
            state.show("part", &doc, "part", true, id.as_deref());
            state.revision
        };
        let history = |cx: &gpui::App| viewport.read(cx).doc().unwrap().get("versions").cloned();
        take(replacement("open", publish(cx), b.clone()), Mode::Edit, Some("part"), None, &viewport, cx);
        assert_eq!(history(cx), b.get("versions").cloned());
        take(proposal("edit", publish(cx), 24.5), Mode::Edit, Some("part"), None, &viewport, cx);
        assert_eq!(history(cx), b.get("versions").cloned());
        take(replacement("new", publish(cx), new_document()), Mode::Edit, Some("part"), None, &viewport, cx);
        assert_eq!(history(cx), None);
        for expected in [&b, &b, &a] {
            viewport.update(cx, |v, cx| v.undo(cx));
            assert_eq!(history(cx), expected.get("versions").cloned());
        }
        for expected in [&b, &b, &new_document()] {
            viewport.update(cx, |v, cx| v.redo(cx));
            assert_eq!(history(cx), expected.get("versions").cloned());
        }
    });
}

#[gpui::test]
fn live_replacement_asks_for_a_name_and_never_saves_over_the_previous_file(app: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-live-save", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b) = (dir.join("plate.funda"), dir.join("cap.funda"));
    write(&a, &versioned("plate", 17.25), None).unwrap();
    let cap = versioned("cap", 11.5);
    write(&b, &cap, None).unwrap();
    let original = std::fs::read(&a).unwrap();
    let Some((files, viewport, cx)) = open(app, Some(a.clone())) else { return };
    wait("the plate", cx, |cx| files.read(cx).path() == Some(&a));
    let picks = crate::files::dialog::script_picks();
    cx.update(|_, cx| {
        cx.set_global(Live::default());
        let doc = viewport.read(cx).doc().unwrap().clone();
        cx.global_mut::<Live>().state.show("part", &doc, "part", true, None);
        take(replacement("open", 1, cap.clone()), Mode::Edit, Some("part"), None, &viewport, cx);
    });
    cx.run_until_parked();
    let save = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| crate::files::save(files.clone(), false, window, cx));
        cx.run_until_parked();
    };
    save(cx);
    assert!(std::fs::read(&a).unwrap() == original, "Save overwrote the plate");
    assert!(cx.update(|_, cx| files.read(cx).path().is_none()));
    picks.try_send(b.clone()).unwrap();
    cx.run_until_parked();
    assert!(cx.update(|_, cx| files.read(cx).path() == Some(&b)));
    let saved = std::fs::read(&b).unwrap();
    let text = fundacad_format::read_document(&b, &dir).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["versions"], cap["versions"]);
    cx.update(|_, cx| viewport.update(cx, |v, cx| v.undo(cx)));
    save(cx);
    assert_eq!(std::fs::read(&b).unwrap(), saved);
    drop(picks);
    cx.run_until_parked();
    std::fs::remove_dir_all(dir).unwrap();
}
