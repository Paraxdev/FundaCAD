use super::*;

fn view_proj(eye: Vec3) -> Mat4 {
    Mat4::perspective_rh(0.8, 1.6, 0.1, 100.0) * Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Z)
}

#[test]
fn ycocg_goes_there_and_back() {
    for c in [Vec3::ZERO, Vec3::ONE, Vec3::new(0.9, 0.2, 0.4), Vec3::new(0.0, 1.0, 0.3)] {
        assert!(rgb(ycocg(c)).distance(c) < 1e-6, "{c}");
    }
    assert!((ycocg(Vec3::splat(0.7)) - Vec3::new(0.7, 0.0, 0.0)).length() < 1e-6, "grey has no chroma");
}

#[test]
fn a_history_inside_the_box_is_kept_and_one_outside_lands_on_its_edge_toward_the_centre() {
    let (lo, hi) = (Vec3::new(0.2, -0.1, -0.1), Vec3::new(0.4, 0.1, 0.1));
    let inside = Vec3::new(0.3, 0.05, -0.02);
    assert_eq!(clip_box(inside, lo, hi), inside);
    let out = Vec3::new(0.9, 0.0, 0.0);
    let clipped = clip_box(out, lo, hi);
    assert!((clipped - Vec3::new(0.4, 0.0, 0.0)).length() < 1e-4, "{clipped}");
    let diagonal = clip_box(Vec3::new(0.3, 0.5, 0.0), lo, hi);
    assert!((diagonal.y - 0.1).abs() < 1e-4 && (diagonal.x - 0.3).abs() < 1e-4, "{diagonal}");
}

#[test]
fn the_box_narrows_to_the_deviations_and_never_passes_the_extremes() {
    let flat = [Vec3::splat(0.5); 9];
    let (lo, hi) = neighbourhood(&flat, GAMMA);
    assert!((hi - lo).length() < 1e-5, "{lo} {hi}");
    let mut taps = [Vec3::splat(0.5); 9];
    taps[4] = Vec3::ONE;
    let (lo, hi) = neighbourhood(&taps, GAMMA);
    let one = ycocg(Vec3::ONE);
    assert!(hi.x < one.x - 0.1, "one bright tap is an outlier the deviation clips {hi}");
    assert!(lo.x >= 0.5 - 1e-5, "{lo}");
}

#[test]
fn a_ghost_of_what_moved_away_is_clipped_to_this_frame() {
    let black = [Vec3::splat(0.05); 9];
    let out = resolve(Vec3::splat(0.05), &black, Some(Vec3::ONE));
    assert!(out.distance(Vec3::splat(0.05)) < 1e-3, "{out}");
}

#[test]
fn a_rejected_history_gives_this_frame_alone() {
    let now = Vec3::new(0.3, 0.6, 0.1);
    assert_eq!(resolve(now, &[now; 9], None), now);
}

#[test]
fn a_history_agreeing_with_its_neighbourhood_blends_at_alpha() {
    let taps = [
        Vec3::splat(0.2),
        Vec3::splat(0.6),
        Vec3::splat(0.4),
        Vec3::splat(0.4),
        Vec3::splat(0.4),
        Vec3::splat(0.3),
        Vec3::splat(0.5),
        Vec3::splat(0.4),
        Vec3::splat(0.4),
    ];
    let now = Vec3::splat(0.4);
    let history = Vec3::splat(0.45);
    let out = resolve(now, &taps, Some(history));
    assert!((out.x - (0.45 * (1.0 - ALPHA) + 0.4 * ALPHA)).abs() < 1e-5, "{out}");
}

