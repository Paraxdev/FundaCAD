use glam::Vec3;
use serde_json::{json, Map, Value};

use super::{edited, parse, parse_popup, phase, value, Dot, Line, Overlay, Pointer, Tag, Tone, ViewCamera};
use super::{MAX_LABELS, MAX_LABEL_TEXT, MAX_LINE_POINTS, MAX_OVERLAY_BYTES, MAX_POINTS};

#[test]
fn an_overlay_reads_points_lines_and_labels() {
    let o = parse(
        r#"{"points": [{"at": [1, 2, 3]}, {"at": [0, 0, 0], "radius": 8, "tone": "accent"}],
            "lines": [{"points": [[0, 0, 0], [1, 1, 1]], "dashed": true, "tone": "dim"}],
            "labels": [{"at": [0, 0, 1], "text": "k.tag", "labelArgs": {"place": "2"}}]}"#,
    )
    .unwrap();
    assert_eq!(o.points[0], Dot { at: [1., 2., 3.], radius: 4., tone: Tone::Normal, square: false });
    assert_eq!((o.points[1].radius, o.points[1].tone), (8., Tone::Accent));
    assert_eq!(o.lines[0], Line { points: vec![[0.; 3], [1.; 3]], dashed: true, tone: Tone::Dim, width: 1.5 });
    assert_eq!(o.labels[0], Tag { at: [0., 0., 1.], text: "k.tag".into(), args: vec![("place".into(), "2".into())] });
    assert_eq!(parse("{}").unwrap(), Overlay::default());
}

