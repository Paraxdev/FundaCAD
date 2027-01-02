use serde_json::json;

use super::read;

#[test]
fn a_key_that_does_not_read_or_comes_twice_is_left_out_and_named() {
    let mut faults = Vec::new();
    let keys = json!({ "a": "Ctrl+Shift+J", "b": "Alt+K", "c": "shift+ctrl+j", "d": 7, "e": "F6" });
    let read_keys = read(&json!({ "contributes": { "keys": keys } }), &mut faults);
    let read_keys: Vec<_> = read_keys.iter().map(|(c, k)| (c.as_str(), k.to_string())).collect();
    assert_eq!(read_keys, [("a", "Ctrl+Shift+J".to_string()), ("e", "F6".to_string())]);
    assert_eq!(faults.len(), 3, "{faults:?}");
    assert!(faults[0].contains("b") && faults[1].contains("Ctrl+Shift+J") && faults[2].contains("d"), "{faults:?}");

    faults.clear();
    assert!(read(&json!({ "contributes": { "keys": ["F6"] } }), &mut faults).is_empty());
    assert_eq!(faults.len(), 1);
    faults.clear();
    assert!(read(&json!({ "contributes": { "tools": [] } }), &mut faults).is_empty() && faults.is_empty());
}
