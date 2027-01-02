//! tests/fixtures/versions/v1.funda names its dimensions in `parameters` alone, which the parameter table is worked
//! out from since. Its own file, as the blob directory is process wide.

mod common;

use common::{is_error, text_of, FakeEngine};
use fundacad_mcp::server::FundaCad;
use serde_json::{json, Value};

#[tokio::test]
async fn a_dimension_an_old_document_names_outlives_a_save() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("FUNDACAD_BLOB_DIR", dir.path().join("blobs"));
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/versions/v1.funda");
    let input: Value = serde_json::from_str(&std::fs::read_to_string(&fixture).unwrap()).unwrap();
    let engine = FakeEngine::start(|_, _| json!({"ok": true, "result": {}}));
    let args = |v: Value| v.as_object().cloned().unwrap();
    for whole in [false, true] {
        let srv = FundaCad::with_link(engine.link());
        let path = dir.path().join("old.funda");
        std::fs::write(&path, input.to_string()).unwrap();
        match whole {
            true => srv.t_doc_set(args(json!({"document": input}))).await.unwrap(),
            false => srv.t_doc_open(args(json!({"path": path.to_string_lossy()}))).await.unwrap(),
        };
        let out = dir.path().join(format!("saved{whole}.funda"));
        let r = srv.t_doc_save(args(json!({"path": out.to_string_lossy()}))).await.unwrap();
        assert!(!is_error(&r), "{}", text_of(&r));
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
        assert_eq!(saved["parameters"]["thickness"].as_f64(), Some(5.0));
        let def = &saved["paramDefs"]["thickness"];
        assert_eq!((&def["expr"], def["value"].as_f64()), (&json!("5"), Some(5.0)));
        assert_eq!(saved["features"], input["features"]);
    }
}
