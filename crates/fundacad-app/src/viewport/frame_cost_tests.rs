//! What a Realtime frame costs, per part on the GPU and as a whole on the CPU, at the size of a large window.

use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use gpui::{size, DevicePixels, Size};
use gpui_wgpu::wgpu;

use super::blur::Panel;
use super::camera::Camera;
use super::look::Look;
use super::material::{self, Finish};
use super::renderer::{Overlay, Renderer};
use super::scene::{tests::block, Body, Scene};
use super::studio_look::StudioLook;
use super::trace::rooms::Room;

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

type Gpu = (Arc<wgpu::Device>, Arc<wgpu::Queue>);

fn renderer(timed: bool) -> (Renderer, Gpu) {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN | wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(desc);
    let options =
        wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() };
    let adapter = now(instance.request_adapter(&options)).expect("an adapter");
    let features = match timed {
        true => wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
        false => wgpu::Features::empty(),
    };
    let limits = wgpu::Limits { max_texture_dimension_2d: 8192, ..Default::default() };
    let (device, queue) = now(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: limits,
        required_features: features,
        ..Default::default()
    }))
    .expect("a device");
    println!("{}", adapter.get_info().name);
    let gpu = (Arc::new(device), Arc::new(queue));
    let float = super::shadow::float_targets(&adapter);
    let began = Instant::now();
    let r = Renderer::on(gpu.clone(), float, wgpu::TextureFormat::Bgra8Unorm, 0, 0);
    println!("renderer made in {:.0} ms", began.elapsed().as_secs_f64() * 1e3);
    (r, gpu)
}

/// The mesh the engine sends for the document the report was made with.
fn teapot() -> Option<Body> {
    let path = std::env::var_os("FUNDA_COST_MESH")?;
    let j: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let b = &j["result"]["bodies"][0];
    let f = |k: &str| b[k].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect::<Vec<_>>();
    let u = |k: &str| b[k].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect::<Vec<_>>();
    Some(Body {
        id: "pot".into(),
        positions: f("positions"),
        normals: Some(f("normals")),
        indices: u("indices"),
        face_ids: u("faceIds"),
        ..Default::default()
    })
}

struct Case {
    name: &'static str,
    finishes: Vec<Finish>,
    scene: Scene,
    cam: Camera,
}

fn cases(aspect: f32) -> Vec<Case> {
    let glass =
        Finish { metallic: 0.0, roughness: 0.35, transmission_weight: 1.0, dispersion: 0.5, ..Finish::plain(0xffffff) };
    let metal = Finish { metallic: 1.0, roughness: 0.3, ..Finish::plain(0xc0c4cc) };
    let blue = Finish { metallic: 0.0, roughness: 0.6, ..Finish::plain(0x2f66d0) };
    let pot =
        Arc::new(teapot().unwrap_or_else(|| block(Vec3::new(4.0, -7.0, 0.0), Vec3::new(120.0, 80.0, 190.0), "pot")));
    let mut wall = block(Vec3::new(-90.0, 90.0, 0.0), Vec3::new(60.0, 120.0, 150.0), "wall");
    wall.id = "wall".into();
    let wall = Arc::new(wall);
    let mut out = Vec::new();
    for (name, zoom, bodies, finishes) in [
        ("opaque", 1.0, vec![pot.clone()], vec![metal.clone()]),
        ("glass", 1.0, vec![pot.clone()], vec![glass.clone()]),
        ("close opaque", 0.35, vec![pot.clone()], vec![metal]),
        ("close glass", 0.35, vec![pot.clone()], vec![glass.clone()]),
        ("close glass and wall", 0.35, vec![pot, wall], vec![glass, blue]),
    ] {
        let mut scene = Scene::default();
        // The renderer tells scenes apart by their revision alone.
        scene.revision = out.len() as u64 * 10 + aspect.to_bits() as u64 % 7 * 1000;
        scene.set(&bodies);
        super::clip::set_content(&scene, None);
        let (lo, hi) = scene.aabb().unwrap();
        let mut cam = Camera::default();
        cam.fit_box(lo, hi, aspect);
        cam.distance *= zoom;
        out.push(Case { name, finishes, scene, cam });
    }
    out
}

fn overlay(c: &Case) -> Overlay {
    let studio = StudioLook {
        room: Room::None,
        pano: None,
        turn: 0.0,
        behind: false,
        key: super::studio::Studio::default().key(),
        shadows: true,
        floor: true,
        bloom: 0.0,
        refraction: super::refract::Refraction::Full,
    };
    Overlay {
        look: Look { studio: Some(studio), brightness: 1.65, ..Default::default() },
        materials: c.finishes.iter().map(|f| material::gpu(Some(f))).collect(),
        ..Default::default()
    }
}

fn device_px((w, h): (u32, u32)) -> Size<DevicePixels> {
    size(DevicePixels(w as i32), DevicePixels(h as i32))
}

/// Two glass panels down the sides, as the app has over the view.
fn panels((w, h): (u32, u32)) -> Vec<Panel> {
    let (w, h) = (w as f32, h as f32);
    [[20.0, 80.0, 420.0, h * 0.6], [w - 520.0, 80.0, 500.0, h * 0.8]]
        .map(|rect| Panel { rect, radius: 20.0, alpha: 1.0 })
        .to_vec()
}

