use serde_json::json;

use super::*;
use crate::shell::stress::model::SupportKind;

#[test]
fn a_new_spot_is_a_twentieth_of_the_body_or_the_default() {
    assert_eq!(default_spot_radius(100.), 5.);
    assert_eq!(default_spot_radius(124.), 6.2);
    assert_eq!(default_spot_radius(4.), 0.5);
    assert_eq!(default_spot_radius(f64::NAN), defaults::RADIUS);
    assert_eq!(default_spot_radius(0.), defaults::RADIUS);
}

#[test]
fn a_new_spot_takes_the_radius_of_the_last_one_placed() {
    let mut s = Setup::new(Some("body1".into()));
    assert_eq!(last_radius(&s), None);
    row_spots(&mut s, Target::Support(1)).unwrap().push(json!({"at": [0, 0, 0], "radius": 3}));
    row_spots(&mut s, Target::Load(1)).unwrap().push(json!({"at": [0, 0, 0], "radius": 7}));
    assert_eq!(last_radius(&s), Some(7.));
    assert!(row_spots(&mut s, Target::Load(9)).is_none());
}

#[test]
fn spots_are_ringed_in_their_row_colour() {
    let mut s = Setup::new(Some("body1".into()));
    s.supports[0].kind = SupportKind::Pinned;
    s.supports[0].spots.push(json!({"at": [1, 2, 3], "radius": 4, "normal": [1, 0, 0]}));
    s.loads[0].spots.push(json!({"at": [0, 0, 0], "radius": 2}));
    s.loads[0].spots.push(json!({"at": [0, 0, 0], "radius": 0}));
    let rings = spot_rings(&s);
    assert_eq!(rings.len(), 2);
    assert_eq!(
        rings[0],
        Spot { at: [1., 2., 3.], normal: [1., 0., 0.], radius: 4., color: SupportKind::Pinned.color() }
    );
    assert_eq!(rings[1].normal, [0., 0., 1.]);
    assert_eq!(rings[1].color, LOAD_COLOR);
}

#[test]
fn a_removed_row_has_no_spots_to_place_into() {
    let mut s = Setup::new(Some("body1".into()));
    s.add_load();
    assert!(row_spots(&mut s, Target::Load(2)).is_some());
    s.remove_load(2);
    assert!(row_spots(&mut s, Target::Load(2)).is_none());
}

#[test]
fn the_marks_stand_on_the_analysed_body_only_while_it_is_shown() {
    let body = |id: &str| std::sync::Arc::new(fundacad_client::Body { id: id.into(), ..Default::default() });
    let s = Setup::new(Some("b".into()));
    assert_eq!(analysed(&s, vec![body("a"), body("b")]).map(|b| b.id.clone()), Some("b".into()));
    assert!(analysed(&s, vec![body("a")]).is_none());
    assert!(analysed(&Setup::new(None), vec![body("b")]).is_none());
}

#[test]
fn the_arrows_are_worked_out_again_when_the_body_is_rebuilt_or_the_setup_edited() {
    use std::sync::Arc;
    let tetra = |z: f32| {
        Arc::new(fundacad_client::Body {
            id: "b".into(),
            positions: vec![0., 0., z, 1., 0., z, 0., 1., z, 0., 0., z + 1.],
            indices: vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 0, 3, 2],
            face_ids: vec![0, 1, 2, 3],
            ..Default::default()
        })
    };
    let mut s = Setup::new(Some("b".into()));
    s.gravity.on = true;
    let mut cache = None;
    let first = tetra(0.);
    let at = glyphs_of(&mut cache, &s, first.clone()).arrows[0].at;
    assert_eq!(glyphs_of(&mut cache, &s, first.clone()).arrows[0].at, at);
    let rebuilt = glyphs_of(&mut cache, &s, tetra(10.)).arrows[0].at;
    assert!((rebuilt[2] - at[2] - 10.).abs() < 1e-9, "{rebuilt:?} {at:?}");
    s.gravity.on = false;
    assert!(glyphs_of(&mut cache, &s, tetra(10.)).arrows.is_empty());
}
