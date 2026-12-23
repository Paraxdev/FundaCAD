use super::*;
use crate::viewport::panorama::{hold, id_of, import_bytes, radiance, PanoLook};
use crate::viewport::studio_look;
use crate::viewport::trace::rooms;
use crate::viewport::trace::{feed, TracePrefs};
use gpui_wgpu::wgpu::{self, naga};

const W: u32 = 192;
const H: u32 = 108;

/// A picture no two directions of which look alike: a red to blue sweep round the horizon under a green zenith, with
/// a white sun a quarter turn round.
fn picture() -> Pano {
    let (width, height) = (512, 256);
    let rgb = (0..width * height)
        .map(|i| {
            let (u, v) = ((i % width) as f32 / width as f32, (i / width) as f32 / height as f32);
            let sun = (u - 0.25).abs() < 0.02 && (v - 0.45).abs() < 0.04;
            let round = (1.0 - (2.0 * u - 1.0).abs()) * 0.6;
            if sun {
                [3.0; 3]
            } else {
                [0.05 + round, 0.6 * (1.0 - v), 0.05 + 0.5 * u]
            }
        })
        .collect();
    Pano { width, height, rgb }
}

fn look(pano: Option<PanoLook>, turn: f32) -> StudioLook {
    StudioLook {
        room: Room::Softbox,
        pano,
        turn,
        behind: true,
        key: [0.4, -0.6, 1.0],
        shadows: false,
        floor: false,
        bloom: 0.0,
        refraction: Default::default(),
    }
}

fn camera() -> Camera {
    Camera { target: Vec3::new(0.0, 0.0, 10.0), yaw: 0.7, pitch: 0.1, distance: 45.0 }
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

fn devices() -> Vec<(String, wgpu::Device, wgpu::Queue)> {
    let picks = [
        (wgpu::Backends::VULKAN, false),
        (wgpu::Backends::DX12, true),
        (wgpu::Backends::DX12, false),
        (wgpu::Backends::METAL, false),
    ];
    let mut out = Vec::new();
    for (backends, fxc) in picks {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        if fxc {
            desc.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
        }
        let instance = wgpu::Instance::new(desc);
        let Ok(adapter) = now(instance.request_adapter(&Default::default())) else { continue };
        let Ok((device, queue)) = now(adapter.request_device(&Default::default())) else { continue };
        out.push((format!("{:?} fxc {fxc}", adapter.get_info().backend), device, queue));
    }
    out
}

/// The pass drawn alone as the Realtime view draws it, four samples resolved, RGBA rows from the top.
fn drawn(device: &wgpu::Device, queue: &wgpu::Queue, l: &StudioLook, cam: &Camera) -> Vec<u8> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let depth = wgpu::TextureFormat::Depth24PlusStencil8;
    let size = wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 };
    let target = |format, samples, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
            view_formats: &[],
        })
    };
    let none = wgpu::TextureUsages::empty();
    let (msaa, out) = (target(format, 4, none), target(format, 1, wgpu::TextureUsages::COPY_SRC));
    let z = target(depth, 4, none).create_view(&Default::default());
    let mut b = EnvBackdrop::new(device);
    let u = uniforms(cam, W as f32 / H as f32, l, 1.0, true);
    assert!(b.prepare(device, queue, source_of(l), &u, (format, depth, 4), true));
    let row = (W * 4).next_multiple_of(256);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * H),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &msaa.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: Some(&out.create_view(&Default::default())),
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Discard },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &z,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
            }),
            ..Default::default()
        });
        b.record(&mut pass, 4);
    }
    encoder.copy_texture_to_buffer(
        out.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(H) },
        },
        size,
    );
    queue.submit(Some(encoder.finish()));
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let bytes = buffer.slice(..).get_mapped_range().expect("mapped");
    bytes.chunks_exact(row as usize).flat_map(|r| r[..(W * 4) as usize].to_vec()).collect()
}

