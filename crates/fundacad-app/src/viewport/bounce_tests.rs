use super::*;

fn each_texel(res: u32, mut f: impl FnMut(Vec3, f32)) {
    for face in 0..6 {
        for y in 0..res {
            for x in 0..res {
                let s = texel(x, y, res);
                f(face_dir(face, s), texel_angle(s, res));
            }
        }
    }
}

fn lit(l: impl Fn(Vec3) -> f32) -> Probe {
    project(RES, |f, x, y| Seen::Front(Vec3::splat(l(face_dir(f, texel(x, y, RES))))))
}

fn dirs() -> Vec<Vec3> {
    let mut out = vec![Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z];
    for i in 0..24 {
        let z = 1.0 - (i as f32 + 0.5) / 12.0;
        let a = i as f32 * 2.399_963;
        let r = (1.0 - z * z).sqrt();
        out.push(Vec3::new(r * a.cos(), r * a.sin(), z));
    }
    out
}

#[test]
fn the_cube_texels_cover_the_sphere_once() {
    let mut total = 0.0;
    each_texel(RES, |d, w| {
        assert!((d.length() - 1.0).abs() < 1e-5);
        total += w;
    });
    assert!((total - 4.0 * PI).abs() < 0.02, "{total}");
}

#[test]
fn a_face_camera_sees_its_texels_where_the_projection_puts_them() {
    let eye = Vec3::new(0.3, -1.2, 2.0);
    for f in 0..6 {
        let vp = face_view_proj(eye, f, 0.01, 10.0);
        for s in [Vec2::new(0.5, 0.5), Vec2::new(-0.8, 0.2), Vec2::new(0.1, -0.9)] {
            let ndc = vp.project_point3(eye + face_dir(f, s) * 2.0);
            assert!((ndc.truncate() - s).length() < 1e-4, "face {f} at {s} lands at {ndc}");
            assert!(ndc.z > 0.0 && ndc.z < 1.0);
        }
    }
}

#[test]
fn linear_light_projects_and_evaluates_exactly() {
    let (a, b) = (0.6, Vec3::new(0.3, -0.2, 0.25));
    let p = lit(|d| a + b.dot(d));
    for n in dirs() {
        let want = a + 2.0 / 3.0 * b.dot(n);
        let got = irradiance(p.r, n);
        assert!((got - want).abs() < 2e-3, "at {n} got {got}, want {want}");
    }
    assert!(p.valid);
}

#[test]
fn a_smooth_sky_is_near_its_brute_force_irradiance() {
    let sky = |d: Vec3| 0.2 + d.z.max(0.0) * 0.8;
    let p = lit(sky);
    let res = 64;
    for n in dirs() {
        let mut want = 0.0;
        each_texel(res, |d, w| want += sky(d) * d.dot(n).max(0.0) * w);
        want /= PI;
        let got = irradiance(p.r, n);
        // L1 keeps the light's mean and its tilt, so a sky that bends sharply at the horizon is off by up to a tenth.
        assert!((got - want).abs() < 0.1, "at {n} got {got}, want {want}");
    }
}

#[test]
fn half_the_room_hidden_is_full_light_above_and_none_below() {
    let p = project(
        RES,
        |f, x, y| {
            if face_dir(f, texel(x, y, RES)).z > 0.0 {
                Seen::Room
            } else {
                Seen::Front(Vec3::ZERO)
            }
        },
    );
    assert!((irradiance(p.vis, Vec3::Z) - 1.0).abs() < 0.02, "{}", irradiance(p.vis, Vec3::Z));
    assert!(irradiance(p.vis, -Vec3::Z).abs() < 0.02, "{}", irradiance(p.vis, -Vec3::Z));
    assert!((irradiance(p.vis, Vec3::X) - 0.5).abs() < 0.02);
    let open = project(RES, |_, _, _| Seen::Room);
    for n in dirs() {
        assert!((irradiance(open.vis, n) - 1.0).abs() < 0.01);
    }
}

#[test]
fn a_probe_looking_at_back_faces_stands_inside_a_body() {
    let inside = project(RES, |f, _, _| if f < 2 { Seen::Room } else { Seen::Back(Vec3::ONE) });
    assert!(!inside.valid);
    let near = project(RES, |f, _, _| if f == 0 { Seen::Back(Vec3::ONE) } else { Seen::Room });
    assert!(near.valid, "a sixth of the view in back faces stays outside");
}

