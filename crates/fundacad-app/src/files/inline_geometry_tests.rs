use std::path::Path;

use base64::Engine as _;
use fundacad_format::container::open_document_full;
use gpui::TestAppContext;
use serde_json::{json, Value};

use crate::shell::test_app::{open, wait};

#[gpui::test]
fn the_inline_shapes_of_an_old_document_move_out_without_an_edit(app: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-inline", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("old.funda");
    let faces = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fundacad-geom/tests/faces");
    let text = |name: &str| {
        let shape = std::fs::read_to_string(faces.join(name)).unwrap();
        let shape = shape.trim_start_matches("DBRep_DrawableShape").replace('\r', "");
        base64::engine::general_purpose::STANDARD.encode(shape.trim_start())
    };
    let broken = "REJyZXBfRHJhd2FibGVTaGFwZQo=";
    let old = json!({"version": 4, "parameters": {}, "features": [
        {"id": "a", "type": "import", "format": "brep", "name": "box", "brep": text("filleted_box.brep")},
        {"id": "b", "type": "import", "format": "brep", "name": "torn", "brep": broken},
        {"id": "c", "type": "import", "format": "brep", "name": "tube", "brep": text("cylinder.brep")},
    ]});
    std::fs::write(&path, old.to_string()).unwrap();
    let Some((files, viewport, cx)) = open(app, Some(path.clone())) else { return };
    let features = |cx: &gpui::App| viewport.read(cx).doc().unwrap()["features"].clone();

    wait("the move", cx, |cx| features(cx)[0].get("geom").is_some());
    let now = cx.update(|_, cx| features(cx));
    for i in [0, 2] {
        assert!(now[i].get("brep").is_none(), "{i}");
        assert_eq!(now[i]["name"], old["features"][i]["name"]);
    }
    assert_ne!(now[0]["geom"], now[2]["geom"]);
    assert_eq!(now[1], old["features"][1], "a shape that does not read keeps its text");
    cx.update(|window, cx| {
        files.update(cx, |f, cx| {
            f.checked = None;
            f.refresh(window, cx);
        });
        assert!(!files.read(cx).dirty());
        assert!(!viewport.read(cx).can_undo());
    });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), old.to_string(), "the file waits for a save");

    let geoms = [&now[0]["geom"], &now[2]["geom"]].map(|g| format!("{}.bbrep", g.as_str().unwrap()));
    cx.update(|_, cx| {
        let rename = |d: &mut fundacad_client::Doc| {
            d.insert("parameters".into(), json!({"width": 3.0}));
            Ok(())
        };
        viewport.update(cx, |v, cx| v.edit(rename, cx)).unwrap();
        viewport.update(cx, |v, cx| v.undo(cx));
        assert_eq!(features(cx), now, "undo does not bring the inline text back");
        viewport.update(cx, |v, cx| v.redo(cx));
    });
    cx.update(|window, cx| super::super::save(files.clone(), false, window, cx));
    wait("the save", cx, |cx| !files.read(cx).dirty());
    wait("both shapes from their files", cx, |cx| {
        let v = viewport.read(cx);
        !v.building() && v.bodies().len() == 2 && v.feature_issues().iter().all(|i| i.feature_id == "b")
    });
    let blobs = dir.join("again");
    let saved: Value = serde_json::from_str(&open_document_full(&path, &blobs, None).unwrap().document).unwrap();
    assert_eq!(saved["features"], now);
    assert!(geoms.iter().all(|g| blobs.join(g).is_file()), "the saved file holds the shapes");
    let _ = std::fs::remove_dir_all(&dir);
}
