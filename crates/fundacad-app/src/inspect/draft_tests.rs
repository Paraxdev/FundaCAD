use super::*;
use crate::viewport::scene::{tests::block, SceneBody};

/// A wall leaning `deg` along +Z.
fn wall(deg: f32) -> Vec3 {
    let r = deg.to_radians();
    Vec3::new(r.cos(), 0.0, r.sin())
}

#[test]
fn a_wall_needs_the_smallest_angle_and_may_not_lean_against_the_pull() {
    let at = |deg: f32| classify(wall(deg) * 4.0, Vec3::Z, 3.0, 5.0);
    assert_eq!([3.0, 10.0, 90.0].map(at), [Draft::Enough; 3]);
    assert_eq!([0.0, 1.5, 2.8].map(at), [Draft::Short; 3]);
    assert_eq!([-0.5, -45.0, -90.0].map(at), [Draft::Undercut; 3]);
    assert_eq!(classify(wall(0.0), Vec3::Z, 0.0, 5.0), Draft::Enough, "straight walls pass when none is asked for");
    assert_eq!(classify(wall(10.0), Vec3::NEG_Z, 3.0, 5.0), Draft::Undercut);
}

#[test]
fn the_face_the_part_stands_on_is_no_undercut_and_an_underside_above_it_is() {
    assert_eq!(classify(Vec3::NEG_Z, Vec3::Z, 3.0, 0.0), Draft::Enough);
    assert_eq!(classify(Vec3::NEG_Z, Vec3::Z, 3.0, 2.0), Draft::Undercut);
    assert_eq!(classify(wall(-80.0), Vec3::Z, 3.0, 0.0), Draft::Undercut);
}

#[test]
fn an_off_origin_block_has_two_good_ends_and_straight_walls_along_any_pull() {
    let b = SceneBody::new(std::sync::Arc::new(block(Vec3::new(3.0, -2.0, 5.0), Vec3::new(7.0, 5.0, 7.0), "ex1")));
    let sum = |pull: Pull, least: f32| {
        let pull = pull.direction();
        areas([(&b, low(&b, pull))], pull, least)
    };
    assert_eq!(sum(Pull::Axis(0), 3.0), [56.0, 44.0, 0.0]);
    assert_eq!(sum(Pull::Axis(3), 3.0), [28.0, 72.0, 0.0]);
    assert_eq!(sum(Pull::Face(Vec3::Y), 0.0), [100.0, 0.0, 0.0]);
    let tilted = sum(Pull::Face(Vec3::new(0.6, 0.0, 0.8)), 3.0);
    assert_eq!(tilted, [42.0, 16.0, 42.0], "off the axes two sides lean away from the pull");
}
