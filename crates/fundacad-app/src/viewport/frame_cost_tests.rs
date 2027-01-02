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
    // A debug build turns on the validation a shipped one runs without.
    desc.flags = wgpu::InstanceFlags::empty();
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
        placed: None,
        bloom: 0.0,
        refraction: super::refract::Refraction::Full,
        rich: std::env::var_os("FUNDA_COST_MODEL").is_none(),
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
#[ignore = "needs a GPU, set FUNDA_COST_MESH for the reported model, FUNDA_COST_MODEL for the Model workspace"]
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

/// A screw like part: a tall ribbed drum of `n` sides and `rings` bands, with an outline at each end.
fn drum(at: Vec3, r: f32, h: f32, (n, rings): (u32, u32), id: String) -> Body {
    let mut b = Body { id, ..Default::default() };
    let mut normals = Vec::new();
    let mut lines = vec![Vec::new(); 2];
    for ring in 0..=rings {
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            let wide = r * (1.0 + 0.04 * (ring % 2) as f32);
            let p = at + out * wide + Vec3::Z * (h * ring as f32 / rings as f32);
            b.positions.extend(p.to_array());
            normals.extend(out.to_array());
            if ring == 0 || ring == rings {
                lines[usize::from(ring > 0)].extend(p.to_array());
            }
            if ring < rings {
                let (p, q) = (ring * n + i, ring * n + (i + 1) % n);
                b.indices.extend([p, q, q + n, p, q + n, p + n]);
                b.face_ids.extend([0, 0]);
            }
        }
    }
    for line in lines {
        b.edges.counts.push(line.len() as u32 / 3 + 1);
        b.edges.points.extend(line.iter().chain(&line[..3]));
    }
    b.normals = Some(normals);
    b.face_owners = vec![Some("ex1".into())];
    b
}