#[test]
fn an_overlay_the_host_does_not_know_or_too_large_is_refused_whole() {
    for bad in [
        "[]",
        "nope",
        r#"{"shapes": []}"#,
        r#"{"points": [{"at": [1, 2]}]}"#,
        r#"{"points": [{"at": [1, 2, "x"]}]}"#,
        r#"{"points": [{"at": [1, 2, 3], "radius": 0}]}"#,
        r#"{"points": [{"at": [1, 2, 3], "radius": 40}]}"#,
        r#"{"points": [{"at": [1, 2, 3], "tone": "red"}]}"#,
        r#"{"points": [{"at": [1, 2, 3], "colour": "red"}]}"#,
        r#"{"lines": [{"points": [[0, 0, 0]]}]}"#,
        r#"{"lines": [{"points": [[0, 0, 0], [1, 1, 1]], "dashed": 1}]}"#,
        r#"{"labels": [{"at": [0, 0, 0]}]}"#,
        r#"{"labels": [{"at": [0, 0, 0], "text": "k", "labelArgs": {"place": 2}}]}"#,
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    let many = |key: &str, item: Value, n: usize| json!({ key: vec![item; n] }).to_string();
    let dot = json!({"at": [0, 0, 0]});
    assert!(parse(&many("points", dot.clone(), MAX_POINTS)).is_ok());
    assert!(parse(&many("points", dot, MAX_POINTS + 1)).is_err());
    let label = json!({"at": [0, 0, 0], "text": "x"});
    assert!(parse(&many("labels", label, MAX_LABELS + 1)).is_err());
    let long = json!({"labels": [{"at": [0, 0, 0], "text": "x".repeat(MAX_LABEL_TEXT + 1)}]});
    assert!(parse(&long.to_string()).is_err());
    let line = json!({"lines": [{"points": vec![json!([0, 0, 0]); MAX_LINE_POINTS + 1]}]});
    assert!(parse(&line.to_string()).is_err());
    let huge = format!(r#"{{"labels": [], "pad": "{}"}}"#, "x".repeat(MAX_OVERLAY_BYTES));
    assert!(parse(&huge).unwrap_err().contains("larger"));
}

#[test]
fn a_press_is_seen_and_only_a_claimed_one_drags_and_releases() {
    let down = Pointer::Down { shift: false, alt: false };
    let mv = Pointer::Move { shift: false };
    assert_eq!(phase(down, false, false), Some("down"));
    assert_eq!(phase(mv, true, false), Some("drag"));
    assert_eq!(phase(mv, false, true), Some("hover"));
    assert_eq!(phase(mv, false, false), None);
    assert_eq!(phase(Pointer::Up, true, false), Some("up"));
    assert_eq!(phase(Pointer::Up, false, true), None);
}

#[test]
fn a_view_event_carries_the_ray_the_hit_and_the_running_feature() {
    let mut values = Map::new();
    values.insert("type".into(), json!("organic"));
    let ray = (Vec3::new(0., 0., 10.), Vec3::new(0., 0., -1.));
    let hit = Some((Vec3::new(0., 0., 1.), Vec3::Z, "b0".to_owned()));
    let mut clip = [0.; 16];
    clip[0] = 2.;
    let cam = ViewCamera { clip, size: [800., 600.], eye: Vec3::new(0., 0., 10.), target: Vec3::ZERO };
    let v: Value = serde_json::from_str(&value("down", [5., 6.], ray, hit, true, false, &cam, "f2", &values)).unwrap();
    assert_eq!(
        v,
        json!({
            "phase": "down", "at": [5., 6.],
            "ray": {"origin": [0., 0., 10.], "direction": [0., 0., -1.]},
            "hit": {"point": [0., 0., 1.], "normal": [0., 0., 1.], "body": "b0"},
            "shift": true, "alt": false,
            "camera": {"clip": clip, "size": [800., 600.], "eye": [0., 0., 10.], "target": [0., 0., 0.]},
            "feature": {"id": "f2", "values": {"type": "organic"}},
        })
    );
    let off: Value =
        serde_json::from_str(&value("hover", [0., 0.], ray, None, false, false, &cam, "f2", &values)).unwrap();
    assert!(off["hit"].is_null());
}

#[test]
fn a_tool_edit_keeps_the_features_id_and_type() {
    let mut values = Map::new();
    values.insert("type".into(), json!("other"));
    values.insert("id".into(), json!("f9"));
    values.insert("blend".into(), json!(2));
    let e = edited(values, "f2", "organic");
    assert_eq!(e, json!({"id": "f2", "type": "organic", "blend": 2}));
}

#[test]
fn handles_draw_wide_lines_squares_and_axis_colours() {
    let o = parse(
        r#"{"points": [{"at": [0, 0, 0], "radius": 4.5, "shape": "square", "tone": "x"}],
            "lines": [{"points": [[0, 0, 0], [1, 0, 0]], "width": 2.5, "tone": "z"}]}"#,
    )
    .unwrap();
    assert!(o.points[0].square);
    assert_eq!(o.points[0].tone, Tone::X);
    assert_eq!((o.lines[0].width, o.lines[0].tone), (2.5, Tone::Z));
    assert!(parse(r#"{"lines": [{"points": [[0, 0, 0], [1, 0, 0]], "width": 20}]}"#).is_err());
    assert!(parse(r#"{"points": [{"at": [0, 0, 0], "shape": "star"}]}"#).is_err());
}

#[test]
fn a_popup_holds_typed_fields_by_a_point() {
    let p = parse_popup(
        r#"{"at": [1, 2, 3], "offset": [80, -16], "focus": 1, "problem": null,
            "fields": [{"label": "popup.move", "unit": "mm", "value": "2.5", "kind": "length"},
                       {"label": "popup.size", "value": "1", "kind": "count", "positive": true}]}"#,
    )
    .unwrap();
    assert_eq!((p.at, p.offset, p.focus), ([1., 2., 3.], [80., -16.], Some(1)));
    assert_eq!(p.fields[1].kind, crate::inspector::Kind::Count);
    assert!(p.fields[1].positive && !p.fields[0].positive);
    assert!(parse_popup(r#"{"at": [0, 0, 0], "fields": []}"#).is_err());
    assert!(parse_popup(r#"{"at": [0, 0, 0], "fields": [{"label": "a", "kind": "length"}], "focus": 3}"#).is_err());
    assert!(parse_popup(r#"{"at": [0, 0, 0], "fields": [{"label": "a", "kind": "mass"}]}"#).is_err());
}