#[test]
fn a_cavity_bounces_no_more_than_open_space() {
    // Walls lit by the shadowed sun alone, plus what the room they face adds. In the open that room part is whole, a
    // probe sees each wall texel at most as bright as the wall stands in open space, and as the room it sees shrinks
    // so does the room part, down to the sun's alone when shut in.
    let (sun, room) = (Vec3::splat(0.2), Vec3::splat(0.5));
    let wall = Seen::Lit(sun, room);
    let in_open = project(RES, |_, _, _| Seen::Front(sun + room));
    let cup = project(RES, |f, _, _| if f == 4 { Seen::Room } else { wall });
    let shut = project(RES, |_, _, _| wall);
    for n in dirs() {
        let (open, cupped, closed) = (irradiance(in_open.r, n), irradiance(cup.r, n), irradiance(shut.r, n));
        assert!(cupped <= open + 1e-4, "at {n} cup {cupped}, open {open}");
        assert!((closed - sun.x).abs() < 1e-3, "at {n} shut {closed}");
    }
    let down = irradiance(cup.r, -Vec3::Z);
    assert!(down < 0.5 * irradiance(in_open.r, -Vec3::Z), "a cup's floor keeps a sixth of the room: {down}");
}

#[test]
fn a_bake_waits_for_its_key_to_hold_still() {
    let mut settle = Settle::default();
    assert!(!settle.waiting());
    // A drag changes the key every frame, so it never bakes.
    for key in 0..20 {
        assert!(!settle.step(key));
        assert!(settle.waiting());
    }
    let held = (0..=SETTLE).map(|_| settle.step(99)).collect::<Vec<_>>();
    assert_eq!(held.iter().filter(|&&b| b).count(), 1, "{held:?}");
    assert!(held[SETTLE as usize]);
    assert!(!settle.waiting());
    assert!(settle.step(99));
    assert!(!settle.step(100));
}

#[test]
fn a_picture_bakes_every_probe_once_and_shows_the_volume() {
    let grid = Grid::around(Vec3::ZERO, Vec3::new(3.0, 2.0, 1.0));
    let mut baker = Baker::default();
    let mut seen = vec![0; grid.count() as usize];
    let mut batches = 0;
    let done = loop {
        let (g, first, n) = baker.next_batch(7, grid, 5).expect("not shown yet");
        assert_eq!(g, grid);
        assert!(n >= 1 && n <= 5);
        (first..first + n).for_each(|i| seen[i as usize] += 1);
        batches += 1;
        assert!(batches <= grid.count(), "the bake ends");
        if let Some(g) = baker.finish() {
            break g;
        }
    };
    assert_eq!(done, grid);
    assert!(seen.iter().all(|&c| c == 1), "{seen:?}");
    assert!(!baker.baking());
    assert_eq!(baker.shown(), Some(7));
    assert_eq!(baker.next_batch(7, grid, 5), None);
    // A new key starts over from the first probe.
    assert_eq!(baker.next_batch(8, grid, 5).map(|b| b.1), Some(0));
    assert!(baker.forget());
}

#[test]
fn the_grid_wraps_the_model_in_near_cubes() {
    let (lo, hi) = (Vec3::new(-1.0, -0.5, 0.0), Vec3::new(3.0, 0.5, 1.0));
    let g = Grid::around(lo, hi);
    for k in 0..3 {
        assert!((MIN_AXIS..=MAX_AXIS).contains(&g.dims[k]));
        let far = g.lo[k] + g.step[k] * (g.dims[k] - 1) as f32;
        assert!(g.lo[k] < lo[k] && far > hi[k], "axis {k}");
    }
    assert_eq!(g.dims[0], MAX_AXIS);
    assert!(g.step.max_element() / g.step.min_element() < 2.5, "{:?}", g.step);
    assert!(g.count() <= MAX_PROBES);
    assert_eq!(g.position(0), g.lo);
    let last = g.position(g.count() - 1);
    assert!((last - (g.lo + g.step * Vec3::new(5.0, (g.dims[1] - 1) as f32, (g.dims[2] - 1) as f32))).length() < 1e-5);
    let flat = Grid::around(Vec3::ZERO, Vec3::new(1.0, 1.0, 0.0));
    assert!(flat.dims[2] < flat.dims[0], "{:?}", flat.dims);
}

