use super::*;
use crate::gpu::pipelines::{Draws, Extras};
use crate::gpu::Estimator;
use crate::{decode_mesh, BodyDesc, Camera, Quality, TracerOptions};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn a_software_band_follows_the_dispatch_time() {
    assert_eq!(adapt_rows(272, 1920, 1080, ms(30), ms(10), MIN_BAND_PATHS), 96);
    assert_eq!(adapt_rows(96, 1920, 1080, ms(10), ms(10), MIN_BAND_PATHS), 96);
    assert_eq!(adapt_rows(96, 1920, 1080, ms(1), ms(10), MIN_BAND_PATHS), 192);
    assert_eq!(adapt_rows(1080, 1920, 1080, ms(1), ms(10), MIN_BAND_PATHS), 1080);
    assert_eq!(adapt_rows(100, 1920, 1080, Duration::ZERO, ms(10), MIN_BAND_PATHS), 200);
    // 65536 paths at 1920 wide is 34 rows, 40 on the workgroup grid.
    assert_eq!(adapt_rows(48, 1920, 1080, ms(400), ms(10), MIN_BAND_PATHS), 40);
    assert_eq!(adapt_rows(8, 64, 48, ms(400), ms(10), MIN_BAND_PATHS), 48);
}

#[test]
fn a_card_too_slow_for_the_smallest_band_gets_smaller_ones() {
    let next = |rows, took| adapt_rows(rows, 1920, 1080, took, ms(10), MIN_BAND_PATHS);
    assert_eq!(next(40, ms(560)), 40, "34 rows take under half a second");
    assert_eq!(next(40, ms(1000)), 16);
    assert_eq!(next(16, ms(400)), 8, "it stays small while a full band would be too long");
    assert_eq!(next(8, ms(20)), 40, "the wait is over");
}

#[test]
fn a_saved_picture_keeps_the_small_band_of_a_slow_card() {
    use crate::gpu::picture::first_band_paths;
    let rows = adapt_rows(16, 1920, 1080, ms(400), ms(10), MIN_BAND_PATHS);
    assert_eq!(first_band_paths(rows, 1920, 1080, MIN_BAND_PATHS), 8 * 1920);
    assert_eq!(first_band_paths(64, 96, 64, MIN_BAND_PATHS), 65536);
    assert_eq!(first_band_paths(64, 96, 64, CPU_MIN_BAND_PATHS), 6144);
    assert_eq!(first_band_paths(128, 1920, 1080, MIN_BAND_PATHS), 128 * 1920);
}

#[test]
fn a_coarse_picture_needs_two_bands_and_a_sample_timed_at_40_ms_or_more() {
    let cases = [
        (0, 48, None),
        (16, 31, None),
        (16, 32, None),
        (16, 48, None),
        (16, 31, Some(ms(500))),
        (16, 48, Some(ms(40) - Duration::from_nanos(1))),
        (16, 48, Some(ms(40))),
        (8, 1080, Some(ms(1000))),
    ];
    assert_eq!(
        cases.map(|(rows, height, cost)| coarse_block(rows, height, cost)),
        [None, None, Some(2), Some(2), None, None, Some(2), Some(8)]
    );
}

/// The floor keeps a band at 104 rows of 360 however long it takes, so only the time tells these two apart.
#[test]
fn a_small_canvas_on_a_slow_adapter_keeps_its_coarse_picture() {
    let rows = adapt_rows(104, 640, 360, ms(50), ms(10), MIN_BAND_PATHS);
    assert_eq!(rows, 104);
    assert_eq!(coarse_block(rows, 360, Some(ms(175))), Some(2));
    assert_eq!(coarse_block(rows, 360, Some(ms(15))), None);
}

