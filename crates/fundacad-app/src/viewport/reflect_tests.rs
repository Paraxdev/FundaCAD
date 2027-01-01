use super::*;

const SIZE: (u32, u32) = (200, 150);

#[test]
fn unneutral_gives_back_the_light_a_tone_mapped_colour_came_from() {
    for c in [
        Vec3::splat(0.0),
        Vec3::splat(0.02),
        Vec3::splat(0.3),
        Vec3::splat(0.9),
        Vec3::splat(3.0),
        Vec3::new(0.5, 0.2, 0.1),
        Vec3::new(0.05, 0.3, 0.6),
    ] {
        let back = unneutral(neutral(c));
        assert!((back - c).length() < 1e-3 * (1.0 + c.length()), "{c} came back {back}");
    }
    // Above the shoulder the tone map also desaturates, which unneutral leaves in: the peak comes back, the other
    // channels come back no darker and still in order.
    for c in [Vec3::new(2.0, 1.0, 0.5), Vec3::new(0.2, 1.4, 0.6), Vec3::new(0.85, 0.3, 0.1)] {
        let back = unneutral(neutral(c));
        assert!((back.max_element() - c.max_element()).abs() < 2e-3 * c.max_element(), "{c} came back {back}");
        assert!((back - c).min_element() > -2e-3, "{c} came back darker {back}");
        assert!((back - c).max_element() < 0.35 * c.max_element(), "{c} came back washed out {back}");
        assert_eq!(back.max_position(), c.max_position());
    }
}

#[test]
fn a_clipped_highlight_comes_back_capped() {
    let back = unneutral(Vec3::ONE).max_element();
    assert!(back > 2.0 && back < 4.0, "{back}");
}

#[test]
fn a_sharp_lobe_is_the_mirror_and_a_rough_one_stays_above_the_surface() {
    let n = Vec3::new(0.2, -0.1, 1.0).normalize();
    let v = Vec3::new(-0.6, 0.3, 0.7).normalize();
    let mirror = n * (2.0 * v.dot(n)) - v;
    let sharp = lobe(n, v, 0.0, Vec2::new(0.4, 0.7)).expect("above");
    assert!((sharp - mirror).length() < 1e-4, "{sharp} vs {mirror}");
    let mut mean = Vec3::ZERO;
    for i in 0..256 {
        let xi = Vec2::new((i as f32 + 0.5) / 256.0, (i as f32 * 0.618_034).fract());
        if let Some(l) = lobe(n, v, 0.4, xi) {
            assert!(l.dot(n) > 0.0);
            assert!((l.length() - 1.0).abs() < 1e-3);
            mean += l;
        }
    }
    assert!(mean.normalize().dot(mirror) > 0.9, "a rough lobe still centres on the mirror");
}

#[test]
fn the_floor_mirror_reflects_through_its_plane() {
    let m = mirror(2.0);
    assert!((m.transform_point3(Vec3::new(1.0, 2.0, 5.0)) - Vec3::new(1.0, 2.0, -1.0)).length() < 1e-6);
    assert!((m * m).abs_diff_eq(Mat4::IDENTITY, 1e-6));
    assert_eq!(mirror_size((1441, 900)), (721, 450));
    assert_eq!(mirror_size((0, 0)), (1, 1));
}

#[test]
fn hits_fade_toward_the_screen_edge() {
    assert_eq!(edge_fade(Vec2::new(0.5, 0.5)), 1.0);
    assert_eq!(edge_fade(Vec2::new(0.0, 0.5)), 0.0);
    let near = edge_fade(Vec2::new(EDGE * 0.5, 0.5));
    assert!(near > 0.0 && near < 1.0, "{near}");
}

/// A perspective camera over a Z up floor with a wall at x = 1 facing the eye, ray cast per pixel into the buffers
/// the prepass fills.
struct Scene {
    view: View,
    inverse: Mat4,
    size: (u32, u32),
}

impl Scene {
    fn new() -> Self {
        Self::sized(SIZE)
    }

