use super::rooms::*;

#[test]
fn a_room_lights_from_its_brightest_panel() {
    let up = radiance(Room::Softbox, [0.0, 0.0, 1.0]);
    let side = radiance(Room::Softbox, [0.0, -1.0, 0.0]);
    assert!(up[0] > 5.0, "the 9x softbox overhead, {up:?}");
    assert!(side[0] < 1.0, "the dark walls, {side:?}");
}

#[test]
fn flat_is_the_hemisphere_alone() {
    let sky = radiance(Room::None, HEMI_UP);
    let ground = radiance(Room::None, HEMI_UP.map(|v| -v));
    assert_eq!(sky, hemi_at(HEMI_UP));
    assert!(sky[2] > ground[2]);
}

#[test]
fn the_studio_has_its_light_boxes() {
    let top = radiance(Room::Studio, [0.0, 1.0, 0.0]);
    assert!(top[0] > 50.0, "the 100x panel straight up in three's Y, {top:?}");
}

#[test]
fn every_room_makes_a_full_environment() {
    for r in Room::ALL {
        let e = environment(r);
        assert_eq!((e.width, e.height), (WIDTH, HEIGHT));
        assert!(e.key.starts_with(r.id()));
    }
}