fn probe(c: Vec3, vis: f32) -> Probe {
    let flat = |v: f32| Vec4::new(v / Y0, 0.0, 0.0, 0.0);
    Probe { r: flat(c.x), g: flat(c.y), b: flat(c.z), vis: flat(vis), valid: true }
}

#[test]
fn the_volume_blends_its_probes_and_skips_those_inside_bodies() {
    let g = Grid { lo: Vec3::ZERO, step: Vec3::ONE, dims: [2, 2, 2] };
    let same = vec![probe(Vec3::new(0.2, 0.4, 0.6), 0.7); 8];
    let s = sample(&g, &same, Vec3::splat(0.4), Vec3::Z);
    assert!((s - Vec4::new(0.2, 0.4, 0.6, 0.7)).length() < 1e-5, "{s}");
    let mut half = same.clone();
    for (i, p) in half.iter_mut().enumerate() {
        if i % 2 == 1 {
            *p = Probe { valid: false, ..probe(Vec3::splat(9.0), 0.0) };
        }
    }
    let s = sample(&g, &half, Vec3::new(0.9, 0.5, 0.5), Vec3::X);
    assert!((s - Vec4::new(0.2, 0.4, 0.6, 0.7)).length() < 1e-5, "the probes inside stay out: {s}");
    let none = vec![Probe::default(); 8];
    assert_eq!(sample(&g, &none, Vec3::splat(0.5), Vec3::Z), Vec4::W);
    // Of two probes the one the surface faces counts more.
    let mut two = vec![probe(Vec3::ZERO, 1.0); 8];
    for i in [1, 3, 5, 7] {
        two[i] = probe(Vec3::ONE, 1.0);
    }
    let toward = sample(&g, &two, Vec3::new(0.5, 0.5, 0.5), Vec3::X).x;
    let away = sample(&g, &two, Vec3::new(0.5, 0.5, 0.5), -Vec3::X).x;
    assert!(toward > 0.6 && away < 0.4, "{toward} {away}");
}

#[test]
fn the_ambient_shares_add_up_to_the_whole_hemisphere() {
    let l = Vec3::new(0.3, 0.5, 0.8);
    for ao in [0.0, 0.2, 0.5, 0.9, 1.0] {
        for vis in [0.0, 0.3, 0.6, 1.0] {
            let total = ambient(l, ao, l * (1.0 - ao), (l * (1.0 - vis)).extend(vis));
            assert!((total - l).length() < 1e-4, "ao {ao} vis {vis}: {total}");
        }
    }
    let none = ambient(l, 0.4, Vec3::ZERO, Vec4::W);
    assert!((none - l * 0.4).length() < 1e-6, "without probes it is the room through the occlusion");
}

#[test]
fn a_batch_keeps_a_frame_near_its_triangle_budget() {
    assert_eq!(batch(0), MAX_BATCH);
    assert_eq!(batch(1000), MAX_BATCH);
    assert_eq!(batch(FRAME_TRIANGLES / 6 / 3), 3);
    assert_eq!(batch(u64::MAX / 8), 1);
}

/// A floor at z 0 and a wall at x 1 of `height` facing the eye, ray cast per pixel.
struct Room {
    view: View,
    inverse: Mat4,
    size: (u32, u32),
    height: f32,
}

impl Room {
    fn new(height: f32, radius: f32) -> Self {
        let size = (400, 300);
        let eye = Vec3::new(-3.0, -4.0, 3.0);
        let look = Mat4::look_at_rh(eye, Vec3::new(0.5, 0.0, 0.0), Vec3::Z);
        let proj = Mat4::perspective_rh(50f32.to_radians(), size.0 as f32 / size.1 as f32, 0.1, 100.0);
        let view_proj = proj * look;
        let cam = look.inverse();
        let view = View {
            view_proj,
            eye,
            axis: eye.normalize(),
            ortho: false,
            right: cam.x_axis.truncate(),
            up: cam.y_axis.truncate(),
            radius,
            size: Vec2::new(size.0 as f32, size.1 as f32),
        };
        Self { view, inverse: view_proj.inverse(), size, height }
    }