fn turned(cam: &Camera, n: u32) -> Camera {
    Camera { yaw: cam.yaw + n as f32 * 0.004, pitch: cam.pitch + (n as f32 * 0.05).sin() * 0.02, ..cam.clone() }
}

/// Draws the view at rest until nothing waits, so the bakes stay out of what is measured.
fn settle(r: &mut Renderer, gpu: &Gpu, c: &Case, over: &Overlay, px: (u32, u32)) {
    r.set_frost(panels(px), 1.5);
    r.set_background([0xe6, 0xe8, 0xec]);
    super::clip::set_content(&c.scene, None);
    for _ in 0..2000 {
        r.render(&c.scene, &c.cam, over, None, &[], device_px(px));
        gpu.0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        if !r.env_pending() && !r.uploading() && !r.converging() {
            return;
        }
    }
    panic!("the view never settled");
}

#[test]
#[ignore = "needs a GPU, set FUNDA_COST_MESH for the reported model"]
fn the_frame_cost() {
    super::display::set_sketch_flat(true);
    let (mut r, gpu) = renderer(true);
    let only = std::env::var("FUNDA_COST_ONLY").unwrap_or_default();
    for px in [(1920, 1080), (3700, 2200)] {
        for c in cases(px.0 as f32 / px.1 as f32).iter().filter(|c| c.name.contains(&only)) {
            let over = overlay(c);
            let began = Instant::now();
            settle(&mut r, &gpu, c, &over, px);
            println!("\n{} {}x{}, settled in {:.0} ms", c.name, px.0, px.1, began.elapsed().as_secs_f64() * 1e3);
            for moving in [true, false] {
                let mut best: Option<(f64, f64, f64, Vec<(&str, f64)>)> = None;
                for round in 0..3 {
                    const N: u32 = 24;
                    let mut at = 0;
                    if moving {
                        for _ in 0..12 {
                            at += 1;
                            r.render(&c.scene, &turned(&c.cam, at + round * 100), &over, None, &[], device_px(px));
                        }
                    } else {
                        // One turn away and back starts the still frames over.
                        r.render(&c.scene, &turned(&c.cam, 1), &over, None, &[], device_px(px));
                    }
                    gpu.0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                    super::pass_time::start(&gpu.0, &gpu.1);
                    let (began, mut cpu) = (Instant::now(), 0.0);
                    for _ in 0..N {
                        at += 1;
                        let cam = if moving { turned(&c.cam, at + round * 100) } else { c.cam.clone() };
                        let t = Instant::now();
                        r.render(&c.scene, &cam, &over, None, &[], device_px(px));
                        cpu += t.elapsed().as_secs_f64() * 1e3;
                        gpu.0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                    }
                    let wall = began.elapsed().as_secs_f64() * 1e3 / f64::from(N);
                    let parts: Vec<_> = super::pass_time::take(&gpu.0, &gpu.1)
                        .into_iter()
                        .map(|(n, ms)| (n, ms / f64::from(N)))
                        .collect();
                    let sum = parts.iter().map(|p| p.1).sum::<f64>();
                    if best.as_ref().is_none_or(|b| sum < b.0) {
                        best = Some((sum, cpu / f64::from(N), wall, parts));
                    }
                }
                let (sum, cpu, wall, parts) = best.unwrap();
                println!("  {}: gpu {sum:.2} cpu {cpu:.2} wall {wall:.2}", if moving { "moving" } else { "still" });
                for (n, ms) in parts {
                    println!("    {ms:6.2}  {n}");
                }
            }
        }
    }
    super::display::set_sketch_flat(false);
}

/// The live view while it turns and once it rests, for comparing two builds.
#[test]
#[ignore = "needs a GPU, set FUNDA_COST_SHOTS and FUNDA_COST_MESH"]
fn the_frame_pictures() {
    let Some(dir) = std::env::var_os("FUNDA_COST_SHOTS").map(std::path::PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    super::display::set_sketch_flat(true);
    let (mut r, gpu) = renderer(false);
    for px in [(1920, 1080), (3700, 2200)] {
        for c in &cases(px.0 as f32 / px.1 as f32) {
            let over = overlay(c);
            settle(&mut r, &gpu, c, &over, px);
            let keep = |r: &Renderer, name: &str| {
                let file = dir.join(format!("{}-{}-{name}.png", c.name.replace(' ', "-"), px.0));
                let rgba = r.shown().read().expect("a picture");
                image::save_buffer(file, &rgba, px.0, px.1, image::ColorType::Rgba8).unwrap();
            };
            keep(&r, "still");
            for n in 1..=20 {
                r.render(&c.scene, &turned(&c.cam, n), &over, None, &[], device_px(px));
            }
            keep(&r, "moving");
            r.render(&c.scene, &turned(&c.cam, 20), &over, None, &[], device_px(px));
            keep(&r, "stopped");
        }
    }
    super::display::set_sketch_flat(false);
}