fn quad_frame(key: &str) -> Vec<u8> {
    let head = format!(r#"{{"key":"{key}","vertices":4,"indices":6,"normals":true}}"#);
    let mut b = (head.len() as u32).to_le_bytes().to_vec();
    b.extend_from_slice(head.as_bytes());
    b.resize(b.len().next_multiple_of(4), 0);
    let p = [-5f32, -5., 0., 5., -5., 0., 5., 5., 0., -5., 5., 0.];
    let n = [0f32, 0., 1.].repeat(4);
    p.iter().chain(&n).for_each(|f| b.extend_from_slice(&f.to_le_bytes()));
    [0u32, 1, 2, 0, 2, 3].iter().for_each(|i| b.extend_from_slice(&i.to_le_bytes()));
    b
}

fn camera(x: f32) -> Camera {
    serde_json::from_value(serde_json::json!({ "eye": [x, -8, 6], "target": [x, 0, 0], "up": [0, 0, 1], "fov": 50 }))
        .unwrap()
}

fn new_look() -> crate::Look {
    serde_json::from_str(r#"{"sunDir":[0.3,-0.4,1],"sunColor":[3,3,3]}"#).unwrap()
}

/// A finished sample of a quad, 64 by 48.
fn traced_quad() -> Option<Tracer> {
    let Ok(mut s) = Tracer::new(TracerOptions { software: true, ..Default::default() }) else {
        eprintln!("skipped: no adapter");
        return None;
    };
    let bodies: Vec<BodyDesc> = serde_json::from_str(
        r#"[{"id":"body1","key":"body1:e1:7:0:0","matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],
             "materials":[{"color":[0.8,0.2,0.2],"roughness":0.4}]}]"#,
    )
    .unwrap();
    s.set_bodies(bodies);
    let (key, mesh) = decode_mesh(&quad_frame("body1:e1:7:0:0")).unwrap();
    s.add_mesh(&key, mesh);
    s.set_camera(camera(0.0));
    s.set_cap(4096);
    s.frame(64, 48, ms(12));
    Some(s)
}

#[test]
fn a_restart_of_three_bands_goes_by_the_time_of_its_sample() {
    let Some(mut s) = traced_quad() else { return };
    s.set_camera(camera(0.5));
    s.set_frame_budget(64 * 16);
    s.sample_cost = Some(ms(20));
    assert_eq!(s.advance(64, 48, Duration::ZERO), None, "a short sample comes soon enough");
    assert_eq!(s.frame(64, 48, ms(12))[3], 255);

    s.set_camera(camera(1.0));
    s.set_frame_budget(64 * 16);
    s.sample_cost = Some(ms(200));
    let px = s.advance(64, 48, Duration::ZERO).expect("a long sample has a picture first");
    assert_eq!(px[3], COARSE_ALPHA);
    assert_eq!(s.sample_cost, Some(ms(200)), "a coarse pass is no whole sample");
}

#[test]
fn a_scene_change_forgets_the_time_and_a_camera_keeps_it() {
    let Some(mut s) = traced_quad() else { return };
    s.sample_cost = Some(ms(20));
    s.set_camera(camera(0.5));
    assert_eq!(s.sample_cost, Some(ms(20)), "a camera is the same scene");

    s.set_frame_budget(64 * 8);
    assert_eq!(s.sample_cost, Some(ms(20)), "a budget changes the bands, not what they add up to");

    s.set_moving(true);
    assert_eq!(s.sample_cost, None, "moving has its own time");
    s.sample_cost = Some(ms(5));
    s.set_moving(false);
    assert_eq!(s.sample_cost, Some(ms(20)), "the still time is kept across moving");
    s.set_moving(true);
    assert_eq!(s.sample_cost, Some(ms(5)), "and the moving one");
    s.set_moving(false);

    s.set_look(new_look());
    assert_eq!(s.sample_cost, None, "a look");
    s.set_moving(true);
    assert_eq!(s.sample_cost, None, "a look forgets the moving time too");
    s.set_moving(false);

    s.sample_cost = Some(ms(20));
    s.set_estimator(Estimator::Nee);
    assert_eq!(s.sample_cost, None, "an estimator");

    s.sample_cost = Some(ms(20));
    s.set_environment(None);
    assert_eq!(s.sample_cost, None, "an environment");

    s.sample_cost = Some(ms(20));
    s.set_bodies(vec![]);
    s.apply();
    assert_eq!(s.sample_cost, None, "a scene commit");

    s.sample_cost = Some(ms(20));
    s.resize(32, 24);
    assert_eq!(s.sample_cost, None, "a size");
}

#[test]
fn the_first_sample_after_a_scene_change_has_its_coarse_picture() {
    let Some(mut s) = traced_quad() else { return };
    s.sample_cost = Some(ms(20));
    s.set_look(new_look());
    s.rows = 16;
    let px = s.advance(64, 48, Duration::ZERO).expect("no time is known for the new scene");
    assert_eq!(px[3], COARSE_ALPHA);
}