    fn hit(&self, o: Vec3, d: Vec3) -> Option<(f32, Vec3)> {
        let mut best: Option<(f32, Vec3)> = None;
        let mut take = |t: f32, n: Vec3, ok: bool| {
            if ok && t > 1e-4 && best.is_none_or(|b| t < b.0) {
                best = Some((t, n));
            }
        };
        let tf = -o.z / d.z;
        let f = o + d * tf;
        take(tf, Vec3::Z, f.x.abs() < 50.0 && f.y.abs() < 50.0 && f.x <= 1.0);
        let tw = (1.0 - o.x) / d.x;
        let w = o + d * tw;
        take(tw, -Vec3::X, w.z >= 0.0 && w.z <= self.height && w.y.abs() < 50.0);
        best
    }

    fn at(&self, x: i32, y: i32) -> Option<(Vec3, Vec3)> {
        let (w, h) = self.size;
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            return None;
        }
        let ndc = Vec2::new((x as f32 + 0.5) / w as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / h as f32 * 2.0);
        let eye = self.view.eye;
        let d = (self.inverse.project_point3(ndc.extend(0.9)) - eye).normalize();
        self.hit(eye, d).map(|(t, n)| (eye + d * t, n))
    }

    fn px(&self, p: Vec3) -> Vec2 {
        let c = self.view.view_proj * p.extend(1.0);
        (Vec2::new(c.x, c.y) / c.w * Vec2::new(0.5, -0.5) + Vec2::splat(0.5)) * self.view.size
    }

    fn colour(&self, p: Vec3) -> Vec3 {
        if p.x > 1.0 - 1e-3 {
            Vec3::new(0.9, 0.1, 0.05)
        } else {
            Vec3::new(0.05, 0.05, 0.6)
        }
    }
}

#[test]
fn uniform_light_bounces_as_the_share_the_occlusion_hides() {
    let room = Room::new(2.0, 0.6);
    for p in [Vec3::new(0.8, 0.0, 0.0), Vec3::new(0.5, 0.3, 0.0), Vec3::new(1.0, -0.2, 0.4)] {
        let px = room.px(p).floor();
        for frame in [0, 5] {
            let (light, vis) = gather(&room.view, px, frame, |x, y| room.at(x, y), |_| Some(Vec3::splat(0.7)));
            let ao = super::super::ao::visibility(&room.view, px, frame, |x, y| room.at(x, y));
            assert!((vis - ao).abs() < 1e-5, "{vis} vs {ao}");
            assert!((light - Vec3::splat(0.7 * (1.0 - ao))).length() < 1e-4, "{light} vs {}", 0.7 * (1.0 - ao));
        }
    }
}

#[test]
fn a_floor_by_a_red_wall_takes_its_light_as_a_brute_force_hemisphere_does() {
    let room = Room::new(0.3, 5.0);
    let p = Vec3::new(0.8, 0.0, 0.0);
    let px = room.px(p).floor();
    let (q, _) = room.at(px.x as i32, px.y as i32).expect("the floor");
    let frames = 96;
    let (mut got, mut hidden) = (Vec3::ZERO, 0.0);
    for frame in 0..frames {
        let (light, vis) = gather(&room.view, px, frame, |x, y| room.at(x, y), |q| Some(room.colour(q)));
        got += light;
        hidden += 1.0 - vis;
    }
    got /= frames as f32;
    hidden /= frames as f32;
    let (mut want, mut wall, n) = (Vec3::ZERO, 0.0, 2048);
    for i in 0..n {
        for j in 0..64 {
            // Cosine weighted directions, so the mean of what they meet is irradiance over pi.
            let u = (i as f32 + 0.5) / n as f32;
            let a = (j as f32 + 0.5) / 64.0 * 2.0 * PI;
            let r = u.sqrt();
            let d = Vec3::new(r * a.cos(), r * a.sin(), (1.0 - u).sqrt());
            if let Some((t, _)) = room.hit(q + Vec3::Z * 1e-4, d) {
                let at = q + d * t;
                if at.x > 1.0 - 1e-3 {
                    want += room.colour(at);
                    wall += 1.0;
                }
            }
        }
    }
    want /= (n * 64) as f32;
    wall /= (n * 64) as f32;
    assert!(want.x > 0.05, "the wall lights the floor: {want}");
    // The light is the wall's over the share the occlusion's horizons hide, so the gather is as close to the truth as
    // the occlusion is: its few samples a slice find the wall's top short, a third low here.
    assert!((got.x - 0.9 * hidden).abs() < 0.05 * got.x, "got {got} for {hidden} hidden");
    assert!(got.x > 0.6 * want.x && got.x < 1.1 * want.x, "got {got}, brute force {want}");
    assert!(hidden > 0.6 * wall && hidden < 1.1 * wall, "{hidden} hidden, the wall covers {wall}");
    assert!(got.x > 4.0 * got.z, "the bounce takes the wall's red: {got}");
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

fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((bits >> 10) & 0x1f);
    let frac = f32::from(bits & 0x3ff);
    sign * match exp {
        0 => frac * 2f32.powi(-24),
        31 => f32::INFINITY,
        e => (1.0 + frac / 1024.0) * 2f32.powi(e - 15),
    }
}

