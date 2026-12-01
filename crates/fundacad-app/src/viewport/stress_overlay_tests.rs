use super::*;

#[test]
fn the_ramp_runs_blue_to_red() {
    assert_eq!(stress_color(0.), [0., 0., 1.]);
    assert_eq!(stress_color(0.5), [0., 1., 0.]);
    assert_eq!(stress_color(1.), [1., 0., 0.]);
    assert_eq!(stress_color(0.125), [0., 0.5, 1.]);
    assert_eq!(stress_color(2.), [1., 0., 0.]);
    assert_eq!(stress_color(f64::NAN), [0., 0., 1.]);
}

#[test]
fn a_flat_field_is_all_blue() {
    assert_eq!(stress_colors(&[3., 3.], 3., 3.), vec![[0., 0., 1.]; 2]);
    assert_eq!(stress_colors(&[0., 10.], 0., 10.), vec![[0., 0., 1.], [1., 0., 0.]]);
}

#[test]
fn rounds_to_significant_figures() {
    assert_eq!(round_sig(123.456, 2), 120.);
    assert_eq!(round_sig(0.0012345, 2), 0.0012);
    assert_eq!(round_sig(0., 2), 0.);
    assert_eq!(
        (round_sig(125., 2), round_sig(-125., 2), round_sig(0.125, 2)),
        (130., -130., 0.13),
        "a tie goes away from zero"
    );
    assert_eq!(round_sig(1.005, 3), 1., "1.005 is a hair under the tie, as toPrecision reads it");
    assert_eq!(round_sig(1e6, 2), 1e6);
    assert_eq!(deform_label(0.), "0x");
    assert_eq!(deform_label(42.37), "42x");
}

#[test]
fn the_automatic_scale_bends_to_a_twentieth_of_the_size() {
    let positions = [0., 0., 0., 30., 40., 0.];
    let displacement = [0., 0., 0., 0., 0., 0.5];
    assert_eq!(auto_deform_scale(&positions, &displacement, 0.05), 5.);
    assert_eq!(auto_deform_scale(&positions, &[0.; 6], 0.05), 1.);
    assert_eq!(deform_slider_max(5.), 20.);
    assert_eq!(deform_slider_max(0.1), 1.);
}

#[test]
fn the_swing_peaks_half_way() {
    assert_eq!(swing_scale(0., 4.), 0.);
    assert!((swing_scale(SWING_PERIOD_MS / 2., 4.) - 4.).abs() < 1e-9);
    assert!((swing_scale(SWING_PERIOD_MS / 4., 4.) - 2.).abs() < 1e-9);
}

#[test]
fn a_mesh_needs_a_value_per_vertex() {
    let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
    let m = StressMesh::new(&positions, &[0, 1, 2], &[0., 1., 2.], &[], (0., 2.)).unwrap();
    assert_eq!(m.displacement, vec![[0.; 3]; 3]);
    assert_eq!(m.colors[0], [0., 0., 1.]);
    assert_eq!(m.colors[2], [1., 0., 0.]);
    assert!(StressMesh::new(&positions, &[0, 1, 2], &[0., 1.], &[], (0., 2.)).is_none());
    assert!(StressMesh::new(&positions, &[0, 1, 3], &[0., 1., 2.], &[], (0., 2.)).is_none());
}

#[test]
fn a_held_pose_stays_put() {
    let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
    let mesh = Arc::new(StressMesh::new(&positions, &[0, 1, 2], &[0.; 3], &[], (0., 0.)).unwrap());
    let still = Shown { body: "b".into(), mesh: mesh.clone(), scale: 3., phase: REST_PHASE, playing: None };
    assert_eq!(still.pose(), 3.);
    let held = Shown { phase: SWING_PERIOD_MS / 4., ..still };
    assert!((held.pose() - 1.5).abs() < 1e-9);
}

#[test]
fn a_mesh_needs_a_whole_triangle() {
    let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
    assert!(StressMesh::new(&positions, &[0, 1], &[0., 1., 2.], &[], (0., 2.)).is_none());
}

#[test]
fn the_overlay_shows_through_as_the_bodies_do() {
    use super::super::look::{Faces, Look, XRAY_OPACITY};
    let look = |faces| Look { faces, ..Look::default() };
    assert_eq!(opacity(look(Faces::Solid)), 1.);
    assert_eq!(opacity(look(Faces::SeeThrough(0.35))), 0.35);
    assert_eq!(opacity(look(Faces::Hidden)), XRAY_OPACITY);
}

#[test]
fn a_refined_mesh_colours_its_drawn_vertices_and_keeps_the_engines() {
    let positions = [0., 0., 0., 10., 0., 0., 10., 10., 0., 0., 10., 0.];
    let m = StressMesh::refined(&positions, &[0, 1, 2, 0, 2, 3], &[], &[0., 10., 10., 0.], &[], (0., 10.)).unwrap();
    assert_eq!(m.indices.len() / 3, 32);
    assert_eq!(m.positions.len(), m.colors.len());
    assert_eq!(m.positions.len(), m.displacement.len());
    assert_eq!(m.engine.positions.len(), 4);
    assert_eq!(m.engine.values, vec![0., 10., 10., 0.]);
    assert!(!m.moves);
}

#[test]
fn the_status_counts_the_stress_surface_in_place_of_its_body() {
    let mesh = StressMesh::new(
        &[0., 0., 0., 1., 0., 0., 0., 1., 0., 1., 1., 0.],
        &[0, 1, 2, 1, 3, 2],
        &[1.; 4],
        &[],
        (0., 1.),
    )
    .unwrap();
    assert_eq!(drawn_triangles(10, Some(&mesh)), 12);
    assert_eq!(drawn_triangles(0, Some(&mesh)), 2);
    assert_eq!(drawn_triangles(7, None), 7);
}

#[test]
fn the_status_counts_the_refined_triangles_drawn_not_the_engines() {
    let positions = [0., 0., 0., 10., 0., 0., 10., 10., 0., 0., 10., 0.];
    let m = StressMesh::refined(&positions, &[0, 1, 2, 0, 2, 3], &[], &[0., 10., 10., 0.], &[], (0., 10.)).unwrap();
    assert_eq!(m.engine.indices.len() / 3, 2);
    assert_eq!(drawn_triangles(5, Some(&m)), 5 + 32);
}
