use gpui::TestAppContext;
use serde_json::{json, Value};

use super::{take, Live, Mode};
use crate::files::{new_document, write};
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
            cx.global_mut::<Live>().state.show("part", &doc, "part", true);
        };
        let width = |cx: &gpui::App| viewport.read(cx).doc().unwrap()["parameters"]["width"].as_f64();
        let take = |p, cx: &mut gpui::App| take(p, Mode::Edit, Some("part"), &viewport, cx);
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