#[test]
fn noise_on_a_steady_mean_averages_down_over_moving_frames() {
    // Frames alternating about 0.5 by 0.2, the neighbourhood as noisy as the pixel.
    let mut history = Vec3::splat(0.7);
    let mut worst = 0.0f32;
    for k in 0..60 {
        let v = if k % 2 == 0 { 0.7 } else { 0.3 };
        let taps = [
            Vec3::splat(0.3),
            Vec3::splat(0.7),
            Vec3::splat(0.3),
            Vec3::splat(0.7),
            Vec3::splat(v),
            Vec3::splat(0.3),
            Vec3::splat(0.7),
            Vec3::splat(0.3),
            Vec3::splat(0.7),
        ];
        history = resolve(Vec3::splat(v), &taps, Some(history));
        if k > 40 {
            worst = worst.max((history.x - 0.5).abs());
        }
    }
    assert!(worst < 0.03, "the history still swings {worst} after 40 frames");
}

#[test]
fn the_catmull_rom_weights_sum_to_one_and_pass_through_the_samples() {
    for f in [0.0, 0.1, 0.37, 0.5, 0.82, 0.999] {
        let sum: f32 = (0..4).map(|i| catmull_rom(f - (i as f32 - 1.0))).sum();
        assert!((sum - 1.0).abs() < 1e-5, "{f}: {sum}");
    }
    assert_eq!(catmull_rom(0.0), 1.0);
    assert!(catmull_rom(1.0).abs() < 1e-6 && catmull_rom(2.0).abs() < 1e-6);
}

#[test]
fn a_point_reprojects_to_where_the_last_view_drew_it() {
    let (a, b) = (view_proj(Vec3::new(4.0, -5.0, 3.0)), view_proj(Vec3::new(6.0, -2.0, 3.5)));
    let p = Vec3::new(0.3, -0.2, 0.5);
    let uv = reproject(a, p).expect("in view");
    let c = a.project_point3(p);
    assert!(uv.distance(Vec2::new(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5)) < 1e-5, "{uv}");
    assert!(reproject(b, p).is_some_and(|q| q.distance(uv) > 0.01), "the views differ");
    assert_eq!(reproject(a, Vec3::new(8.0, -10.0, 6.0)), None, "behind the eye");
    assert_eq!(reproject(a, Vec3::new(0.0, 0.0, 60.0)), None, "off the frame");
}

#[test]
fn a_floor_pixel_reprojects_through_the_floor_and_the_sky_through_the_far_plane() {
    let (now, before) = (view_proj(Vec3::new(4.0, -5.0, 3.0)), view_proj(Vec3::new(3.0, -5.5, 3.5)));
    let floor = Some([-0.5, 0.0, 0.0, 4.0]);
    let on = Vec3::new(0.8, 0.6, -0.5);
    let c = now.project_point3(on);
    let uv = Vec2::new(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5);
    let p = backdrop(now.inverse(), uv, floor);
    assert!(p.distance(on) < 1e-3, "{p}");
    let there = reproject(before, p).expect("in view");
    let want = before.project_point3(on);
    assert!(there.distance(Vec2::new(want.x * 0.5 + 0.5, 0.5 - want.y * 0.5)) < 1e-4);
    let sky = backdrop(now.inverse(), Vec2::new(0.5, 0.02), floor);
    assert!(sky.distance(Vec3::new(4.0, -5.0, 3.0)) > 50.0, "the far plane {sky}");
}

#[test]
fn the_same_point_matches_and_one_in_front_of_it_does_not() {
    let (n, v) = (Vec3::Z, Vec3::new(0.0, -0.6, 0.8).normalize());
    let here = Vec3::new(0.2, 0.1, 0.0);
    let pixel = 0.01;
    assert!(same_surface(here, n, v, here + Vec3::new(0.012, 0.0, 0.0), pixel), "within a pixel along the plane");
    assert!(!same_surface(here, n, v, here + Vec3::Z * 0.1, pixel), "a body that covered it");
    assert!(!same_surface(here, n, v, here + Vec3::X * 0.5, pixel), "a Move drag carried it away");
    let grazing = Vec3::new(0.0, -0.98, 0.2).normalize();
    assert!(same_surface(here, n, grazing, here + Vec3::Y * 0.1, pixel), "a pixel stretched over a grazing face");
}

