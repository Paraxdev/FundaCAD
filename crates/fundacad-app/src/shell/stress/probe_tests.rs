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
