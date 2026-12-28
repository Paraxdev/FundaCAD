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