/// The tracer's picture of the same view, with a chrome ball when `ball`.
fn traced(p: &TracePrefs, cam: &Camera, ball: bool) -> Vec<u8> {
    let mut t = fundacad_tracer::Tracer::new(Default::default()).expect("a tracer");
    t.resize(W, H);
    if ball {
        let mesh = crate::viewport::trace::studio_ball::ball();
        let chrome =
            fundacad_tracer::PageMaterial { metalness: Some(1.0), roughness: Some(0.05), ..Default::default() };
        let mut bodies = crate::viewport::trace::studio_ball::bodies(chrome);
        bodies.truncate(1);
        for key in t.set_bodies(bodies) {
            t.add_mesh(&key, mesh.clone());
        }
    }
    t.set_camera(feed::camera_of(cam, W as f32 / H as f32));
    t.set_look(feed::look_of(
        1.0,
        crate::viewport::studio::Studio::default().key(),
        [0.02; 3],
        None,
        Default::default(),
        feed::Env::of(p),
    ));
    let pano = p.pano.map(PanoLook::unturned);
    t.set_environment(Some(feed::environment_of((p.room, pano, p.behind && pano.is_none()))));
    t.apply();
    t.render_samples(32);
    t.resolve()
}

fn keep(name: &str, px: &[u8]) {
    let dir = std::env::temp_dir().join("fundacad-env");
    std::fs::create_dir_all(&dir).unwrap();
    image::save_buffer(dir.join(name), px, W, H, image::ColorType::Rgba8).unwrap();
}

/// The mean gap of the shown light once each view's own display curve is undone: a plain 2.2 power in Realtime, sRGB
/// in the tracer, which part visibly in the dark tones.
fn light_apart(real: &[u8], path: &[u8]) -> f32 {
    let srgb = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let shown = |px: &[u8], f: &dyn Fn(f32) -> f32| -> Vec<u8> {
        px.iter().map(|b| (f(*b as f32 / 255.0) * 255.0).round() as u8).collect()
    };
    apart(&shown(real, &|v| v.powf(2.2)), &shown(path, &srgb))
}

/// The middle of the picture, all of it on the ball.
fn middle(px: &[u8]) -> Vec<u8> {
    (H / 2 - 16..H / 2 + 16).flat_map(|y| px[((y * W + W / 2 - 16) * 4) as usize..][..128].to_vec()).collect()
}

fn apart(a: &[u8], b: &[u8]) -> f32 {
    let n = (a.len() / 4 * 3) as f32;
    let of = |(x, y): (&[u8], &[u8])| (0..3).map(|i| x[i].abs_diff(y[i]) as f32).sum::<f32>();
    a.chunks_exact(4).zip(b.chunks_exact(4)).map(of).sum::<f32>() / n
}

