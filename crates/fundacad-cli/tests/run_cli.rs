//! A declarative edit list produces one complete document on stdout or nothing.

use std::fs;
use std::process::{Command, Output};

use serde_json::{json, Value};

fn run(script: Value, code: i32) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("model.json");
    fs::write(&path, script.to_string()).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_fundacad-engine"))
        .current_dir(dir.path())
        .env_remove("FUNDACAD_ENGINE_SANDBOX")
        .arg("run")
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(code), "{}", String::from_utf8_lossy(&result.stderr));
    assert_eq!(fs::read_to_string(path).unwrap(), script.to_string());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    result
}

fn block() -> Value {
    json!({"op":"add","feature":{"id":"b","type":"box","length":20,"width":10,"height":3}})
}

#[test]
fn edits_build_one_document_with_parameters_and_body_ids() {
    let output = run(
        json!([
            {"op":"param","name":"width","expr":14},
            block(),
            {"op":"update","id":"b","patch":{"width":"width"}},
            {"op":"param","name":"width","expr":24}
        ]),
        0,
    );
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["features"][0]["id"], "b");
    assert_eq!(doc["features"][0]["width"], "width");
    assert_eq!(doc["parameters"]["width"].as_f64(), Some(24.0));
    assert!(!doc["bodyIds"].as_object().unwrap().is_empty());
}

#[test]
fn the_edit_tools_ops_envelope_is_accepted() {
    let output = run(json!({"ops":[block(), {"op":"remove","id":"b"}]}), 0);
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["features"], json!([]));
}

#[test]
fn a_refused_edit_reports_its_position_and_writes_nothing() {
    for edit in [
        block(),
        json!({"op":"shell", "command":"ignored"}),
        json!({"op":"add", "feature":{"type":"import"}}),
        json!({"op":"update", "id":"b", "patch":{"type":"import"}}),
        json!({"op":"add", "feature":{"type":"pluginShape"}}),
    ] {
        let out = run(json!([block(), edit]), 1);
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("Edit 2 of 2"));
    }
}

#[test]
fn invalid_lists_and_missing_parameters_cannot_publish_partial_documents() {
    for script in [
        json!([]),
        json!({"ops":[block()], "out":"other.funda"}),
        json!([block(), {"op":"update","id":"b","patch":{"width":"missing"}}]),
        json!([block(), {"op":"add","feature":{"id":"f","type":"fillet","edges":["no-such-edge"],"radius":1}}]),
    ] {
        assert!(run(script, 1).stdout.is_empty());
    }
}