#[test]
fn the_pixel_scale_is_one_pixel_at_the_points_depth() {
    let m = view_proj(Vec3::new(4.0, -5.0, 3.0));
    let height = 900.0;
    let p = Vec3::new(0.1, 0.2, 0.3);
    let w = (m * p.extend(1.0)).w;
    let up = Mat4::look_at_rh(Vec3::new(4.0, -5.0, 3.0), Vec3::ZERO, Vec3::Z).inverse().y_axis.truncate();
    let q = p + up * pixel_scale(m, height) * w;
    let dy = (m.project_point3(q).y - m.project_point3(p).y) * 0.5 * height;
    assert!((dy - 1.0).abs() < 0.01, "{dy}");
}

#[test]
fn moving_frames_turn_the_noise_and_jitter_and_never_take_the_plain_index() {
    let indices: Vec<_> = (0..2000).map(noise).collect();
    assert!(indices.iter().all(|&i| i > 0));
    assert!(indices.windows(2).all(|w| w[0] != w[1]));
    for s in 0..16 {
        let o = offset(s);
        assert!(o.x.abs() <= 0.5 && o.y.abs() <= 0.5 && o != Vec2::ZERO, "{o}");
    }
}

#[test]
fn a_still_view_after_moving_frames_goes_on_from_the_warm_frame() {
    let mut c = super::super::jitter::Counter::default();
    assert_eq!(c.step(false), Some(0));
    c.warm(WARM);
    assert!(c.converging());
    assert_eq!(c.step(true), Some(WARM));
    assert_eq!(c.step(false), Some(0), "a change the filter does not follow starts over");
}

#[test]
fn the_occlusion_turns_its_slices_across_moving_frames_only_when_asked() {
    use super::super::ao::{Accum, Key};
    let key = |x: f32| Key::new(Mat4::from_translation(Vec3::X * x), (8, 8), 1, Vec::new());
    let mut plain = Accum::default();
    let firsts: Vec<_> = (0..4).map(|k| plain.step(key(k as f32)).expect("fresh").1).collect();
    assert_eq!(firsts, [0, 0, 0, 0]);
    let mut spun = Accum::default();
    spun.spin = true;
    let firsts: Vec<_> = (0..4).map(|k| spun.step(key(k as f32)).expect("fresh")).collect();
    assert!(firsts.iter().all(|(w, _)| *w == 1.0), "each moving frame still replaces the occlusion");
    let turned: Vec<_> = firsts.iter().map(|f| f.1).collect();
    assert!(turned.windows(2).all(|w| w[0] != w[1]), "{turned:?}");
    let (_, a) = spun.step(key(3.0)).expect("still");
    assert_eq!(a, turned[3] + 1, "a still view counts on from there");
}

#[test]
fn the_filter_shader_validates() {
    use gpui_wgpu::wgpu::naga;
    let module =
        naga::front::wgsl::parse_str(concat!(include_str!("taa.wgsl"), include_str!("hdr.wgsl"))).expect("parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .expect("validates");
}

fn now<F: std::future::Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::yield_now();
    }
}

fn texture(device: &wgpu::Device, size: (u32, u32), format: wgpu::TextureFormat) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

struct Bench {
    taa: TaaGpu,
    scene: wgpu::TextureView,
    history: wgpu::TextureView,
    position: wgpu::TextureView,
    normal: wgpu::TextureView,
    view: View,
}

