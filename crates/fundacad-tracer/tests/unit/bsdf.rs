use fundacad_tracer::bsdf::{
    fresnel, g1, hue_ior, hue_rgb, ray_eps, refracted_cos, walk_coefficients, walk_limits, walk_min_path,
    MOVING_WALK_STEPS, WALK_EPS_PATHS, WALK_MIN_SHARE, WALK_STEPS,
};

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
    let (white, st) = walk_coefficients([0.95, 0.5, 0.05], [1.0, 1.0, 2.0], 0.0);
    assert!(white[0] > 0.99 && white[0] < 1.0);
    assert!(white[1] > white[2]);
    assert!(white[2] > 0.0);
    assert!(st[2] < st[1]);
    let (dark, _) = walk_coefficients([0.0; 3], [1.0; 3], 0.0);
    assert_eq!(dark, [0.0; 3]);
    for i in 0..=20 {
        let a = i as f32 / 20.0;
        let (lo, _) = walk_coefficients([a; 3], [1.0; 3], 0.0);
        let (hi, _) = walk_coefficients([(a + 0.01).min(1.0); 3], [1.0; 3], 0.0);
        assert!(hi[0] >= lo[0], "the albedo map rises at {a}");
    }
}

#[test]
fn the_walk_limits_follow_the_scene_and_the_motion() {
    let b = Some([[0.0, 0.0, 0.0], [300.0, 400.0, 0.0]]);
    assert_eq!(walk_limits(false, b), (WALK_STEPS, 500.0));
    assert_eq!(walk_limits(true, b).0, MOVING_WALK_STEPS);
    const { assert!(MOVING_WALK_STEPS < WALK_STEPS) };
    assert_eq!(walk_limits(false, None).1, 0.0);
}

/// The walk of trace.wgsl inside a sphere of radius `r` from just under its top, answering the steps it took and
/// whether it ran out of them.
fn walk_in_sphere(
    r: f32,
    albedo: f32,
    radius: f32,
    min_path: f32,
    cap: u32,
    rnd: &mut impl FnMut() -> f32,
) -> (u32, bool) {
    let (alb, st) = walk_coefficients([albedo; 3], [radius; 3], min_path);
    let mut o = [0.0, 0.0, r * (1.0 - 1e-4)];
    let mut d = [0.0f32, 0.0, -1.0];
    let mut thr = 1.0f32;
    for k in 0..cap {
        let t = -(1.0 - rnd()).max(1e-12).ln() / st[0];
        let p = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
        if p.iter().map(|x| x * x).sum::<f32>() >= r * r {
            return (k + 1, false);
        }
        o = p;
        thr *= alb[0];
        let z = 1.0 - 2.0 * rnd();
        let ph = std::f32::consts::TAU * rnd();
        let s = (1.0 - z * z).max(0.0).sqrt();
        d = [s * ph.cos(), s * ph.sin(), z];
        if k >= 16 {
            let q = thr.clamp(0.05, 0.98);
            if rnd() > q {
                return (k + 1, false);
            }
            thr /= q;
        }
    }
    (cap, true)
}

#[test]
fn a_tiny_radius_on_a_big_part_stays_within_the_step_budget() {
    let mut state = 0x9e37_79b9u32;
    let mut rnd = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state >> 8) as f32 / (1u32 << 24) as f32
    };
    // The app's default radius, 0.005 mm in blue, on a 60 mm ball in a 200 mm scene.
    let (cap, diag) = walk_limits(false, Some([[-100.0; 3], [100.0; 3]]));
    let min_path = walk_min_path(diag, [0.0, 0.0, 30.0]);
    let (_, st) = walk_coefficients([0.98; 3], [0.005; 3], min_path);
    assert!(1.0 / st[0] >= min_path, "the free path is held to the scene's scale");
    let n = 4000;
    let (mut steps, mut capped) = (0, 0);
    for _ in 0..n {
        let (k, c) = walk_in_sphere(30.0, 0.98, 0.005, min_path, cap, &mut rnd);
        assert!(k <= cap);
        steps += k;
        capped += c as u32;
    }
    let mean = steps as f32 / n as f32;
    assert!(mean < 24.0, "mean steps {mean}");
    assert!((capped as f32) < 0.1 * n as f32, "{capped} of {n} walks ran out of steps");
    let (moving, _) = walk_limits(true, None);
    let worst: u32 = (0..n).map(|_| walk_in_sphere(30.0, 0.98, 0.005, min_path, moving, &mut rnd).0).max().unwrap();
    assert!(worst <= MOVING_WALK_STEPS);
}

#[test]
fn the_shortest_free_path_spans_a_few_ray_offsets_far_from_the_origin() {
    assert_eq!(walk_min_path(500.0, [0.0; 3]), 500.0 * WALK_MIN_SHARE);
    let far = [2.0e5, 0.0, -1.0];
    assert_eq!(ray_eps(far), 20.0);
    assert_eq!(walk_min_path(500.0, far), WALK_EPS_PATHS * 20.0);
}

#[test]
fn the_hues_of_a_dispersed_path_add_to_white_and_leave_no_gap() {
    let n = 4000;
    let mut sum = [0.0f64; 3];
    let mut last = -1.0f32;
    for i in 0..n {
        let c = hue_rgb((i as f32 + 0.5) / n as f32);
        for k in 0..3 {
            sum[k] += c[k] as f64 / n as f64;
        }
        let hi = c.iter().copied().fold(0.0, f32::max);
        let angle = if c[2] == 0.0 { 60.0 + 60.0 * (c[1] - c[0]) / hi } else { 180.0 + 60.0 * (c[2] - c[1]) / hi };
        assert!(angle >= last && (last < 0.0 || angle - last < 1.0), "hue jumps from {last} to {angle} at {i}");
        last = angle;
    }
    assert!(sum.iter().all(|s| (s - 1.0).abs() < 1e-4), "{sum:?}");
    assert!(last > 239.0, "it ends at {last}");
    let ends = [0.0, 0.5, 1.0].map(|h| hue_ior(1.5, 8.0, h));
    assert!(ends.iter().zip([1.4, 1.5, 1.6]).all(|(a, b)| (a - b).abs() < 1e-6), "{ends:?}");
}