#[test]
fn the_backdrop_shader_validates() {
    let module = naga::front::wgsl::parse_str(&source()).expect("parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
        .validate(&module)
        .expect("validates");
}

#[test]
fn the_eye_rays_follow_the_camera_and_a_flat_view_looks_through_the_same_lens() {
    let cam = camera();
    let u = uniforms(&cam, 1.5, &look(None, 0.0), 1.0, true);
    let forward = (cam.target - cam.eye()).normalize();
    assert!((ray(&u, [0.0, 0.0]) - forward).length() < 1e-5);
    let p = cam.eye() + ray(&u, [0.5, -0.25]) * 40.0;
    let c = cam.projection(1.5) * cam.view() * p.extend(1.0);
    assert!((c.x / c.w - 0.5).abs() < 1e-3 && (c.y / c.w + 0.25).abs() < 1e-3);
    crate::viewport::display::set_sketch_flat(true);
    let flat = uniforms(&cam, 1.5, &look(None, 0.0), 1.0, true);
    crate::viewport::display::set_sketch_flat(false);
    assert_eq!(flat, u);
}

#[test]
fn a_room_picture_holds_the_rooms_light_the_way_a_panorama_is_read() {
    let p = panorama::of_room(Room::None);
    for d in [Vec3::new(0.3, -0.8, 0.2), Vec3::new(-0.6, 0.1, -0.7), Vec3::Z] {
        let d = d.normalize();
        let (got, want) = (panorama::sample(&p, panorama::uv(d, 0.0)), rooms::radiance(Room::None, d.into()));
        (0..3).for_each(|i| assert!((got[i] - want[i]).abs() < 1e-3, "{d}: {got:?} {want:?}"));
    }
}

#[test]
#[ignore = "needs a GPU"]
fn the_backdrop_builds_everywhere_and_draws_the_turned_panorama() {
    let id = 0x5a11_0000_0000_0101;
    let held = hold(id, picture());
    let devices = devices();
    assert!(!devices.is_empty(), "no adapter");
    let cam = camera();
    for (name, device, queue) in devices {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        for turn in [0.0, 90.0] {
            let at = PanoLook { id, turn, exposure: -0.5 };
            let l = look(Some(at), 0.0);
            let px = drawn(&device, &queue, &l, &cam);
            let u = uniforms(&cam, W as f32 / H as f32, &l, 1.0, true);
            for (x, y) in [(20u32, 20u32), (96, 54), (170, 90)] {
                let ndc = [(x as f32 + 0.5) / W as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / H as f32 * 2.0];
                let want = radiance(&held.full, at, ray(&u, ndc));
                let got = &px[((y * W + x) * 4) as usize..][..3];
                // Undo the display curve and the tone map, which is a plain offset under its shoulder.
                let lin: Vec<f32> = got.iter().map(|b| (*b as f32 / 255.0).powf(2.2)).collect();
                let back = feed::inverse_neutral([lin[0], lin[1], lin[2]]);
                (0..3).for_each(|i| assert!((back[i] - want[i]).abs() < 0.03, "{name} {x} {y}: {back:?} {want:?}"));
            }
        }
        let error = now(scope.pop());
        assert!(error.is_none(), "{name}: {error:?}");
        eprintln!("backdrop drew on {name}");
    }
}

#[test]
#[ignore = "needs a GPU"]
fn an_imported_hdr_changes_the_light_and_the_backdrop_alike_in_both_views() {
    let dir = std::env::temp_dir().join("fundacad-env-blobs");
    std::fs::create_dir_all(&dir).unwrap();
    let file = panorama::encode(&picture()).unwrap();
    let got = import_bytes(&file, &dir).expect("imports");
    let id = id_of(&got.hash);
    hold(id, got.pano);
    let (_, device, queue) = devices().remove(0);
    let cam = camera();
    let room = TracePrefs { room: Room::Softbox, behind: true, ..Default::default() };
    for flat in [false, true] {
        crate::viewport::display::set_sketch_flat(flat);
        let tag = if flat { "ortho" } else { "persp" };
        let mut seen = Vec::new();
        for (name, turn, pano) in
            [("room", 0.0, false), ("room-120", 120.0, false), ("hdr", 0.0, true), ("hdr-120", 120.0, true)]
        {
            let at = pano.then_some(PanoLook { id, turn, exposure: 0.0 });
            let p = TracePrefs { pano: at, turn, ..room };
            let real = drawn(&device, &queue, &look(at, turn), &cam);
            let path = traced(&p, &cam, false);
            keep(&format!("{tag}-{name}-realtime.png"), &real);
            keep(&format!("{tag}-{name}-traced.png"), &path);
            let ball = traced(&p, &cam, true);
            keep(&format!("{tag}-{name}-ball.png"), &ball);
            let gap = light_apart(&real, &path);
            eprintln!("{tag} {name}: gap {gap}");
            assert!(gap < 2.0, "{tag} {name}: the two views differ by {gap}");
            assert!(apart(&middle(&ball), &middle(&path)) > 4.0, "{tag} {name}: the ball shows");
            seen.push((real, middle(&ball), studio_look::uniforms(look(at, turn), None).sh));
        }
        for (a, b) in [(0, 1), (0, 2), (2, 3)] {
            assert!(apart(&seen[a].0, &seen[b].0) > 4.0, "{tag}: backdrops {a} and {b}");
            assert!(apart(&seen[a].1, &seen[b].1) > 4.0, "{tag}: lit balls {a} and {b}");
            assert_ne!(seen[a].2, seen[b].2, "{tag}: Realtime light {a} and {b}");
        }
    }
    crate::viewport::display::set_sketch_flat(false);
}
