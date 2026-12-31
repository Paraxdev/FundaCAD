use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::{json, Value};

use super::{take, Live, Mode, State};
use crate::refimage::blob_path;
use crate::shell::test_app::open;

#[gpui::test]
fn geometry_an_assistant_imported_comes_along_or_the_edit_is_refused(app: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = open(app, None) else { return };
    let store = std::env::temp_dir().join(format!("fundacad-app-test-{}-live-store", std::process::id()));
    std::fs::create_dir_all(&store).unwrap();
    let hash = |bytes: &[u8]| fundacad_format::container::hash_bytes(bytes);
    let (held, lost) = (hash(b"a bracket"), hash(b"a lid"));
    std::fs::write(blob_path(&store, &held), b"a bracket").unwrap();
    cx.update(|_, cx| {
        cx.set_global(Live {
            shared: Arc::default(),
            host: None,
            starting: None,
            generation: Arc::default(),
            failed: false,
            state: State::default(),
            guests: Vec::new(),
        });
    });
    let mut propose = |id: &str, geom: &str| {
        let mut doc = crate::files::new_document();
        doc.insert("features".into(), json!([{"id": id, "type": "import", "name": id, "geom": geom}]));
        let p = json!({"id": id, "doc": "d", "document": doc}).as_object().unwrap().clone();
        cx.update(|_, cx| {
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
