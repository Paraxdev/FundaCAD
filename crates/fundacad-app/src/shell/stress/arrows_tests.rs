use serde_json::json;

use super::*;
use crate::shell::stress::model::{new_load, Axis, Direction, FaceSet, Load};

/// A 10 by 10 square at z = 0 as face 0 and a 4 by 4 one at z = 5 as face 1, both two triangles.
fn body() -> Body {
    Body {
        id: "b".into(),
        positions: vec![
            0., 0., 0., 10., 0., 0., 10., 10., 0., 0., 10., 0., //
            0., 0., 5., 4., 0., 5., 4., 4., 5., 0., 4., 5.,
        ],
        indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
        face_ids: vec![0, 0, 1, 1],
        ..Default::default()
    }
}

fn setup(load: Load) -> Setup {
    let mut s = Setup::new(Some("b".into()));
    s.loads = vec![load];
    s
}

fn on_faces(points: &[[f64; 3]]) -> FaceSet {
    let selectors = points.iter().map(|p| json!({"kind": "face", "by": "nearest", "point": p, "body": "b"})).collect();
    FaceSet { selectors, facings: vec![None; points.len()] }
}

#[test]
fn a_selector_finds_the_face_its_point_lies_on() {
    let b = body();
    assert_eq!(face_of(&b, &json!({"point": [3., 7., 0.]})), Some(0));
    assert_eq!(face_of(&b, &json!({"point": [1., 1., 5.1]})), Some(1));
    assert_eq!(face_of(&b, &json!({"fp": {"centroid": [2., 2., 4.9]}})), Some(1));
    assert_eq!(face_of(&b, &json!({"fp": {"mid": [8., 8., 0.1]}})), Some(0));
    assert_eq!(face_of(&b, &json!({"by": "tracked"})), None);
}

#[test]
fn the_area_centre_weighs_each_face_by_its_area() {
    let b = body();
    assert!(area_centre(&b, &[0]).unwrap().distance(DVec3::new(5., 5., 0.)) < 1e-9);
    let both = area_centre(&b, &[0, 1]).unwrap();
    let want = (DVec3::new(5., 5., 0.) * 100. + DVec3::new(2., 2., 5.) * 16.) / 116.;
    assert!(both.distance(want) < 1e-9, "{both}");
    assert_eq!(area_centre(&b, &[7]), None);
}

#[test]
fn a_force_stands_on_its_faces_centre_before_its_spot() {
    let mut l = new_load(1);
    l.direction = Direction::Axis(Axis::NegZ);
    l.force = 250.;
    l.faces = on_faces(&[[3., 7., 0.]]);
    l.spots = vec![json!({"at": [1., 2., 3.], "radius": 1.})];
    let a = force_arrows(&setup(l.clone()), Some(&body()));
    assert_eq!(a.len(), 1);
    assert!(DVec3::from_array(a[0].at).distance(DVec3::new(5., 5., 0.)) < 1e-9);
    assert_eq!((a[0].dir, a[0].force, a[0].color), ([0., 0., -1.], 250., LOAD_COLOR));
    l.faces = FaceSet::default();
    assert_eq!(force_arrows(&setup(l), Some(&body()))[0].at, [1., 2., 3.]);
}

#[test]
fn a_negative_force_points_the_other_way_at_its_size() {
    let mut l = new_load(1);
    l.direction = Direction::Axis(Axis::PosX);
    l.force = -40.;
    l.spots = vec![json!({"at": [1., 2., 3.], "radius": 1.})];
    let a = force_arrows(&setup(l), Some(&body()));
    assert_eq!((a[0].dir, a[0].force), ([-1., 0., 0.], 40.));
}

#[test]
fn no_arrow_without_a_place_a_direction_or_a_shown_body() {
    let mut l = new_load(1);
    l.direction = Direction::Axis(Axis::PosX);
    assert!(force_arrows(&setup(l.clone()), Some(&body())).is_empty());
    l.spots = vec![json!({"at": [1., 2., 3.], "radius": 1.})];
    assert!(force_arrows(&setup(l.clone()), None).is_empty());
    l.direction = Direction::Custom;
    l.custom = [0., 0., 0.];
    assert!(force_arrows(&setup(l.clone()), Some(&body())).is_empty());
    l.direction = Direction::Axis(Axis::PosX);
    l.kind = LoadKind::Pressure;
    assert!(force_arrows(&setup(l), Some(&body())).is_empty());
}
