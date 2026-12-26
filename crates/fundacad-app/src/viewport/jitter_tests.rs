use super::*;

#[test]
fn the_first_offset_is_the_plain_frame() {
    assert_eq!(offset(0), Vec2::ZERO);
}

#[test]
fn the_offsets_stay_within_half_a_pixel_and_never_repeat() {
    let all: Vec<_> = (0..FRAMES).map(offset).collect();
    assert!(all.iter().all(|o| o.x.abs() <= 0.5 && o.y.abs() <= 0.5), "{all:?}");
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            assert!(a.distance(*b) > 1e-4, "{a} repeats");
        }
    }
}

#[test]
fn the_offsets_centre_on_the_pixel() {
    let mean = (0..FRAMES).map(offset).sum::<Vec2>() / FRAMES as f32;
    assert!(mean.length() < 0.05, "{mean}");
}

#[test]
fn a_jittered_matrix_moves_a_point_by_the_offset_in_pixels() {
    let view_proj =
        Mat4::perspective_rh(1.0, 1.5, 0.1, 100.0) * Mat4::look_at_rh(Vec3::new(0.0, -5.0, 2.0), Vec3::ZERO, Vec3::Z);
    let size = (300, 200);
    let to_pixels = |m: Mat4, p: Vec3| {
        let c = m.project_point3(p);
        Vec2::new((c.x * 0.5 + 0.5) * size.0 as f32, (0.5 - c.y * 0.5) * size.1 as f32)
    };
    let p = Vec3::new(0.3, 0.2, 0.4);
    let moved = to_pixels(jittered(view_proj, Vec2::new(0.25, -0.5), size), p) - to_pixels(view_proj, p);
    assert!(moved.distance(Vec2::new(0.25, -0.5)) < 1e-3, "{moved}");
}

#[test]
fn the_count_starts_over_when_the_view_changes_and_stops_at_the_last_frame() {
    let mut c = Counter::default();
    assert!(!c.converging());
    assert_eq!(c.step(true), Some(0), "the first frame starts the count, same view or not");
    assert_eq!(c.step(true), Some(1));
    assert_eq!(c.step(true), Some(2));
    assert_eq!(c.step(false), Some(0));
    for n in 1..FRAMES {
        assert!(c.converging());
        assert_eq!(c.step(true), Some(n));
    }
    assert!(!c.converging());
    assert_eq!(c.step(true), None);
    assert_eq!(c.step(false), Some(0));
    c.reset();
    assert!(!c.converging());
}

#[test]
fn the_accumulation_shader_validates() {
    use gpui_wgpu::wgpu::naga;
    let module = naga::front::wgsl::parse_str(include_str!("jitter.wgsl")).expect("parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .expect("validates");
}
