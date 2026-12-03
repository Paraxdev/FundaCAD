use glam::{Vec2, Vec3};

use super::super::camera::Camera;
use super::super::display::set_sketch_flat;
use super::*;

const TINY: Box3 = (Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0));
const BIG: Box3 = (Vec3::new(5.0, -1000.0, -500.0), Vec3::new(2005.0, 1000.0, 500.0));

fn ndc_z(cam: &Camera, p: Vec3) -> f32 {
    (cam.projection(1.5) * cam.view()).project_point3(p).z
}

/// The world depth one step of a 24 bit depth buffer spans at `p`.
fn depth_step(cam: &Camera, p: Vec3) -> f32 {
    let fwd = (cam.target - cam.eye()).normalize();
    let dz = cam.depth(p) * 1e-3;
    let slope = (ndc_z(cam, p + fwd * dz) - ndc_z(cam, p)) / dz;
    2f32.powi(-24) / slope
}

#[test]
fn the_planes_take_fundacad_1s_numbers() {
    assert_eq!(persp_near(2000.0, 0.0), 0.1);
    assert_eq!(persp_near(1.0, 0.0), 0.05);
    assert_eq!(persp_near(1e-3, 0.0), 1e-4);
    assert_eq!(persp_near(2000.0, 1500.0), 20.0, "out toward the model, a hundredth of the pivot distance at most");
    assert_eq!(persp_near(2000.0, 30.0), 15.0, "half the gap");
    assert_eq!(persp_far(100.0), 10000.0);
    assert_eq!(persp_far(5000.0), 40000.0);
    let (near, far) = persp_clip(100.0, 50.0, 20000.0);
    assert_eq!(near, 1.0);
    assert!((far - 21000.0).abs() < 0.01, "far never cuts the content: {far}");
    assert_eq!(persp_clip(100.0, f32::NAN, f32::NAN), (0.1, 10000.0));
    assert_eq!(ortho_clip(100.0, -500.0, 300.0), (-10000.0, 10000.0));
    assert_eq!(ortho_clip(1000.0, -50000.0, 40000.0), (-50300.0, 40300.0));
}

#[test]
fn near_goes_by_the_parts_not_their_union_box() {
    let cam = Camera { target: Vec3::new(1000.0, 0.0, 0.0), distance: 600.0, ..Default::default() };
    let far_part = (Vec3::new(900.0, -50.0, -50.0), Vec3::new(1100.0, 50.0, 50.0));
    let back = cam.eye() + (cam.eye() - cam.target).normalize() * 10.0;
    let behind = (back - Vec3::ONE, back + Vec3::ONE);
    let seen = seen_near_depth(&cam, 1.5, 45f32.to_radians(), &[far_part, behind]);
    let (lo, _) = depth_range(&cam, Some((behind.0.min(far_part.0), behind.1.max(far_part.1))));
    assert!(lo < 0.0, "the union reaches behind the eye");
    assert!(seen > 400.0 && seen < 600.0, "the part in sight sets it: {seen}");
}

#[test]
fn a_box_around_the_eye_puts_near_at_the_eye() {
    let cam = Camera { target: Vec3::ZERO, distance: 50.0, ..Default::default() };
    let around = (cam.eye() - Vec3::splat(10.0), cam.eye() + Vec3::splat(10.0));
    assert_eq!(seen_near_depth(&cam, 1.5, 45f32.to_radians(), &[around]), 0.0);
}

#[test]
fn a_zoom_onto_a_near_part_leaves_the_far_one_drawn() {
    set_sketch_flat(false);
    set_boxes(vec![TINY, BIG]);
    let cam = Camera { target: Vec3::splat(0.5), distance: 4.0, ..Default::default() };
    let far = corners(BIG).max_by(|a, b| cam.depth(*a).total_cmp(&cam.depth(*b))).unwrap();
    assert!(cam.depth(far) > cam.distance * 100.0, "the old fixed far plane cut this corner");
    let z = ndc_z(&cam, far);
    assert!(z > 0.0 && z < 1.0, "{z}");
    assert!(ndc_z(&cam, Vec3::splat(0.5)) > 0.0, "the tiny part is past near");
    assert!(depth_step(&cam, Vec3::splat(0.5)) < 1e-4, "{}", depth_step(&cam, Vec3::splat(0.5)));
}