#[test]
fn band_timing_uses_the_short_remainder_at_the_end_of_a_sample() {
    let Some(mut s) = traced_quad() else { return };
    s.set_camera(camera(0.5));
    s.set_cap(1);
    s.rows = 40;
    assert_eq!(s.step_rows(), 40);
    assert_eq!(s.step_rows(), 8);
    assert_eq!(s.step_rows(), 0);
}

#[test]
fn only_a_whole_sample_gives_the_time() {
    let Some(mut s) = traced_quad() else { return };
    s.sample_cost = Some(ms(60));
    s.spent = Duration::ZERO;
    s.row0 = 12;
    s.time_band(ms(5));
    assert_eq!((s.sample_cost, s.spent), (Some(ms(60)), ms(5)), "a quarter of the rows");
    s.row0 = 0;
    s.time_band(ms(25));
    assert_eq!((s.sample_cost, s.spent), (Some(ms(30)), Duration::ZERO), "a wrap ends the sample");
}

/// The top rows are often cheap sky, so a sample cut off there must not read as a short one.
#[test]
fn a_long_sample_cut_by_a_camera_keeps_its_coarse_picture() {
    let Some(mut s) = traced_quad() else { return };
    s.resize(64, 2400);
    s.set_frame_budget(64 * 8);
    s.sample_cost = Some(ms(60));
    assert!(s.trace_band(Duration::from_millis(12)));
    assert!(s.sample_under_way() && s.spent > Duration::ZERO, "row {} of 2400", s.row0);
    assert_eq!(s.sample_cost, Some(ms(60)));
    s.set_camera(camera(0.5));
    let px = s.advance(64, 2400, Duration::ZERO).expect("a long sample has a picture first");
    assert_eq!(px[3], COARSE_ALPHA);
}

#[test]
fn the_time_the_tracer_measures_goes_through_a_camera_into_the_gate() {
    let Some(mut s) = traced_quad() else { return };
    s.set_camera(camera(0.5));
    s.set_frame_budget(64 * 8);
    let start = Instant::now();
    s.frame(64, 48, ms(12));
    let wall = start.elapsed();
    let cost = s.sample_cost.expect("a whole sample was traced");
    assert!(cost > Duration::ZERO && cost <= wall, "{cost:?} of {wall:?}");

    s.set_camera(camera(1.0));
    s.set_frame_budget(64 * 8);
    assert_eq!(s.sample_cost, Some(cost));
    let first = s.advance(64, 48, Duration::ZERO).map(|px| px[3]);
    assert_eq!(first, (cost >= COARSE_MIN_SAMPLE).then_some(COARSE_ALPHA), "after a sample of {cost:?}");
}

#[test]
fn a_reset_drops_the_time_of_the_sample_under_way() {
    let Some(mut s) = traced_quad() else { return };
    s.spent = ms(9);
    s.set_camera(camera(0.5));
    assert_eq!(s.spent, Duration::ZERO);
}

#[test]
fn a_trace_times_its_sample() {
    let Some(s) = traced_quad() else { return };
    assert!(s.sample_cost.is_some_and(|c| c > Duration::ZERO), "{:?}", s.sample_cost);
    assert_eq!(s.spent, Duration::ZERO, "a finished sample leaves none under way");
}

#[test]
fn a_picture_leaves_the_viewport_its_time() {
    let Some(mut s) = traced_quad() else { return };
    s.sample_cost = Some(ms(20));
    s.spent = ms(3);
    s.picture(32, 32, 1, Quality::Off).unwrap();
    assert_eq!((s.sample_cost, s.spent), (Some(ms(20)), ms(3)));
}

#[test]
fn a_budget_read_past_its_end_is_spent_not_a_panic() {
    assert_eq!(time_left(ms(10), ms(4)), Some(ms(6)));
    assert_eq!(time_left(ms(10), ms(10)), None);
    assert_eq!(time_left(ms(10), ms(11)), None);
    assert_eq!(time_left(Duration::ZERO, ms(1)), None);
}