impl Bench {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, size: (u32, u32)) -> Option<Self> {
        let mut taa = TaaGpu::new(device)?;
        taa.resize(device, size, size);
        let position = texture(device, size, wgpu::TextureFormat::Rgba32Float);
        let mut pos = Vec::with_capacity((size.0 * size.1 * 4) as usize);
        for y in 0..size.1 {
            for x in 0..size.0 {
                let hit = (x + y) % 5 != 0;
                pos.extend([x as f32 * 0.01, y as f32 * 0.01, 0.0, f32::from(u8::from(hit))]);
            }
        }
        queue.write_texture(
            position.texture().as_image_copy(),
            bytemuck::cast_slice(&pos),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * 16), rows_per_image: None },
            position.texture().size(),
        );
        Some(Self {
            taa,
            scene: texture(device, size, wgpu::TextureFormat::Bgra8Unorm),
            history: super::super::jitter::AccumGpu::history(device, size),
            position,
            normal: texture(device, size, wgpu::TextureFormat::Rgba16Float),
            view: View {
                view_proj: view_proj(Vec3::new(4.0, -5.0, 3.0)),
                prev_view_proj: view_proj(Vec3::new(4.1, -4.9, 3.0)),
                eye: Vec3::new(4.0, -5.0, 3.0),
                axis: Vec3::Z,
                ortho: false,
                floor: Some([-0.5, 0.0, 0.0, 4.0]),
                size,
            },
        })
    }

    fn record(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder) {
        self.taa.keep_prepass(encoder, &self.position);
        let prepass = (&self.position, &self.normal);
        self.taa.resolve(device, queue, encoder, &self.view, &self.scene, &self.history, prepass);
    }
}

/// Builds the filter and records a resolve on every backend found, DX12 once with FXC and once with the compiler
/// wgpu picks itself.
#[test]
#[ignore = "needs a GPU"]
fn the_filter_builds_and_resolves_on_every_backend() {
    let mut ran = 0;
    for (backends, fxc) in [
        (wgpu::Backends::VULKAN, false),
        (wgpu::Backends::DX12, true),
        (wgpu::Backends::DX12, false),
        (wgpu::Backends::GL, false),
    ] {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        if fxc {
            desc.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
        }
        let instance = wgpu::Instance::new(desc);
        let Ok(adapter) = now(instance.request_adapter(&Default::default())) else { continue };
        let info = adapter.get_info();
        let Ok((device, queue)) = now(adapter.request_device(&Default::default())) else { continue };
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let bench = Bench::new(&device, &queue, (64, 48));
        if let Some(bench) = &bench {
            let mut encoder = device.create_command_encoder(&Default::default());
            bench.record(&device, &queue, &mut encoder);
            queue.submit(Some(encoder.finish()));
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        }
        let error = now(internal.pop()).or(now(validation.pop()));
        assert!(error.is_none(), "{:?} fxc {fxc}: {error}", info.backend, error = error.unwrap());
        assert!(bench.is_some(), "{:?} fxc {fxc}: the filter did not build", info.backend);
        eprintln!("the filter resolved on {:?} {} fxc {fxc}", info.backend, info.name);
        ran += 1;
    }
    assert!(ran > 0, "no adapter");
}

/// Times the prepass copy and the resolve at 1440x900 on the first adapter found.
#[test]
#[ignore = "needs a GPU"]
fn the_filter_cost_at_1440_by_900() {
    let size = (1440, 900);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = now(instance.request_adapter(&Default::default())).expect("adapter");
    let (device, queue) = now(adapter.request_device(&Default::default())).expect("device");
    let bench = Bench::new(&device, &queue, size).expect("built");
    let time = |count: u32, record: &dyn Fn(&mut wgpu::CommandEncoder)| {
        let start = std::time::Instant::now();
        for _ in 0..count {
            let mut encoder = device.create_command_encoder(&Default::default());
            record(&mut encoder);
            queue.submit(Some(encoder.finish()));
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        }
        start.elapsed().as_secs_f64() * 1000.0 / count as f64
    };
    let resolve = |e: &mut wgpu::CommandEncoder| bench.record(&device, &queue, e);
    time(8, &resolve);
    let base = time(64, &|_| {});
    let ms = time(128, &resolve);
    eprintln!(
        "the filter at 1440x900 on {}: {ms:.3} ms a frame, {base:.3} ms for an empty submit",
        adapter.get_info().name
    );
}