#[test]
fn a_tiny_part_beside_a_big_one_keeps_its_depth_apart() {
    set_sketch_flat(false);
    set_boxes(vec![TINY, BIG]);
    let mut cam = Camera::default();
    assert!(cam.fit_box(BIG.0.min(TINY.0), BIG.1.max(TINY.1), 1.5));
    let step = depth_step(&cam, Vec3::splat(0.5));
    assert!(step < 0.05, "a 1 mm part spans twenty depth steps or more: {step}");
    for c in corners(BIG).chain(corners(TINY)) {
        let z = ndc_z(&cam, c);
        assert!(z > 0.0 && z < 1.0, "{c} at {z}");
    }
}

#[test]
fn rays_start_before_the_content_and_reach_the_far_side() {
    set_boxes(vec![TINY, BIG]);
    let size = Vec2::new(900.0, 600.0);
    for ortho in [false, true] {
        set_sketch_flat(ortho);
        let cam = Camera { target: Vec3::splat(0.5), distance: 4.0, ..Default::default() };
        let near = if ortho { -ortho_ray_back(&cam, 1.5) } else { planes(&cam, 1.5, false).0 };
        let ndc = Vec2::new(0.3, -0.4);
        let (o, d) = cam.ray(ndc, 1.5);
        assert!((cam.depth(o) - near).abs() < 1e-3 * near.abs().max(1.0), "{ortho}: {} vs {near}", cam.depth(o));
        let px = Vec2::new((ndc.x + 1.0) * 0.5 * size.x, (1.0 - ndc.y) * 0.5 * size.y);
        let at = cam.pixel(o + d * 3000.0, size).unwrap();
        assert!(at.abs_diff_eq(px, 0.05), "{ortho}: {at} vs {px}");
    }
    set_sketch_flat(true);
    let cam = Camera { target: Vec3::new(3000.0, 0.0, 0.0), distance: 4.0, ..Default::default() };
    assert!(cam.depth(cam.ray(Vec2::ZERO, 1.5).0) < cam.depth(BIG.0.min(TINY.0)), "ortho sees content behind the eye");
    set_sketch_flat(false);
}

#[test]
fn an_ortho_pick_reaches_a_plane_drawn_behind_the_content() {
    set_boxes(vec![TINY]);
    set_sketch_flat(true);
    let cam = Camera { target: Vec3::splat(0.5), distance: 4.0, ..Default::default() };
    let (near, _) = planes(&cam, 1.5, true);
    let plane_depth = -50.0;
    assert!(plane_depth > near, "drawn");
    let (o, _) = cam.ray(Vec2::new(0.2, 0.1), 1.5);
    assert!(cam.depth(o) < plane_depth, "picked: the ray starts at {}", cam.depth(o));
    assert!(cam.depth(o) >= near - 1e-3, "never before the near plane");
    let tiny = Camera { distance: 2e-3, ..cam };
    let back = -tiny.depth(tiny.ray(Vec2::ZERO, 1.5).0);
    assert!(back <= ortho_back(&tiny).max(0.2) * 1.001, "a tiny view keeps its ray short: {back}");
    set_sketch_flat(false);
}

/// The world distance the shaders' 2e-5 clip space nudge moves a point at the target toward the eye.
fn nudge(cam: &Camera, ortho: bool) -> f64 {
    let m = (cam.projection(1.5) * cam.view()).as_dmat4();
    let fwd = (cam.target - cam.eye()).normalize().as_dvec3();
    let t = cam.target.as_dvec3();
    let dz = f64::from(cam.distance) * 1e-4;
    let slope = (m.project_point3(t + fwd * dz).z - m.project_point3(t - fwd * dz).z) / (2.0 * dz);
    2e-5 * f64::from(depth_bias(cam, 1.5, ortho)) / slope
}

