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

#[tokio::test]
async fn a_position_given_as_text_or_a_whole_decimal_is_that_position() {
    for at in [json!(3), json!("3"), json!(3.0)] {
        let srv = five().await;
        let r = srv.t_feature_move(obj(json!({"id": "a", "to": at}))).await.unwrap();
        assert_eq!(order(&srv).await, ["b", "c", "d", "a", "e"], "to {at}: {}", text_of(&r));
        let r = srv.t_edit(obj(json!({"ops": [{"op": "move", "id": "a", "to": at}]}))).await.unwrap();
        assert!(!is_error(&r), "to {at}: {}", text_of(&r));

        let new = json!({"id": "n", "type": "sphere", "radius": 3});
        srv.t_feature_add(obj(json!({"feature": new, "at": at}))).await.unwrap();
        assert_eq!(order(&srv).await, ["b", "c", "d", "n", "a", "e"], "at {at}");
        let new = json!({"id": "m", "type": "sphere", "radius": 3});
        srv.t_edit(obj(json!({"ops": [{"op": "add", "feature": new, "at": at}]}))).await.unwrap();
        assert_eq!(order(&srv).await, ["b", "c", "d", "m", "n", "a", "e"], "at {at}");
    }
}

#[tokio::test]
async fn a_position_that_is_no_whole_number_is_refused_and_moves_nothing() {
    let srv = five().await;
    let before = srv.document().await;
    let new = json!({"id": "n", "type": "sphere", "radius": 3});
    for at in [json!("top"), json!(2.5), json!(true)] {
        let calls = [
            srv.t_feature_move(obj(json!({"id": "a", "to": at}))).await.unwrap(),
            srv.t_feature_add(obj(json!({"feature": new, "at": at}))).await.unwrap(),
            srv.t_edit(obj(json!({"ops": [{"op": "move", "id": "a", "to": at}]}))).await.unwrap(),
            srv.t_edit(obj(json!({"ops": [{"op": "add", "feature": new, "at": at}]}))).await.unwrap(),
        ];
        for r in calls {
            assert!(is_error(&r) && text_of(&r).contains("whole number"), "{at}: {}", text_of(&r));
        }
        assert_eq!(srv.document().await, before, "{at}");
    }
}
