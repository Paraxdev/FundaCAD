use fundacad_tracer::bsdf::{fresnel, g1, refracted_cos, walk_coefficients};

#[test]
fn fresnel_is_a_fraction_and_four_percent_at_normal_glass() {
    for i in 0..=100 {
        let c = i as f32 / 100.0;
        for eta in [1.0 / 1.5, 1.0 / 1.33, 1.5, 1.0 / 2.42] {
            let r = fresnel(c, eta);
            assert!((0.0..=1.0).contains(&r), "{c} {eta} {r}");
        }
    }
    assert!((fresnel(1.0, 1.0 / 1.5) - 0.04).abs() < 1e-4);
    assert!(fresnel(1.0, 1.0).abs() < 1e-7);
}

#[test]
fn fresnel_is_the_same_from_both_sides() {
    for i in 1..=100 {
        let ci = i as f32 / 100.0;
        let eta = 1.0 / 1.5;
        let ct = refracted_cos(ci, eta).unwrap();
        assert!((fresnel(ci, eta) - fresnel(ct, 1.0 / eta)).abs() < 1e-4, "{ci}");
    }
}

#[test]
fn inside_glass_past_the_critical_angle_reflects_everything() {
    let eta = 1.5;
    let critical = (1.0f32 / eta).asin().cos();
    assert_eq!(fresnel(critical - 0.01, eta), 1.0);
    assert!(refracted_cos(critical - 0.01, eta).is_none());
    assert!(fresnel(critical + 0.01, eta) < 1.0);
    assert!(refracted_cos(1.0, eta).is_some());
}

#[test]
fn the_masking_weight_never_adds_energy() {
    for i in 0..=50 {
        let c = i as f32 / 50.0;
        for a in [1e-4, 0.01, 0.1, 0.25, 0.5, 1.0] {
            let w = g1(c, a);
            assert!((0.0..=1.0 + 1e-6).contains(&w), "{c} {a} {w}");
        }
    }
    assert!((g1(1.0, 0.3) - 1.0).abs() < 1e-6);
    assert!(g1(0.9, 1e-4) > 0.999);
}

#[test]
fn the_walk_keeps_light_for_a_white_surface_and_loses_it_for_a_dark_one() {
    let (white, st) = walk_coefficients([0.95, 0.5, 0.05], [1.0, 1.0, 2.0]);
    assert!(white[0] > 0.99 && white[0] < 1.0);
    assert!(white[1] > white[2]);
    assert!(white[2] > 0.0);
    assert!(st[2] < st[1]);
    let (dark, _) = walk_coefficients([0.0; 3], [1.0; 3]);
    assert_eq!(dark, [0.0; 3]);
    for i in 0..=20 {
        let a = i as f32 / 20.0;
        let (lo, _) = walk_coefficients([a; 3], [1.0; 3]);
        let (hi, _) = walk_coefficients([(a + 0.01).min(1.0); 3], [1.0; 3]);
        assert!(hi[0] >= lo[0], "the albedo map rises at {a}");
    }
}