    fn sized(size: (u32, u32)) -> Self {
        let eye = Vec3::new(-3.0, -4.0, 3.0);
        let look = Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Z);
        let proj = Mat4::perspective_rh(50f32.to_radians(), size.0 as f32 / size.1 as f32, 0.1, 100.0);
        let view_proj = proj * look;
        let view = View {
            view_proj,
            eye,
            axis: eye.normalize(),
            ortho: false,
            size: Vec2::new(size.0 as f32, size.1 as f32),
            reach: 8.0,
            thickness: 0.08,
        };
        Self { view, inverse: view_proj.inverse(), size }
    }

    fn at(&self, x: i32, y: i32) -> Option<(Vec3, Vec3)> {
        let (w, h) = self.size;
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            return None;
        }
        let ndc = Vec2::new((x as f32 + 0.5) / w as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / h as f32 * 2.0);
        let eye = self.view.eye;
        let d = (self.inverse.project_point3(ndc.extend(0.9)) - eye).normalize();
        let mut best: Option<(f32, Vec3, Vec3)> = None;
        let mut hit = |t: f32, n: Vec3, ok: bool| {
            if ok && t > 0.0 && best.is_none_or(|b| t < b.0) {
                best = Some((t, eye + d * t, n));
            }
        };
        let tf = -eye.z / d.z;
        let f = eye + d * tf;
        hit(tf, Vec3::Z, f.x.abs() < 50.0 && f.y.abs() < 50.0);
        let tw = (1.0 - eye.x) / d.x;
        let w = eye + d * tw;
        hit(tw, -Vec3::X, w.z >= 0.0 && w.z <= 2.0 && w.y.abs() < 50.0);
        best.map(|(_, p, n)| (p, n))
    }

    fn px(&self, p: Vec3) -> Vec2 {
        self.view.px(self.view.view_proj * p.extend(1.0))
    }
}

#[test]
fn a_ray_off_the_floor_meets_the_wall_where_it_should() {
    let scene = Scene::new();
    let p = Vec3::new(0.3, 0.0, 0.0);
    let v = (scene.view.eye - p).normalize();
    let dir = Vec3::Z * (2.0 * v.z) - v;
    let wall = p + dir * ((1.0 - p.x) / dir.x);
    assert!(wall.z > 0.0 && wall.z < 2.0, "the wall is in reach at {wall}");
    let Met { px, trust: conf, clear, blocked } = march(&scene.view, p, Vec3::Z, dir, 0.5, |x, y| scene.at(x, y));
    let want = scene.px(wall);
    assert!((px - want).length() < 3.0, "met at {px}, the wall point shows at {want}");
    assert!(conf > 0.5, "trusted {conf}");
    let far = wall.distance(p);
    assert!((clear - far).abs() < 0.05 * far && blocked == clear, "clear to {clear}, blocked at {blocked}, not {far}");
}

#[test]
fn a_ray_up_into_the_room_misses() {
    let scene = Scene::new();
    let p = Vec3::new(-1.0, -1.0, 0.0);
    let met = march(&scene.view, p, Vec3::Z, Vec3::new(-0.3, -0.2, 1.0).normalize(), 0.5, |x, y| scene.at(x, y));
    assert!(met.trust == 0.0 && met.blocked == 0.0, "{met:?}");
    assert!(met.clear > 0.5 && met.clear < FAR, "seen clear only up to the edge of the picture: {met:?}");
}

/// The target holds half floats, and a driver may store what is past their range as infinity.
#[test]
fn distances_on_a_huge_model_stay_within_the_target() {
    let k = 1e5;
    let eye = Vec3::new(-3.0, -4.0, 3.0) * k;
    let look = Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Z);
    let view = View {
        view_proj: Mat4::perspective_rh(50f32.to_radians(), 4.0 / 3.0, 0.1 * k, 100.0 * k) * look,
        eye,
        axis: eye.normalize(),
        reach: 8.0 * k,
        thickness: 0.08 * k,
        ..Scene::new().view
    };
    let dir = Vec3::new(-0.3, -0.2, 1.0).normalize();
    let met = march(&view, Vec3::new(-1.0, -1.0, 0.0) * k, Vec3::Z, dir, 0.5, |_, _| None);
    assert_eq!((met.trust, met.clear), (0.0, FAR));
}

#[test]
fn a_ray_leaving_the_back_of_a_thin_wall_does_not_take_its_front() {
    let scene = Scene::new();
    let behind = Vec3::new(1.0 + scene.view.thickness * 0.3, -0.5, 1.0);
    let trusted = march(&scene.view, behind, Vec3::X, -Vec3::X, 0.5, |x, y| scene.at(x, y)).trust;
    assert!(trusted < 1e-3, "trusted the wall's front {trusted}");
}