#[test]
fn the_depth_nudge_keeps_its_world_size_on_fitted_planes() {
    for (ortho, boxes, distance) in
        [(true, vec![TINY], 10.0), (true, vec![], 1.0), (false, vec![], 1000.0), (false, vec![TINY], 3.0)]
    {
        set_boxes(boxes);
        set_sketch_flat(ortho);
        let cam = Camera { target: Vec3::splat(0.5), distance, ..Default::default() };
        let want = if ortho { 4e-3 } else { 2e-3 } * f64::from(distance);
        let got = nudge(&cam, ortho);
        assert!((got - want).abs() < want * 0.05, "{ortho} at {distance}: {got} vs {want}");
    }
    set_sketch_flat(false);
}

/// Content boxes for one test, emptied again when it ends, so the limits they set do not reach the next test on
/// the same thread.
pub(crate) struct Boxes;

impl Boxes {
    pub(crate) fn set(parts: Vec<Box3>) -> Self {
        set_boxes(parts);
        Boxes
    }
}

impl Drop for Boxes {
    fn drop(&mut self) {
        set_boxes(Vec::new());
    }
}

fn close(got: &[f32], want: &[f32]) -> bool {
    got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g / w - 1.0).abs() < 1e-6)
}

#[test]
fn the_zoom_out_ceiling_takes_fundacad_1s_numbers() {
    let radii = [0.0, f32::NAN, -3.0, f32::INFINITY, 1.0, 2.0, 2.4, 86.60254, 4e4, 1e5, 1e6];
    let got: Vec<f32> = radii.iter().map(|&r| max_view_half_height(r)).collect();
    let want = [5000.0, 5000.0, 5000.0, 5000.0, 50.0, 50.0, 60.0, 2165.0635, 1e6, 1.2e6, 1.2e7];
    assert!(close(&got, &want), "{got:?}");
}

#[test]
fn the_greatest_distance_follows_the_content_ball_and_forgets_it() {
    let t = super::super::camera::half_tan();
    let cube = (Vec3::new(30.0, -70.0, 12.0), Vec3::new(130.0, 30.0, 112.0));
    let mut got = vec![max_distance()];
    {
        let _b = Boxes::set(vec![cube]);
        got.push(max_distance());
        set_boxes(vec![cube, (Vec3::new(-30.0, -40.0, 5.0), Vec3::new(-28.0, -37.0, 9.0)), TINY]);
        got.push(max_distance());
    }
    got.push(max_distance());
    let union = (Vec3::new(160.0, 100.0, 112.0)).length() * 0.5;
    let want = [5000.0 / t, 2165.0635 / t, union * 25.0 / t, 5000.0 / t];
    assert!(close(&got, &want), "{got:?} vs {want:?}");
}

#[test]
fn a_distance_is_clamped_to_the_content_limits_and_the_ceiling_wins() {
    let _b = Boxes::set(vec![(Vec3::new(30.0, -70.0, 12.0), Vec3::new(130.0, 30.0, 112.0))]);
    set_view_height(1000.0);
    let (lo, hi) = (min_distance(), max_distance());
    let got: Vec<f32> = [lo * 0.5, lo, 37.5, hi, hi * 1.01].iter().map(|&d| clamp_distance(d)).collect();
    assert_eq!(got, vec![lo, lo, 37.5, hi, hi]);
    // A 1 mm part 1e7 mm out: f32 steps there lift the floor over its 50 mm view.
    set_boxes(vec![(Vec3::new(1e7, 2e6, -3e6), Vec3::new(1e7 + 1.0, 2e6 + 1.0, -3e6 + 1.0))]);
    assert!(min_distance() > max_distance(), "{} {}", min_distance(), max_distance());
    assert_eq!(clamp_distance(1.0), max_distance());
}
