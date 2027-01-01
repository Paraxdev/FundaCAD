use super::*;

#[test]
fn an_export_request_is_read_or_said_to_be_wrong() {
    let ask = read(r#"{"format": "3mf-project", "name": " Plate ", "hidden": true, "refinement": "high"}"#).unwrap();
    assert_eq!(ask.format, ExportFormat::ThreeMfProject);
    assert_eq!((ask.name.as_str(), ask.hidden, ask.bodies, ask.preset), ("Plate", true, None, None));
    assert_eq!(read(r#"{"format": "stl", "bodies": ["b1"]}"#).unwrap().bodies, Some(vec!["b1".to_owned()]));
    for bad in [
        "",
        "{}",
        r#"{"format": "exe"}"#,
        r#"{"format": "stl", "bodies": "b1"}"#,
        r#"{"format": "stl", "bodies": [1]}"#,
        r#"{"format": "stl", "refinement": "best"}"#,
    ] {
        assert!(read(bad).is_err(), "{bad}");
    }
}