/// The slot's near wall is hidden, so the ray shows behind the top face the slot is cut into, which it never touches.
#[test]
fn a_ray_across_a_slot_does_not_take_the_face_above_it() {
    let scene = Scene::sized((4800, 3600));
    let eye = scene.view.eye;
    let slot = |x: i32, y: i32| {
        let ndc = Vec2::new((x as f32 + 0.5) / 2400.0 - 1.0, 1.0 - (y as f32 + 0.5) / 1800.0);
        let d = (scene.inverse.project_point3(ndc.extend(0.9)) - eye).normalize();
        let top = eye - d * (eye.z / d.z);
        if (0.0..0.02).contains(&top.x) {
            return Some((eye + d * ((0.02 - eye.x) / d.x), -Vec3::X));
        }
        Some((top, Vec3::Z))
    };
    let p = Vec3::new(0.02, 0.0, -0.005);
    let dir = (p - eye).normalize() * Vec3::new(-1.0, 1.0, 1.0);
    assert!(Vec3::Z.dot(-dir) > 0.25, "the top face turns toward the ray");
    let met = march(&scene.view, p, -Vec3::X, dir, 0.5, slot);
    assert!(met.blocked > 0.0 && met.trust < 1e-3, "{met:?}");
    let (_, seen) = slot(met.px.x as i32, met.px.y as i32).expect("a face");
    assert_eq!(seen, Vec3::Z, "it was the top face the ray showed behind");
}

/// Behind the wall the eye cannot tell what a ray meets, so nothing past the wall's edge counts as clear.
#[test]
fn a_ray_passing_behind_the_wall_is_clear_only_up_to_it() {
    let scene = Scene::new();
    let p = Vec3::new(3.0, 3.0, 2.6);
    let dir = Vec3::new(0.0, 0.0, -1.0);
    let hidden = |z: f32| scene.at(scene.px(p.with_z(z)).x as i32, scene.px(p.with_z(z)).y as i32).unwrap().0;
    assert!(hidden(0.5).x < 1.01, "the wall hides the ray's end");
    let met = march(&scene.view, p, Vec3::X, dir, 0.5, |x, y| scene.at(x, y));
    assert!(met.clear < 2.6 && met.trust == 0.0, "{met:?}");
}

/// studio.wgsl weighs the glowing bodies' boxes by the share of rays reflect.wgsl marches.
#[test]
fn the_studio_knows_which_finishes_the_march_covers() {
    let studio = include_str!("studio.wgsl");
    assert!(studio.contains(&format!("vec2<f32>({ROUGH_FULL}, {ROUGH_NONE})")));
    assert!(studio.contains(&format!("vec2<f32>({}, {MOVING_ROUGH})", MOVING_ROUGH * 0.5)));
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

/// Builds the studio with its reflections and records the march, the floor's mirror and their clears on every
/// backend found, DX12 once with FXC and once with the compiler wgpu picks itself.
#[test]
#[ignore = "needs a GPU"]
fn the_reflections_build_and_draw_on_every_backend() {
    use super::super::shadow::{StudioGpu, Targets};
    let mut ran = 0;
    for (backends, fxc) in [(wgpu::Backends::VULKAN, false), (wgpu::Backends::GL, false)] {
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
        let uniform = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let main =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[uniform] });
        let body = crate::viewport::renderer::body_layout(&device);
        let targets = Targets {
            format: wgpu::TextureFormat::Bgra8Unorm,
            depth: wgpu::TextureFormat::Depth24PlusStencil8,
            samples: 4,
            float: super::super::shadow::float_targets(&adapter),
        };
        let mut studio = StudioGpu::new(&device, &queue, &main, &body, targets);
        let built = studio.reflect().is_some() && studio.ao().is_some();
        if built {
            let size = (64, 48);
            studio.ao_resize(&device, size);
            studio.reflect_resize(&device, Some(size), Some(mirror_size(size)), 384);
            let history = super::super::jitter::AccumGpu::history(&device, size);
            let scene = Scene::new();
            let ao_view = super::super::ao::View {
                view_proj: scene.view.view_proj,
                eye: scene.view.eye,
                axis: scene.view.axis,
                ortho: false,
                right: Vec3::X,
                up: Vec3::Z,
                radius: 0.4,
                size: Vec2::new(64.0, 48.0),
            };
            let mut encoder = device.create_command_encoder(&Default::default());
            let ao = studio.ao().expect("built");
            ao.encode(&queue, &mut encoder, &ao_view, (1.0, 0), |_, _, _, _| {});
            let (position, normal) = ao.prepass().expect("sized");
            let r = studio.reflect().expect("built");
            for frame in [0, 3] {
                let trace = Trace {
                    view: View { size: Vec2::new(64.0, 48.0), ..scene.view },
                    prev_view_proj: scene.view.view_proj,
                    frame,
                    gain: 1.0,
                    decode: true,
                    position,
                    normal,
                    history: &history,
                };
                r.trace(&device, &queue, &mut encoder, &trace);
            }
            studio.mirror(&queue, &mut encoder, &[0u8; 384], |_, _| {}, |_, _, _, _| {});
            r.clear(&mut encoder, true, true);
            queue.submit(Some(encoder.finish()));
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        }
        let error = now(internal.pop()).or(now(validation.pop()));
        assert!(error.is_none(), "{:?} fxc {fxc}: {error}", info.backend, error = error.unwrap());
        assert!(built, "{:?} fxc {fxc}: the reflections did not build", info.backend);
        eprintln!("reflections drew on {:?} {} fxc {fxc}", info.backend, info.name);
        ran += 1;
    }
    assert!(ran > 0, "no adapter");
}