fn layouts(device: &wgpu::Device) -> (wgpu::BindGroupLayout, wgpu::BindGroupLayout) {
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
    let main =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[uniform(false)] });
    let body =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[uniform(true)] });
    (main, body)
}

/// Builds the studio with its bounce light, records the gather, bakes a whole volume of an empty room and reads a
/// probe back, on every backend found, DX12 once with FXC and once with the compiler wgpu picks itself.
#[test]
#[ignore = "needs a GPU"]
fn the_bounce_builds_and_draws_on_every_backend() {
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
        let (main, body) = layouts(&device);
        let targets = Targets {
            format: wgpu::TextureFormat::Bgra8Unorm,
            depth: wgpu::TextureFormat::Depth24PlusStencil8,
            samples: 4,
            float: super::super::shadow::float_targets(&adapter),
        };
        let mut studio = StudioGpu::new(&device, &queue, &main, &body, targets);
        let built = studio.bounce().is_some() && studio.ao().is_some();
        let mut seen = f32::NAN;
        if built {
            let size = (64, 48);
            studio.ao_resize(&device, size);
            studio.bounce_resize(&device, Some(size), 384);
            let history = super::super::jitter::AccumGpu::history(&device, size);
            let room = Room::new(2.0, 0.4);
            let view = View { size: Vec2::new(64.0, 48.0), ..room.view };
            let mut encoder = device.create_command_encoder(&Default::default());
            let ao = studio.ao().expect("built");
            ao.encode(&queue, &mut encoder, &view, (1.0, 0), |_, _, _, _| {});
            let (position, normal) = ao.prepass().expect("sized");
            let b = studio.bounce().expect("built");
            for frame in [0, 3] {
                let trace = Trace {
                    view,
                    prev_view_proj: view.view_proj,
                    frame,
                    gain: 1.0,
                    decode: true,
                    position,
                    normal,
                    history: &history,
                };
                b.trace(&device, &queue, &mut encoder, &trace);
            }
            b.clear(&mut encoder);
            queue.submit(Some(encoder.finish()));
            let grid = Grid::around(Vec3::ZERO, Vec3::ONE);
            let mut swapped = false;
            for _ in 0..=grid.count() {
                let mut encoder = device.create_command_encoder(&Default::default());
                swapped = studio.bounce_bake(&queue, &mut encoder, (7, grid, MAX_BATCH), |_, _| vec![0; 384], |_| {});
                queue.submit(Some(encoder.finish()));
                if swapped {
                    break;
                }
            }
            assert!(swapped, "the volume swapped in");
            studio.rebind(&device);
            let b = studio.bounce().expect("built");
            assert!(!b.baking());
            let row = (MAX_PROBES * 8).next_multiple_of(256);
            let read = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(row),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: b.volume_texture().expect("shown"),
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: 3, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &read,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
                },
                wgpu::Extent3d { width: MAX_PROBES, height: 1, depth_or_array_layers: 1 },
            );
            queue.submit(Some(encoder.finish()));
            read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            let bytes = read.slice(..).get_mapped_range().expect("mapped");
            let last = (grid.count() - 1) as usize * 8;
            seen = half(u16::from_le_bytes([bytes[last], bytes[last + 1]]));
        }
        let error = now(internal.pop()).or(now(validation.pop()));
        assert!(error.is_none(), "{:?} fxc {fxc}: {error}", info.backend, error = error.unwrap());
        assert!(built, "{:?} fxc {fxc}: the bounce did not build", info.backend);
        // An empty room: the probe sees all of it, Y0 times the sphere.
        assert!((seen - Y0 * 4.0 * PI).abs() < 0.03, "{:?} fxc {fxc}: the last probe saw {seen}", info.backend);
        eprintln!("bounce drew on {:?} {} fxc {fxc}", info.backend, info.name);
        ran += 1;
    }
    assert!(ran > 0, "no adapter");
}

