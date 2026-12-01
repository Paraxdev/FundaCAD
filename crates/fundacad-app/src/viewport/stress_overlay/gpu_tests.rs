use glam::Vec3;

use super::*;

#[test]
fn the_bent_box_holds_the_surface_at_any_scale_either_way() {
    let at = (Vec3::ZERO, Vec3::ONE);
    let moves = (Vec3::new(-1., 0., 0.), Vec3::new(0., 0., 2.));
    assert_eq!(bent_box(at, moves, 0.), at);
    assert_eq!(bent_box(at, moves, 10.), (Vec3::new(-10., 0., 0.), Vec3::new(1., 1., 21.)));
    assert_eq!(bent_box(at, moves, -1.), (Vec3::new(0., 0., -2.), Vec3::new(2., 1., 1.)));
}

#[test]
fn the_overlay_is_capped_only_where_the_plane_runs_through_it() {
    let bent = bent_box((Vec3::ZERO, Vec3::splat(10.)), (Vec3::ZERO, Vec3::ZERO), 1.);
    assert!(body_cap(Some([0., 0., 1., 5.]), bent)[3] > 0.);
    assert_eq!(body_cap(Some([0., 0., 1., 50.]), bent)[3], 0.);
    assert_eq!(body_cap(None, bent)[3], 0.);
}

#[test]
fn the_uniform_lays_out_deform_cap_and_the_bodies_grey_as_stress_wgsl_reads_them() {
    let data = uniform(3., 0.5, [1., 2., 3., 4.], None);
    assert_eq!(std::mem::size_of_val(&data), 48);
    assert_eq!(&data[..2], &[3., 0.5]);
    assert_eq!(&data[4..8], &[1., 2., 3., 4.]);
    assert_eq!(&data[8..11], &UNPAINTED);
}

#[test]
fn a_painted_body_caps_in_its_paint() {
    let data = uniform(1., 1., [0.; 4], Some([0.5, 0.25, 0.125]));
    assert_eq!(&data[8..11], &[0.5, 0.25, 0.125]);
}
