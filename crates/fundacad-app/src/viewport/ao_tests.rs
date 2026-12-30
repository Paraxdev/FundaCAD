use super::*;

const SIZE: (u32, u32) = (160, 120);

fn key(x: f32) -> Key {
    Key::new(Mat4::from_translation(Vec3::new(x, 0.0, 0.0)), SIZE, 1, vec![])
}

#[test]
fn the_history_is_the_mean_of_every_still_frame_and_stops_once_converged() {
    let mut accum = Accum::default();
    let samples: Vec<f32> = (0..FRAMES).map(|i| (i as f32 * 0.37).sin() * 0.5 + 0.5).collect();
    let mut history = 0.0;
    for (i, s) in samples.iter().enumerate() {
        let (w, n) = accum.step(key(0.0)).expect("still converging");
        assert_eq!(n, i as u32);
        history += (s - history) * w;
        assert!(accum.converging() || i as u32 + 1 == FRAMES);
    }
    let mean = samples.iter().sum::<f32>() / FRAMES as f32;
    assert!((history - mean).abs() < 1e-5, "{history} vs {mean}");
    assert_eq!(accum.step(key(0.0)), None);
    assert!(!accum.converging());
}

#[test]
fn a_moved_camera_starts_the_history_again() {
    let mut accum = Accum::default();
    for _ in 0..5 {
        accum.step(key(0.0));
    }
    assert_eq!(accum.step(key(0.1)), Some((1.0, 0)));
    assert_eq!(accum.step(key(0.1)), Some((0.5, 1)));
    let resized = Key::new(Mat4::from_translation(Vec3::new(0.1, 0.0, 0.0)), (80, 60), 1, vec![]);
    assert_eq!(accum.step(resized), Some((1.0, 0)));
}

/// A perspective camera over Z up planes, ray cast per pixel into the buffers the prepass would fill.
struct Scene {
    view: View,
    inverse: Mat4,
    corner: bool,
}

impl Scene {
    fn new(corner: bool) -> Self {
        let eye = Vec3::new(3.0, -4.0, 3.0);
        let look = Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Z);
        let proj = Mat4::perspective_rh(45f32.to_radians(), SIZE.0 as f32 / SIZE.1 as f32, 0.1, 100.0);
        let view_proj = proj * look;
        let cam = look.inverse();
        let view = View {
            view_proj,
            eye,
            axis: (eye).normalize(),
            ortho: false,
            right: cam.x_axis.truncate(),
            up: cam.y_axis.truncate(),
            radius: 0.4,
            size: Vec2::new(SIZE.0 as f32, SIZE.1 as f32),
        };
        Self { view, inverse: view_proj.inverse(), corner }
    }

    fn at(&self, x: i32, y: i32) -> Option<(Vec3, Vec3)> {
        if x < 0 || y < 0 || x >= SIZE.0 as i32 || y >= SIZE.1 as i32 {
            return None;
        }
        let ndc = Vec2::new((x as f32 + 0.5) / SIZE.0 as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / SIZE.1 as f32 * 2.0);
        let far = self.inverse.project_point3(ndc.extend(0.9));
        let eye = self.view.eye;
        let d = (far - eye).normalize();
        let mut best: Option<(f32, Vec3, Vec3)> = None;
        let mut hit = |t: f32, n: Vec3, ok: &dyn Fn(Vec3) -> bool| {
            if t > 0.0 && best.is_none_or(|b| t < b.0) && ok(eye + d * t) {
                best = Some((t, eye + d * t, n));
            }
        };
        let corner = self.corner;
        hit(-eye.z / d.z, Vec3::Z, &|p| p.x.abs() < 50.0 && p.y.abs() < 50.0 && (!corner || p.x >= 0.0));
        if corner {
            hit(-eye.x / d.x, Vec3::X, &|p| p.z >= 0.0 && p.y.abs() < 50.0);
        }
        best.map(|(_, p, n)| (p, n))
    }

    fn converged(&self, px: Vec2) -> f32 {
        (0..FRAMES).map(|f| visibility(&self.view, px, f, |x, y| self.at(x, y))).sum::<f32>() / FRAMES as f32
    }

    fn pixel_of(&self, p: Vec3) -> Vec2 {
        self.view.to_px(p).floor()
    }
}