/// Two assemblies of small parts, and six parts of nearly a million triangles each.
fn big_models() -> [(&'static str, Vec<Arc<Body>>); 3] {
    let parts = (0..4000).map(|i| {
        let at = Vec3::new((i % 20) as f32 * 14.0 - 97.0, (i / 20 % 20) as f32 * 13.0 + 6.0, (i / 400) as f32 * 21.0);
        Arc::new(drum(at, 5.0, 17.0, (48, 4), format!("body{i}")))
    });
    let dense = (0..6).map(|i| {
        let at = Vec3::new((i % 3) as f32 * 70.0 - 31.0, (i / 3) as f32 * 65.0 + 9.0, i as f32 * 4.0);
        Arc::new(drum(at, 28.0, 90.0, (1200, 370), format!("body{i}")))
    });
    [
        ("1100 parts", parts.clone().take(1100).collect()),
        ("4000 parts", parts.collect()),
        ("5.3 M triangles", dense.collect()),
    ]
}

fn median<T: Ord + Copy>(samples: &mut [T]) -> T {
    *samples.select_nth_unstable(samples.len() / 2).1
}

fn visible_runs(c: &Case, cam: &Camera, aspect: f32) -> (usize, usize) {
    let mut count = 0;
    let mut runs = 0;
    for run in c.scene.bodies.chunks(64) {
        let shown = run.iter().filter(|b| b.extent.is_none_or(|(lo, hi)| !cam.box_off_screen(lo, hi, aspect))).count();
        count += shown;
        runs += usize::from(shown > 0);
    }
    (count, runs)
}

const FRAMES: u32 = 201;

/// Keep whole runs hidden throughout the turn. For timing only, as this also changes the bounce bake.
fn close_runs(c: &Case, aspect: f32) -> Vec<super::lights::Flags> {
    let mut flags = Vec::new();
    for run in c.scene.bodies.chunks(64) {
        let camera = (1..9 + FRAMES).any(|n| {
            let cam = turned(&c.cam, n);
            run.iter().any(|b| b.extent.is_none_or(|(lo, hi)| !cam.box_off_screen(lo, hi, aspect)))
        });
        flags.extend(run.iter().map(|_| super::lights::Flags { camera, ..Default::default() }));
    }
    flags
}

fn turning_cost(r: &mut Renderer, gpu: &Gpu, c: &Case, over: &Overlay, px: (u32, u32)) {
    let ms = |t: std::time::Duration| t.as_secs_f64() * 1e3;
    let (mut shown, mut runs): (Vec<_>, Vec<_>) =
        (9..9 + FRAMES).map(|n| visible_runs(c, &turned(&c.cam, n), px.0 as f32 / px.1 as f32)).unzip();
    println!("{}, {} visible in {} runs", c.name, median(&mut shown), median(&mut runs));
    settle(r, gpu, c, over, px);
    for round in 1..=3 {
        for n in 1..=8 {
            r.render(&c.scene, &turned(&c.cam, n), over, None, &[], device_px(px));
        }
        gpu.0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let (mut cpu, mut wall, mut bodies) = (Vec::new(), Vec::new(), Vec::new());
        let mut draws = Vec::new();
        for n in 9..9 + FRAMES {
            let cam = turned(&c.cam, n);
            let t = Instant::now();
            r.render(&c.scene, &cam, over, None, &[], device_px(px));
            cpu.push(t.elapsed());
            gpu.0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            wall.push(t.elapsed());
            let (count, time) = r.frame_cost();
            draws.push(count);
            bodies.push(time);
        }
        println!(
            "  round {round}, median of {FRAMES}: cpu {:.3} body {:.3} wall {:.3} ms, {} draws",
            ms(median(&mut cpu)),
            ms(median(&mut bodies)),
            ms(median(&mut wall)),
            median(&mut draws)
        );
    }
}

/// Where a turning frame of a big model goes, fitted and close to its upper corner.
#[test]
#[ignore = "needs a GPU, for comparing two builds"]
fn the_big_model_cost() {
    use super::display::{Display, ViewMode};
    use super::studio::Workspace;

    super::display::set_sketch_flat(true);
    let only = std::env::var("FUNDA_COST_ONLY").unwrap_or_default();
    let (w, h) = (2560u32, 1440u32);
    let px = (w, h);
    for (at, (name, bodies)) in big_models().into_iter().enumerate().filter(|(_, m)| m.0.contains(&only)) {
        let mut scene = Scene::default();
        scene.revision = 500 + at as u64 * 10;
        scene.set(&bodies);
        super::clip::set_content(&scene, None);
        let (lo, hi) = scene.aabb().unwrap();
        let mut fitted = Camera::default();
        fitted.fit_box(lo, hi, px.0 as f32 / px.1 as f32);
        let close =
            Camera { target: Vec3::new(lo.x + 10.0, lo.y + 10.0, hi.z - 7.0), distance: 18.0, ..fitted.clone() };
        let blue = Finish { metallic: 0.0, roughness: 0.6, ..Finish::plain(0x2f66d0) };
        let mut c = Case { name, finishes: vec![blue; bodies.len()], scene, cam: fitted.clone() };
        let (mut r, gpu) = renderer(true);
        for (look, view_mode, workspace) in [
            ("Matcap", ViewMode::Matcap, Workspace::Model),
            ("Realtime in Model", ViewMode::Realtime, Workspace::Model),
            ("Realtime in Render", ViewMode::Realtime, Workspace::Render),
        ] {
            let mut display = Display::default();
            display.view_mode = view_mode;
            display.workspace = workspace;
            display.matcap_tint = true;
            if workspace == Workspace::Render {
                display.studio.shadows = true;
                display.studio.ground = super::studio::Ground::Shadow;
            }
            let over = Overlay { look: Look::of(&display), edges: true, ..overlay(&c) };
            for (view, cam) in [("fitted", &fitted), ("close", &close)] {
                c.cam = cam.clone();
                print!("{look}, {view}, {w}x{h}, ");
                turning_cost(&mut r, &gpu, &c, &over, px);
            }
            if view_mode == ViewMode::Realtime && bodies.len() == 1100 {
                let flags = close_runs(&c, w as f32 / h as f32);
                print!("{look}, close control with {} parts, ", flags.iter().filter(|f| f.camera).count());
                turning_cost(&mut r, &gpu, &c, &Overlay { flags, ..over.clone() }, px);
            }
            c.cam = fitted.clone();
            // The timestamp query set fits only a short sample of the motion quality levels.
            const N: u32 = 16;
            for (level, scale, thin) in [("full", 1.0, 0.0), ("thin", 1.0, 1.0), ("half", 0.5, 0.0), ("both", 0.5, 1.0)]
            {
                let over = Overlay { thin_edges: thin, ..over.clone() };
                let px = ((w as f32 * scale) as u32, (h as f32 * scale) as u32);
                settle(&mut r, &gpu, &c, &over, px);
                for n in 1..=8 {
                    r.render(&c.scene, &turned(&c.cam, n), &over, None, &[], device_px(px));
                }
                gpu.0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                super::pass_time::start(&gpu.0, &gpu.1);
                let (began, mut cpu) = (Instant::now(), 0.0);
                for n in 0..N {
                    let t = Instant::now();
                    r.render(&c.scene, &turned(&c.cam, 9 + n), &over, None, &[], device_px(px));
                    cpu += t.elapsed().as_secs_f64() * 1e3;
                    gpu.0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                }
                let wall = began.elapsed().as_secs_f64() * 1e3 / f64::from(N);
                let parts = super::pass_time::take(&gpu.0, &gpu.1);
                let sum = parts.iter().map(|p| p.1).sum::<f64>() / f64::from(N);
                println!("{name}, {look}, {level}: gpu {sum:.2} cpu {:.2} wall {wall:.2}", cpu / f64::from(N));
                for (n, ms) in parts.into_iter().filter(|_| level == "full") {
                    println!("    {:6.2}  {n}", ms / f64::from(N));
                }
            }
        }
    }
    super::display::set_sketch_flat(false);
}

/// What the window does for a turning frame of a big model before the renderer sees it.
#[gpui::test]
#[ignore = "for comparing two builds"]
fn the_big_model_cost_before_the_renderer(app: &mut gpui::TestAppContext) {
    use gpui::AppContext as _;
    for (name, bodies) in big_models() {
        let v = app.update(|cx| cx.new(|_| super::Viewport::new()));
        v.update(app, |v, _| {
            v.scene.set(&bodies);
            for mode in [super::display::ViewMode::Matcap, super::display::ViewMode::Realtime] {
                v.win.display.view_mode = mode;
                const N: u32 = 20;
                let (mut tick, mut overlay) = (0.0, 0.0);
                for _ in 0..N {
                    let t = Instant::now();
                    v.tick(false);
                    tick += t.elapsed().as_secs_f64() * 1e3 / f64::from(N);
                    let t = Instant::now();
                    let o = v.overlay(0);
                    std::hint::black_box((o.clone() == o, o));
                    overlay += t.elapsed().as_secs_f64() * 1e3 / f64::from(N);
                }
                println!("{name}, {mode:?}: tick {tick:.2} overlay {overlay:.2}");
            }
        });
    }
}
