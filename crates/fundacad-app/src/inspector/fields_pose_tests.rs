use super::absent_value;

#[test]
fn a_datum_plane_left_without_a_pose_reads_zero() {
    for field in ["offset", "tiltX", "tiltY", "spin", "shiftX", "shiftY"] {
        assert_eq!(absent_value("datumPlane", field), Some(0.));
    }
    assert_eq!(absent_value("datumPlane", "t"), None);
}