#[test]
fn an_open_plane_is_not_occluded() {
    let scene = Scene::new(false);
    for p in [Vec3::ZERO, Vec3::new(0.6, 0.3, 0.0), Vec3::new(-0.5, -0.4, 0.0)] {
        let v = scene.converged(scene.pixel_of(p));
        assert!(v > 0.97, "visibility {v} at {p}");
    }
}

#[test]
fn the_floor_beside_a_wall_is_occluded_and_more_so_toward_the_corner() {
    let scene = Scene::new(true);
    let near = scene.converged(scene.pixel_of(Vec3::new(0.06, 0.0, 0.0)));
    let mid = scene.converged(scene.pixel_of(Vec3::new(0.2, 0.0, 0.0)));
    let far = scene.converged(scene.pixel_of(Vec3::new(1.2, 0.0, 0.0)));
    assert!(1.0 - near > 0.15, "occlusion by the wall {near}");
    assert!(near < mid && mid < far, "{near} {mid} {far}");
    assert!(far > 0.97, "out of reach {far}");
}

#[test]
fn the_background_and_a_tiny_radius_are_open() {
    let scene = Scene::new(false);
    assert_eq!(visibility(&scene.view, Vec2::new(80.0, 2.0), 0, |_, _| None), 1.0);
    let tiny = View { radius: 1e-5, ..scene.view };
    assert_eq!(visibility(&tiny, scene.pixel_of(Vec3::ZERO), 0, |x, y| scene.at(x, y)), 1.0);
}

#[test]
fn a_body_turning_glass_or_arriving_late_starts_the_history_again() {
    let draws = vec![vec![(0usize, 0..6u32, false)], vec![(1, 0..6, false)]];
    let mut glass = draws.clone();
    glass[1][0].2 = true;
    let base = shape(2, &draws);
    assert_ne!(base, shape(2, &glass));
    assert_ne!(base, shape(3, &draws));
    let key = |extra| Key::new(Mat4::IDENTITY, SIZE, 1, extra);
    let mut accum = Accum::default();
    accum.step(key(base.clone()));
    accum.step(key(base));
    assert_eq!(accum.step(key(shape(2, &glass))), Some((1.0, 0)));
    assert_eq!(accum.step(key(shape(3, &glass))), Some((1.0, 0)));
}

#[test]
fn the_buffers_are_capped_and_keep_the_frame_aspect() {
    assert_eq!(buffer_size((1440, 900)), (1440, 900));
    assert_eq!(buffer_size((16384, 8192)), (MAX_SIDE, MAX_SIDE / 2));
    assert_eq!(buffer_size((900, 4096)), (450, MAX_SIDE));
    assert_eq!(buffer_size((0, 0)), (1, 1));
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

/// Builds the studio with its occlusion and blends a frame on every backend found, DX12 once with FXC and once with
/// the compiler wgpu picks itself.
#[test]
#[ignore = "needs a GPU"]
fn the_occlusion_builds_and_blends_on_every_backend() {
    use super::super::shadow::{StudioGpu, Targets};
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
        let uniform = |dynamic| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: dynamic,
                min_binding_size: None,
            },
            count: None,
        };
        let main = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[uniform(false)] });
        let body = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[uniform(true)] });
        let targets = Targets {
            format: wgpu::TextureFormat::Bgra8Unorm,
            depth: wgpu::TextureFormat::Depth24PlusStencil8,
            samples: 4,
            float: super::super::shadow::float_targets(&adapter),
        };
        let mut studio = StudioGpu::new(&device, &queue, &main, &body, targets);
        let built = studio.ao().is_some();
        if built {
            studio.ao_resize(&device, (64, 48));
            let view = Scene::new(true).view;
            let mut encoder = device.create_command_encoder(&Default::default());
            studio.ao().expect("built").encode(&queue, &mut encoder, &view, (1.0, 0), |_, _, _, _| {});
            queue.submit(Some(encoder.finish()));
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        }
        let error = now(internal.pop()).or(now(validation.pop()));
        assert!(error.is_none(), "{:?} fxc {fxc}: {error}", info.backend, error = error.unwrap());
        assert!(built, "{:?} fxc {fxc}: the occlusion did not build", info.backend);
        eprintln!("occlusion blended on {:?} {} fxc {fxc}", info.backend, info.name);
        ran += 1;
    }
    assert!(ran > 0, "no adapter");
}
