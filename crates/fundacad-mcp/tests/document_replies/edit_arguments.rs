//! Arguments an assistant sends loosely: a value without its unit, a timeline position as text.

use crate::common::{is_error, text_of, FakeEngine};
use fundacad_mcp::server::FundaCad;
use serde_json::{json, Map, Value};

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn server() -> FundaCad {
    let engine = FakeEngine::always(json!({"ok": true, "result": {}}));
    FundaCad::with_link(engine.link())
}

#[tokio::test]
async fn a_new_value_keeps_the_unit_and_the_comment_it_does_not_name() {
    let srv = server();
    let first = json!({"name": "tilt", "expr": 30, "unit": "deg", "comment": "of the lid"});
    assert!(!is_error(&srv.t_param_set(obj(first)).await.unwrap()));
    let edit = json!({"ops": [{"op": "param", "name": "tilt", "expr": 50}]});
    let calls = [
        (srv.t_param_set(obj(json!({"name": "tilt", "expr": 45}))).await.unwrap(), "45"),
        (srv.t_edit(obj(edit)).await.unwrap(), "50"),
    ];
    for (out, expr) in calls {
        assert!(!is_error(&out), "{} for {expr}", text_of(&out));
    }
    let tilt = srv.document().await["paramDefs"]["tilt"].clone();
    assert_eq!((&tilt["expr"], &tilt["unit"], &tilt["comment"]), (&json!("50"), &json!("deg"), &json!("of the lid")));

    // The control: what is named changes, and a parameter of its own starts in mm.
    let named = json!({"name": "tilt", "expr": 2, "unit": "rad", "comment": ""});
    srv.t_param_set(obj(named)).await.unwrap();
    srv.t_param_set(obj(json!({"name": "wall", "expr": 2.4}))).await.unwrap();
    let defs = srv.document().await["paramDefs"].clone();
    assert_eq!((&defs["tilt"]["unit"], defs["tilt"].get("comment")), (&json!("rad"), None));
    assert_eq!(defs["wall"]["unit"], json!("mm"));
}

async fn order(srv: &FundaCad) -> Vec<String> {
    let doc = srv.document().await;
    doc["features"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap().to_string()).collect()
}

async fn five() -> FundaCad {
    let srv = server();
    for id in ["a", "b", "c", "d", "e"] {
        let f = json!({"id": id, "type": "sphere", "radius": 3});
        assert!(!is_error(&srv.t_feature_add(obj(json!({"feature": f}))).await.unwrap()));
    }
    srv
}
