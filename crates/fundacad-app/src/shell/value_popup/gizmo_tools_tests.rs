use serde_json::json;

use super::{chip_face, chip_press, pick_prompt, spec, value_prompt, ChipSpec};
use crate::selection::PickKind;
use crate::tools::Target;

fn names(ty: &str) -> Option<Vec<&'static str>> {
    spec(ty).map(|(f, _)| f.iter().map(|f| f.field).collect())
}

#[test]
fn move_split_and_the_datum_plane_show_fc1s_fields() {
    let moved = Some(vec!["gizmo.move", "gizmo.turn", "gizmo.size"]);
    assert_eq!(names("move"), moved);
    assert_eq!(names("duplicate"), moved);
    assert_eq!(spec("move").unwrap().1, Some(ChipSpec::Copy));
    assert_eq!(names("split"), Some(vec!["offset"]));
    assert_eq!(names("datumPlane"), Some(vec!["offset", "tiltX", "tiltY", "spin"]));
}

#[test]
fn copy_lights_on_a_duplicate_and_a_press_flips_it() {
    let f = json!({"type": "move"});
    assert!(!chip_face(ChipSpec::Copy, &f).1);
    assert_eq!(chip_press(ChipSpec::Copy, &f), Some(("copy", json!(true))));
    let d = json!({"type": "duplicate"});
    assert!(chip_face(ChipSpec::Copy, &d).1);
    assert_eq!(chip_press(ChipSpec::Copy, &d), Some(("copy", json!(false))));
}

#[test]
fn the_prompts_are_fc1s() {
    let arm = Target { field: "plane", kind: PickKind::Face, many: false };
    let datum = json!({"type": "datumPlane", "offset": 0});
    assert_eq!(
        pick_prompt(&datum, &arm).as_deref(),
        Some("Select a plane or face for the datum plane · a round face gives its tangent plane")
    );
    let offset = json!({"type": "datumPlane", "offset": 10});
    assert_eq!(pick_prompt(&offset, &arm).as_deref(), Some("Select a plane or face to offset from"));
    assert!(value_prompt(&datum, false).unwrap().starts_with("Drag the arrow to offset, a ring to tilt or spin"));
    let line = value_prompt(&json!({"type": "move"}), false).unwrap();
    assert!(line.starts_with("Drag an arrow to slide") && line.contains("a cube to resize"));
    assert!(!value_prompt(&json!({"type": "duplicate"}), false).unwrap().contains("cube"));
    assert_eq!(
        value_prompt(&json!({"type": "split"}), false).as_deref(),
        Some("Drag or type an offset · Enter to sketch on it · Esc")
    );
}