#[test]
fn smooth_glass_gets_the_kernel_for_rough_glass_while_a_graph_roughens_it() {
    let Some(mut s) = traced_quad() else { return };
    let mut rich = |graph: Vec<[f32; 4]>| {
        let mut b: BodyDesc = serde_json::from_str(
            r#"{"id":"body1","key":"body1:e1:7:0:0","matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],
                "materials":[{"roughness":0,"transmission":1}]}"#,
        )
        .unwrap();
        b.materials[0].graph = graph;
        s.set_bodies(vec![b]);
        s.apply();
        s.pipes.extras().rich
    };
    let into = |sink: f32| {
        let noise = [[2.0, 0.0, 0.0, 0.0], [1.5, 2.0, 0.5, 0.0]];
        vec![[2.0, 0.0, 0.0, 0.0], noise[0], noise[1], [sink, 11.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [1.0; 4]]
    };
    let (none, color, roughness, removed) = (rich(vec![]), rich(into(20.0)), rich(into(21.0)), rich(vec![]));
    assert!(roughness);
    assert!(s.cpu || !none && !color && !removed, "{none} {color} {removed}");
}

#[test]
fn a_kernel_is_built_once_and_its_time_told_once() {
    let Some(mut s) = traced_quad() else { return };
    let body = |material: &str| -> BodyDesc {
        serde_json::from_str(&format!(
            r#"{{"id":"body1","key":"body1:e1:7:0:0","matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],"materials":[{material}]}}"#,
        ))
        .unwrap()
    };
    let (plain, frosted) = (body("{}"), body(r#"{"roughness":0.5,"transmission":1}"#));
    let need = crate::kernel_of(frosted.materials.iter());
    assert_ne!(need, crate::kernel_of(plain.materials.iter()));
    assert!(s.kernels()[0]);
    assert_eq!(s.kernels()[need], s.cpu);
    s.take_build_time();
    let mut built = |b: &BodyDesc| {
        s.set_bodies(vec![b.clone()]);
        s.apply();
        assert!(s.kernels()[crate::kernel_of(b.materials.iter())]);
        (!s.take_build_time().is_zero(), s.take_build_time().is_zero(), s.cpu)
    };
    let (first, told, cpu) = built(&frosted);
    assert!(told && first != cpu);
    assert!(!built(&plain).0 && !built(&frosted).0, "kept for the next time");
}

/// A wave moved by half its length swaps light and dark, which only the kernel with the vector ops can do.
#[test]
fn a_moved_pattern_and_a_set_normal_run_in_the_kernel_with_the_vector_ops() {
    let Some(mut s) = traced_quad() else { return };
    s.set_look(new_look());
    let mut show = |rows: &[[f32; 4]]| {
        let mut b: BodyDesc = serde_json::from_str(
            r#"{"id":"body1","key":"body1:e1:7:0:0","matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],"materials":[{}]}"#,
        )
        .unwrap();
        b.materials[0].graph = [&[[(rows.len() / 2) as f32, 0.0, 0.0, 0.0]], rows].concat();
        s.set_bodies(vec![b]);
        s.apply();
        s.reset();
        s.set_cap(16);
        while s.step() {}
        (s.pipes.extras().draws, s.resolve())
    };
    let wave = [[4.0, 0.0, 0.0, 0.0], [1.5, 0.0, 0.0, 0.0]];
    let color = [[20.0, 1.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]];
    let far = [[1.0, 2.0, 0.0, 0.0], [40.3, 17.1, 9.7, 0.0]];
    let at = |on: f32| [[30.0, 3.0, 2.0, 0.0], [on, 0.0, 0.0, 0.0]];
    let (plain, own) = show(&[wave, color].concat());
    assert_eq!(plain, Draws::Plain);
    let (full, moved) = show(&[far, at(1.0), wave, color].concat());
    assert!(full == Draws::Vectors && moved != own);
    let (full, back) = show(&[far, at(1.0), at(0.0), wave, color].concat());
    assert!(full == Draws::Vectors && back == own, "taken back, the pattern lies where it did");
    let up = [[1.0, 2.0, 0.0, 0.0], [0.0; 4]];
    let kept = [[37.0, 2.0, 2.0, 0.0], [0.0; 4]];
    let normal = [[24.0, 3.0, 2.0, 0.0], [0.0; 4]];
    let (full, unset) = show(&[wave, color, up, kept, normal].concat());
    assert!(full == Draws::Vectors && unset == own, "a direction of no length keeps the surface's own");
    let facing = [[16.0, 2.0, 0.0, 0.0], [0.0; 4]];
    let (plain, set) = show(&[wave, color, facing, normal].concat());
    assert!(plain == Draws::Plain && set == own, "a normal alone needs no vector ops: {plain:?}");
    let picture = [[14.0, 2.0, 0.0, 0.0], [2.0, 0.0, 0.0, 0.0]];
    let (pictured, _) = show(&[wave, color, picture, normal].concat());
    assert_eq!(pictured, Draws::Pictures, "a normal map draws in the kernel it always had");
    // Checks smaller than a pixel by far read as their mean, checks wider than the quad as one color.
    let checks = |width: f32| [[60.0, 0.0, 0.0, 3.0], [width, width, 0.0, 0.0]];
    let first = [[20.0, 1.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]];
    let (built, wide) = show(&[checks(2.0), first].concat());
    let (_, fine) = show(&[checks(1e-4), first].concat());
    assert!(built == Draws::Patterns && wide != fine && fine != own);
    let number = [[64.0, 0.0, 0.0, 0.0], [0.0; 4]];
    let (counted, _) = show(&[number, first].concat());
    assert_eq!(counted, Draws::Patterns);
}

/// The kernel without the Picture op shades every other program as the one with it does.
#[test]
fn the_picture_kernel_runs_for_a_picture_only_and_draws_the_rest_alike() {
    let Some(mut s) = traced_quad() else { return };
    assert_eq!(s.pipes.extras().draws, Draws::Plain);
    s.set_look(new_look());
    let show = |s: &mut Tracer, graph: Vec<[f32; 4]>| {
        let mut b: BodyDesc = serde_json::from_str(
            r#"{"id":"body1","key":"body1:e1:7:0:0","matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],"materials":[{}]}"#,
        )
        .unwrap();
        b.materials[0].graph = graph;
        s.set_bodies(vec![b]);
        s.apply();
    };
    let draw = |s: &mut Tracer| {
        s.reset();
        s.set_cap(16);
        while s.step() {}
        s.resolve()
    };
    let noise = [[2.0, 0.0, 0.0, 0.0], [1.5, 2.0, 0.5, 0.0]];
    let color = [[20.0, 1.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]];
    let bump = [[23.0, 1.0, 0.0, 0.0], [1.0, 3.0, 0.0, 0.0]];
    let flat = [vec![[2.0, 0.0, 0.0, 0.0]], noise.to_vec(), color.to_vec()].concat();
    let bumped = [vec![[3.0, 0.0, 0.0, 0.0]], noise.to_vec(), color.to_vec(), bump.to_vec()].concat();
    show(&mut s, flat);
    let without = draw(&mut s);
    show(&mut s, bumped);
    assert_eq!(s.pipes.extras().draws, Draws::Plain);
    let plain = draw(&mut s);
    let more = Extras { draws: Draws::Pictures, ..s.pipes.extras() };
    s.pipes.set_extras(&s.device, more);
    let other = draw(&mut s);
    let off =
        |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / a.len() as f64;
    assert!(off(&plain, &without) > 1.0, "the bump shows, {}", off(&plain, &without));
    assert!(off(&plain, &other) < 0.1, "{}", off(&plain, &other));

    let picture = [[1.0, 0.0, 0.0, 0.0], [14.0, 0.0, 0.0, 0.0], [2.0, 0.0, 0.0, 0.0]];
    show(&mut s, [picture.to_vec(), color.to_vec()].concat());
    assert_eq!(s.pipes.extras().draws, Draws::Pictures);

    let held_in = |dst: f32| {
        let noise = [[2.0, dst, 0.0, 0.0], noise[1]];
        let color = [[20.0, 23.0, dst, 0.0], color[1]];
        [vec![[2.0, 0.0, 0.0, 0.0]], noise.to_vec(), color.to_vec()].concat()
    };
    show(&mut s, held_in(10.0));
    assert_eq!(
        s.pipes.extras().draws,
        Draws::Plain,
        "the plain kernel holds 11 values beside the one the outputs write to"
    );
    let plain = draw(&mut s);
    show(&mut s, held_in(11.0));
    assert_eq!(s.pipes.extras().draws, Draws::Pictures, "a value past them needs the other kernel");
    let more = draw(&mut s);
    assert!(off(&plain, &more) < 0.1, "{}", off(&plain, &more));
}