/// Times the march at 1440x900 over the floor and wall scene, every pixel a surface, on the first adapter found.
#[test]
#[ignore = "needs a GPU"]
fn the_march_cost_at_1440_by_900() {
    use super::super::shadow::{StudioGpu, Targets};
    let size = (1440, 900);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = now(instance.request_adapter(&Default::default())).expect("adapter");
    let (device, queue) = now(adapter.request_device(&Default::default())).expect("device");
    let uniform = wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let main = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[uniform] });
    let body = crate::viewport::renderer::body_layout(&device);
    let targets = Targets {
        format: wgpu::TextureFormat::Bgra8UnormSrgb,
        depth: wgpu::TextureFormat::Depth24PlusStencil8,
        samples: 4,
        float: super::super::shadow::float_targets(&adapter),
    };
    let mut studio = StudioGpu::new(&device, &queue, &main, &body, targets);
    studio.reflect_resize(&device, Some(size), None, 384);
    let scene = Scene::sized(size);
    let mut pos = Vec::with_capacity((size.0 * size.1) as usize * 4);
    let mut nor = Vec::with_capacity(pos.capacity());
    for y in 0..size.1 as i32 {
        for x in 0..size.0 as i32 {
            match scene.at(x, y) {
                Some((p, n)) => {
                    pos.extend([p.x, p.y, p.z, 1.0]);
                    nor.extend([n.x, n.y, n.z, 0.05]);
                }
                None => {
                    pos.extend([0.0; 4]);
                    nor.extend([0.0; 4]);
                }
            }
        }
    }
    let texture = |data: &[f32]| {
        let t = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            t.as_image_copy(),
            bytemuck::cast_slice(data),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * 16), rows_per_image: None },
            t.size(),
        );
        t.create_view(&Default::default())
    };
    let (position, normal) = (texture(&pos), texture(&nor));
    let history = super::super::jitter::AccumGpu::history(&device, size);
    let r = studio.reflect().expect("built");
    let run = |count: u32| {
        let start = std::time::Instant::now();
        for frame in 0..count {
            let mut encoder = device.create_command_encoder(&Default::default());
            let trace = Trace {
                view: scene.view,
                prev_view_proj: scene.view.view_proj,
                frame: frame + 1,
                gain: 1.0,
                decode: false,
                position: &position,
                normal: &normal,
                history: &history,
            };
            r.trace(&device, &queue, &mut encoder, &trace);
            queue.submit(Some(encoder.finish()));
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        }
        start.elapsed().as_secs_f64() * 1000.0 / count as f64
    };
    run(8);
    let empty = || {
        let start = std::time::Instant::now();
        for _ in 0..32 {
            queue.submit(Some(device.create_command_encoder(&Default::default()).finish()));
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        }
        start.elapsed().as_secs_f64() * 1000.0 / 32.0
    };
    let base = empty();
    let ms = run(64);
    eprintln!("march at 1440x900 on {}: {ms:.3} ms a frame, {base:.3} ms for an empty submit", adapter.get_info().name);
}
