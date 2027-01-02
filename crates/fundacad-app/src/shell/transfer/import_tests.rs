use std::prelude::v1::test;

use gpui::TestAppContext;
use serde_json::json;

use crate::shell::regions::tests::with_bodies;

#[test]
fn an_import_leaves_the_id_of_a_deleted_step_that_a_parameter_still_names() {
    let mut app = TestAppContext::single();
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), json!([{"id": "f1", "type": "box", "length": 9.0, "width": 4.0, "height": 2.5}]));
    doc.insert(
        "paramDefs".into(),
        json!({"d1": {"expr": "3", "target": {"kind": "feature", "feature": "f3", "field": "distance"}}}),
    );
    let Some((v, shell, cx)) = with_bodies(&mut app, doc, vec![]) else { return };
    let reply = json!({"sketches": [{"name": "a", "entities": []}, {"name": "b", "entities": []}]});
    let ids = cx.update(|_, cx| {
        shell.update(cx, |s, cx| s.add_imported(reply.as_object().unwrap(), "dxf", "C:/a.dxf", cx)).unwrap();
        let doc = v.read(cx).doc().unwrap();
        crate::tools::features(doc).iter().map(|f| f["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    });
    assert_eq!(ids.len(), 3);
    assert!(!ids.contains(&"f3".to_owned()), "{ids:?}");
}

fn one_sketch(path: &str) -> super::import::Read {
    let reply = json!({"sketches": [{"name": "a", "entities": []}]});
    super::import::Read { reply: reply.as_object().unwrap().clone(), format: "dxf", path: path.into() }
}

#[test]
fn a_cancelled_import_leaves_an_edit_made_between_two_of_its_files() {
    use super::logic::{import_cancel, ImportCancel};
    for between in [false, true] {
        let mut app = TestAppContext::single();
        let Some((v, shell, cx)) = with_bodies(&mut app, crate::files::new_document(), vec![]) else { return };
        let cancel = cx.update(|_, cx| {
            let mut landed = super::import::Landed::default();
            shell.update(cx, |s, cx| s.land(&one_sketch("C:/a.dxf"), &mut landed, cx));
            if between {
                let named = |d: &mut fundacad_client::Doc| {
                    d.insert("note".into(), json!("mine"));
                    Ok(())
                };
                v.update(cx, |v, cx| v.edit(named, cx)).unwrap();
            }
            shell.update(cx, |s, cx| s.land(&one_sketch("C:/b.dxf"), &mut landed, cx));
            import_cancel(landed.added, landed.changes_after, v.read(cx).own_changes())
        });
        assert_eq!(cancel, if between { ImportCancel::RebuildOnly } else { ImportCancel::Undo(2) });
    }
}

#[test]
fn imported_colors_come_on_with_the_import_and_go_with_it() {
    use crate::shell::test_app::{open_shell, wait};
    use crate::viewport::import_colors::Source;
    use crate::viewport::material::{ASSIGN_KEY, FACE_KEY};
    use crate::viewport::Viewport;

    let mut app = TestAppContext::single();
    let Some((_, v, shell, cx)) = open_shell(&mut app, None) else { return };
    wait("a new document", cx, |cx| v.read(cx).doc().is_some());
    let count = |v: &Viewport, key: &str| v.doc().and_then(|d| d.get(key)?.as_object()).map_or(0, |m| m.len());
    let worn = |v: &Viewport| (count(v, ASSIGN_KEY), count(v, FACE_KEY));
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/asm_face_colors.step");
    cx.update(|window, cx| {
        shell.update(cx, |s, cx| {
            s.import_paths(vec![fixture.into()], crate::shell::transfer::import::ImportInto::Open, window, cx).detach()
        })
    });
    assert!(cx.update(|_, cx| v.read(cx).awaits_file()));
    wait("the colors", cx, |cx| worn(v.read(cx)).0 > 0);
    wait("the end of the import", cx, |cx| !v.read(cx).awaits_file());
    let dressed = cx.update(|_, cx| worn(v.read(cx)));

    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    cx.update(|_, cx| {
        let v = v.read(cx);
        assert_eq!((worn(v), v.can_undo()), ((0, 0), false), "one step for the import and its colors");
        assert!(crate::tools::features(v.doc().unwrap()).is_empty());
    });
    cx.update(|_, cx| v.update(cx, |v, cx| v.redo(cx)));
    assert_eq!(cx.update(|_, cx| worn(v.read(cx))), dressed);
    wait("the bodies again", cx, |cx| !v.read(cx).bodies().is_empty());

    let ids: Vec<String> = cx.update(|_, cx| v.read(cx).bodies().iter().map(|b| b.id.clone()).collect());
    let set = |source: Option<Source>, cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| v.update(cx, |v, cx| v.set_import_colors(&ids, source, cx)));
        cx.update(|_, cx| (worn(v.read(cx)), v.read(cx).import_colors_of(&ids).unwrap().worn))
    };
    assert_eq!(set(None, cx), ((0, 0), false));
    assert_eq!(set(Some(Source::Bodies), cx), (dressed, true));
    let ((_, faces), _) = set(Some(Source::Faces), cx);
    assert!(faces > 0, "the two tone box has faces of another color");
}
