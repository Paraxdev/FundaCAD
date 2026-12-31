use serde_json::json;

use super::*;
use crate::shell::stress::model::{FaceSet, SupportKind};

/// A unit square facing up as face 0 and another at x = 5 as face 1.
fn body() -> Arc<Body> {
    Arc::new(Body {
        id: "b".into(),
        positions: vec![0., 0., 0., 1., 0., 0., 1., 1., 0., 0., 1., 0., 5., 0., 0., 6., 0., 0., 6., 1., 0., 5., 1., 0.],
        indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
        face_ids: vec![0, 0, 1, 1],
        ..Default::default()
    })
}

#[test]
fn a_row_lights_its_own_faces_and_spots_in_its_colour() {
    let mut s = Setup::new(Some("b".into()));
    assert_eq!(lit_places(&s, Target::Support(1), &body()), None);

    s.supports[0].faces = FaceSet::of_selectors(vec![json!({"by": "nearest", "point": [5.5, 0.5, 0]})]);
    let held = lit_places(&s, Target::Support(1), &body()).unwrap();
    assert_eq!((held.triangles.len(), held.outline.len()), (2, 4));
    assert!(held.triangles.iter().flatten().all(|p| p.x >= 5.));
    assert_eq!(held.color, SupportKind::Fixed.color());

    s.loads[0].spots = vec![json!({"at": [0.5, 0.5, 0], "radius": 0.25, "normal": [0, 0, 1]})];
    let pushed = lit_places(&s, Target::Load(1), &body()).unwrap();
    assert_eq!(pushed.color, LOAD_COLOR);
    assert_eq!(pushed.triangles.len(), pushed.outline.len(), "a disc is outlined by its rim alone");
    assert_eq!(lit_places(&s, Target::Load(9), &body()), None);
}
