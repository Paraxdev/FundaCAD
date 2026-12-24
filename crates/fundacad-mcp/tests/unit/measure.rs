use fundacad_mcp::measure::request_of;
use serde_json::{json, Value};

fn want(w: &str) -> Result<Value, String> {
    let args = json!({"a": "body1", "want": w});
    request_of(args.as_object().unwrap()).map(|r| r["want"].clone())
}

#[test]
fn both_spellings_of_centers_reach_the_engine_as_its_own_word() {
    assert_eq!(want("centers"), Ok(json!("centres")));
    assert_eq!(want("centres"), Ok(json!("centres")));
    assert_eq!(want("distance"), Ok(json!("distance")));
    assert_eq!(want("middle").unwrap_err(), "`want` is distance, angle or centers, got \"middle\"");
}
