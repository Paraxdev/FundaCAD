use glam::Vec3;
use serde_json::json;

use super::{along, datum_frame, kind, pushed, Kind};

#[test]
fn a_datum_laid_off_a_plane_gets_the_offset_arrow_and_one_through_edges_none() {
    let f = json!({"type": "datumPlane", "plane": "XY", "offset": 10});
    assert_eq!(kind(&f), Some(Kind::Datum));
    assert_eq!(datum_frame(&f), Some((Vec3::ZERO, Vec3::Z)));
    assert_eq!(along(Kind::Datum, &f, 0.0), 10.0);
    assert_eq!(pushed(Kind::Datum, &f, 0.0, 4.2, 1.0, false)["offset"], json!(14.0));
    let through = json!({"type": "datumPlane", "plane": "XY", "through": {"kind": "twoEdges"}});
    assert_eq!(kind(&through), None);
    assert_eq!(kind(&json!({"type": "datumPlane", "planeId": "f3"})), None);
    assert_eq!(kind(&json!({"type": "datumPlane", "plane": "XY", "offset": "=h"})), None);
}
