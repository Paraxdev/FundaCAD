use serde_json::{json, Value};

use super::{close, forget, level_of, level_value, section, STATE};

#[test]
fn the_level_reads_g1_for_anything_unknown_and_writes_g1_as_none() {
    assert_eq!(level_of(&json!({})), "G1");
    assert_eq!(level_of(&json!({"continuity": "G2"})), "G2");
    assert_eq!(level_of(&json!({"continuity": "G9"})), "G1");
    assert_eq!(level_value("G1"), Value::Null);
    assert_eq!(level_value("G3"), json!("G3"));
}

#[test]
fn every_section_runs_from_the_top_face_to_the_side_face() {
    for level in super::LEVELS {
        let pts = section(level);
        assert_eq!((pts[0], pts[pts.len() - 1]), ((1.0, 4.0), (20.0, 23.0)), "{level}");
        assert!(pts.iter().all(|(x, y)| *x <= 20.0 + 1e-4 && *y >= 4.0 - 1e-4), "{level} stays inside the corner");
    }
}

#[test]
fn a_smoother_level_leaves_its_faces_more_gently() {
    // How far the curve has turned off the top face a little way in, smaller for the smoother levels.
    let rise = |level: &str| section(level)[3].1 - 4.0;
    assert!(rise("G3") < rise("G2") && rise("G2") < rise("G1"), "{} {} {}", rise("G1"), rise("G2"), rise("G3"));
}

#[test]
fn esc_closes_an_open_picker_once_and_a_popup_going_away_drops_it() {
    STATE.with_borrow_mut(|s| s.open = Some("tool:f1".into()));
    assert!(close());
    assert!(!close());
    STATE.with_borrow_mut(|s| s.open = Some("tool:f1".into()));
    forget();
    assert!(!close());
}