/// Times the gather at 1440x900 over the floor and wall, every pixel a surface, and a bake batch's projection, on
/// the first adapter found.
#[test]
#[ignore = "needs a GPU"]
fn the_gather_cost_at_1440_by_900() {
    use super::super::shadow::{StudioGpu, Targets};
    let size = (1440, 900);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = now(instance.request_adapter(&Default::default())).expect("adapter");
    let (device, queue) = now(adapter.request_device(&Default::default())).expect("device");
    let (main, body) = layouts(&device);
    let targets = Targets {
        format: wgpu::TextureFormat::Bgra8UnormSrgb,
        depth: wgpu::TextureFormat::Depth24PlusStencil8,
        samples: 4,
        float: super::super::shadow::float_targets(&adapter),
    };
    let mut studio = StudioGpu::new(&device, &queue, &main, &body, targets);
    studio.bounce_resize(&device, Some(size), 384);
    let mut room = Room::new(2.0, 0.6);
    room.size = size;
    let look = Mat4::look_at_rh(room.view.eye, Vec3::new(0.5, 0.0, 0.0), Vec3::Z);
    let proj = Mat4::perspective_rh(50f32.to_radians(), size.0 as f32 / size.1 as f32, 0.1, 100.0);
    room.view.view_proj = proj * look;
    room.view.size = Vec2::new(size.0 as f32, size.1 as f32);
    room.inverse = room.view.view_proj.inverse();
    let mut pos = Vec::with_capacity((size.0 * size.1) as usize * 4);
    let mut nor = Vec::with_capacity(pos.capacity());
    for y in 0..size.1 as i32 {
        for x in 0..size.0 as i32 {
            match room.at(x, y) {
                Some((p, n)) => {
                    pos.extend([p.x, p.y, p.z, 1.0]);
                    nor.extend([n.x, n.y, n.z, 1.0]);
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
    let b = studio.bounce().expect("built");
    let timed = |count: u32, f: &dyn Fn(u32)| {
        let start = std::time::Instant::now();
        for i in 0..count {
            f(i);
            device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        }
        start.elapsed().as_secs_f64() * 1000.0 / count as f64
    };
    let gather = |frame: u32| {
        let mut encoder = device.create_command_encoder(&Default::default());
        let trace = Trace {
            view: room.view,
            prev_view_proj: room.view.view_proj,
            frame: frame + 1,
            gain: 1.0,
            decode: false,
            position: &position,
            normal: &normal,
            history: &history,
        };
        b.trace(&device, &queue, &mut encoder, &trace);
        queue.submit(Some(encoder.finish()));
    };
    let grid = Grid::around(Vec3::ZERO, Vec3::ONE);
    let bake = |i: u32| {
        let mut encoder = device.create_command_encoder(&Default::default());
        studio.bounce_bake(&queue, &mut encoder, (u64::from(i), grid, MAX_BATCH), |_, _| vec![0; 384], |_| {});
        queue.submit(Some(encoder.finish()));
    };
    let empty = |_: u32| {
        queue.submit(Some(device.create_command_encoder(&Default::default()).finish()));
    };
    timed(8, &gather);
    let base = timed(32, &empty);
    let ms = timed(64, &gather);
    let batch = timed(32, &bake);
    eprintln!(
        "on {}: gather at 1440x900 {ms:.3} ms a frame, a batch of {MAX_BATCH} probes captured empty and projected \
         {batch:.3} ms, {base:.3} ms for an empty submit",
        adapter.get_info().name
    );
}
