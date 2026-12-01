use super::absent_value;

#[test]
fn a_datum_plane_left_without_a_pose_reads_zero() {
    for field in ["offset", "tiltX", "tiltY", "spin", "shiftX", "shiftY"] {
        assert_eq!(absent_value("datumPlane", field), Some(0.));
    }
    assert_eq!(absent_value("datumPlane", "t"), None);
}

#[test]
fn a_datum_plane_writes_an_offset_of_zero_and_leaves_out_a_zero_turn() {
    use crate::document::Target;
    let mut doc = serde_json::json!({"features": [
        {"id": "f1", "type": "datumPlane", "plane": "XY", "offset": 5, "tiltX": 10}
    ]});
    let doc = doc.as_object_mut().unwrap();
    for key in ["offset", "tiltX"] {
        let target = Target::Field { feature: "f1".into(), key: key.into() };
        crate::inspector::set_number(doc, &target, 0.0).unwrap();
    }
    let f = &doc["features"][0];
    assert_eq!(f["offset"].as_f64(), Some(0.0));
    assert!(f.get("tiltX").is_none());
}
