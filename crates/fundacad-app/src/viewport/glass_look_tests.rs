//! Realtime glass against the path traced picture of the same model, camera and light.

use std::sync::Arc;

use glam::Vec3;
use gpui::{size, DevicePixels};
use gpui_wgpu::wgpu;

use super::camera::Camera;
use super::display::set_sketch_flat;
use super::lights::Flags;
use super::look::Look;
use super::material::{self, Finish};
use super::refract::Refraction;
use super::renderer::{Overlay, Renderer};
use super::scene::{tests::block, Body, Scene};
use super::studio_look::{floor_of, StudioLook};
use super::trace::{feed, rooms::Room, TracePrefs};

#[path = "print_look_tests.rs"]
mod print_look_tests;
#[path = "wear_look_tests.rs"]
mod wear_look_tests;

const DARK: [u8; 3] = [23, 26, 31];
const LIGHT: [u8; 3] = [0xd8, 0xdb, 0xe0];
const BRIGHTNESS: f32 = 1.65;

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

fn renderer() -> Renderer {
    timed_renderer().0
}

fn timed_renderer() -> (Renderer, Option<Clock>) {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN | wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(desc);
    let adapter = now(instance.request_adapter(&Default::default())).expect("an adapter");
    let limits = wgpu::Limits { max_texture_dimension_2d: 8192, ..Default::default() };
    let clocks = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    let clocks = clocks & adapter.features();
    let (device, queue) = now(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: limits,
        required_features: clocks,
        ..Default::default()
    }))
    .expect("a device");
    let (device, queue) = (Arc::new(device), Arc::new(queue));
    let float = super::shadow::float_targets(&adapter);
    let clock = clocks
        .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
        .then(|| Clock { device: device.clone(), queue: queue.clone() });
    println!("on {}", adapter.get_info().name);
    (Renderer::on((device, queue), float, wgpu::TextureFormat::Bgra8Unorm, 0, 0), clock)
}

struct Clock {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
}

impl Clock {
    /// Milliseconds the GPU spends on what `work` submits, whatever else the processor is busy with.
    fn ms(&self, work: impl FnOnce()) -> f64 {
        let set = self.device.create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        let buffer = |usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        let resolved = buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
        let read = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let stamp = |at: u32| {
            let mut e = self.device.create_command_encoder(&Default::default());
            e.write_timestamp(&set, at);
            if at == 1 {
                e.resolve_query_set(&set, 0..2, &resolved, 0);
                e.copy_buffer_to_buffer(&resolved, 0, &read, 0, 16);
            }
            self.queue.submit([e.finish()]);
        };
        stamp(0);
        work();
        stamp(1);
        read.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("a mapping"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("the queue");
        let bytes = read.slice(..).get_mapped_range().expect("mapped");
        let t: Vec<u64> = bytes.chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
        (t[1] - t[0]) as f64 * f64::from(self.queue.get_timestamp_period()) / 1e6
    }
}

fn body(id: &str, positions: Vec<Vec3>, normals: Vec<Vec3>, indices: Vec<u32>) -> Body {
    Body {
        id: id.into(),
        positions: positions.iter().flat_map(|p| p.to_array()).collect(),
        normals: Some(normals.iter().flat_map(|p| p.to_array()).collect()),
        face_ids: vec![0; indices.len() / 3],
        indices,
        face_owners: vec![Some(id.into())],
        ..Default::default()
    }
}

/// A closed profile turned round z, `ring` its points as (radius, height) with their normals, outward to the left.
fn turned(id: &str, at: Vec3, ring: &[([f32; 2], [f32; 2])], around: u32) -> Body {
    let (mut p, mut n, mut ix) = (vec![], vec![], vec![]);
    for i in 0..=around {
        let (s, c) = (i as f32 / around as f32 * std::f32::consts::TAU).sin_cos();
        for ([r, z], [nr, nz]) in ring {
            p.push(at + Vec3::new(r * c, r * s, *z));
            n.push(Vec3::new(nr * c, nr * s, *nz));
        }
    }
    let m = ring.len() as u32;
    for i in 0..around {
        for j in 0..m - 1 {
            let (a, b) = (i * m + j, (i + 1) * m + j);
            for t in [[a, b, b + 1], [a, b + 1, a + 1]] {
                let [x, y, z] = t.map(|k| p[k as usize]);
                if (y - x).cross(z - x).length() > 1e-6 {
                    ix.extend(t);
                }
            }
        }
    }
    body(id, p, n, ix)
}

fn ball(id: &str, at: Vec3, r: f32) -> Body {
    let ring: Vec<_> = (0..=48)
        .map(|i| {
            let (s, c) = (i as f32 / 48.0 * std::f32::consts::PI).sin_cos();
            ([r * s, -r * c], [s, -c])
        })
        .collect();
    turned(id, at, &ring, 96)
}

fn cup(id: &str, at: Vec3, (outer, inner, high, floor): (f32, f32, f32, f32)) -> Body {
    let line = |a: [f32; 2], b: [f32; 2], n: [f32; 2]| [(a, n), (b, n)];
    let ring: Vec<_> = [
        line([0.0, 0.0], [outer, 0.0], [0.0, -1.0]),
        line([outer, 0.0], [outer, high], [1.0, 0.0]),
        line([outer, high], [inner, high], [0.0, 1.0]),
        line([inner, high], [inner, floor], [-1.0, 0.0]),
        line([inner, floor], [0.0, floor], [0.0, 1.0]),
    ]
    .concat();
    turned(id, at, &ring, 96)
}

fn glass(roughness: f32, tint: Option<(u32, f32)>) -> Finish {
    let (absorption_color, absorption_distance) = tint.unwrap_or((0xffffff, 0.0));
    Finish {
        metallic: 0.0,
        roughness,
        transmission_weight: 1.0,
        absorption_color,
        absorption_distance,
        ..Finish::plain(0xffffff)
    }
}

struct Case {
    name: String,
    bodies: Vec<(Arc<Body>, Finish)>,
    cam: Camera,
    back: [u8; 3],
    room: Room,
    behind: bool,
}

fn framed(bodies: &[(Arc<Body>, Finish)], aspect: f32) -> Camera {
    let mut scene = Scene::default();
    scene.set(&bodies.iter().map(|b| b.0.clone()).collect::<Vec<_>>());
    let (lo, hi) = scene.aabb().unwrap();
    let mut cam = Camera::default();
    cam.fit_box(lo, hi, aspect);
    cam
}

fn teapot() -> Option<Body> {
    let path = std::env::var_os("FUNDA_GLASS_POT")?;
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

fn cases(aspect: f32) -> Vec<Case> {
    let red = Finish { metallic: 1.0, roughness: 0.35, ..Finish::plain(0xd0402a) };
    let blue = Finish { metallic: 0.0, roughness: 0.6, ..Finish::plain(0x2f66d0) };
    let block = |lo: [f32; 3], hi: [f32; 3], id: &str| {
        let mut b = block(lo.into(), hi.into(), id);
        b.id = id.into();
        Arc::new(b)
    };
    type Parts = Vec<(Arc<Body>, Option<Finish>)>;
    let mut shapes: Vec<(&str, Parts)> = vec![
        (
            "ball",
            vec![
                (Arc::new(ball("ball", Vec3::new(4.0, -7.0, 22.0), 20.0)), None),
                (block([-60.0, 20.0, 0.0], [-10.0, 34.0, 40.0], "wall"), Some(blue)),
            ],
        ),
        (
            "cup",
            vec![
                (Arc::new(cup("cup", Vec3::new(10.0, -12.0, 0.0), (20.0, 17.0, 46.0, 4.0))), None),
                (block([-34.0, 18.0, 0.0], [0.0, 44.0, 30.0], "block"), Some(red.clone())),
            ],
        ),
    ];
    shapes.push((
        "nest",
        vec![
            (Arc::new(cup("cup", Vec3::new(10.0, -12.0, 0.0), (20.0, 17.0, 46.0, 4.0))), None),
            (block([4.0, -20.0, 5.0], [15.0, -8.0, 26.0], "block"), Some(red)),
            (Arc::new(ball("ball", Vec3::new(-26.0, 22.0, 18.0), 17.0)), None),
        ],
    ));
    if let Some(p) = teapot() {
        shapes.push(("pot", vec![(Arc::new(p), None)]));
    }
    let finishes =
        [("clear", glass(0.0, None)), ("tinted", glass(0.0, Some((0x3f9f6a, 12.0)))), ("frosted", glass(0.35, None))];
    let mut out = vec![];
    for (shape, parts) in &shapes {
        for (finish, g) in &finishes {
            let bodies: Vec<_> =
                parts.iter().map(|(b, f)| (b.clone(), f.clone().unwrap_or_else(|| g.clone()))).collect();
            let cam = framed(&bodies, aspect);
            for (tag, back, room, behind) in [
                ("dark", DARK, Room::None, false),
                ("light", LIGHT, Room::None, false),
                ("room", DARK, Room::Softbox, true),
            ] {
                let name = format!("{shape}-{finish}-{tag}");
                out.push(Case { name, bodies: bodies.clone(), cam: cam.clone(), back, room, behind });
            }
        }
    }
    out
}

fn studio(c: &Case, refraction: Refraction) -> StudioLook {
    StudioLook {
        room: c.room,
        pano: None,
        turn: 0.0,
        behind: c.behind,
        key: super::studio::Studio::default().key(),
        shadows: true,
        floor: true,
        placed: None,
        bloom: 0.0,
        refraction,
        rich: true,
    }
}

fn overlay(c: &Case, refraction: Refraction) -> Overlay {
    Overlay {
        look: Look { studio: Some(studio(c, refraction)), brightness: BRIGHTNESS, ..Default::default() },
        materials: c.bodies.iter().map(|(_, f)| material::gpu(Some(f))).collect(),
        ..Default::default()
    }
}

fn drawn((r, scene): (&mut Renderer, &mut Scene), c: &Case, (w, h): (u32, u32), refraction: Refraction) -> Vec<u8> {
    scene.set(&c.bodies.iter().map(|b| b.0.clone()).collect::<Vec<_>>());
    super::clip::set_content(scene, None);
    r.set_background(c.back);
    let px = size(DevicePixels(w as i32), DevicePixels(h as i32));
    for _ in 0..500 {
        let got = r.picture(scene, &c.cam, &overlay(c, refraction), px);
        if !r.env_pending() && !r.uploading() {
            return got.read().expect("a picture");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the room never baked");
}

fn traced(c: &Case, (w, h): (u32, u32), samples: u32) -> Vec<u8> {
    let mut scene = Scene::default();
    scene.set(&c.bodies.iter().map(|b| b.0.clone()).collect::<Vec<_>>());
    let (lo, hi) = scene.aabb().unwrap();
    super::clip::set_content(&scene, None);
    let mut t = fundacad_tracer::Tracer::new(Default::default()).expect("a tracer");
    t.resize(w, h);
    let descs = c.bodies.iter().map(|(b, f)| feed::body_desc(b, Some(f), Flags::default(), &[])).collect();
    for key in t.set_bodies(descs) {
        let (b, _) = c.bodies.iter().find(|(b, _)| feed::mesh_key(b, &[]) == key).expect("asked for");
        t.add_mesh(&key, feed::mesh_of(b, &[]));
    }
    t.set_camera(feed::camera_of(&c.cam, w as f32 / h as f32));
    let env = feed::Env::of(&TracePrefs { room: c.room, behind: c.behind, ..Default::default() });
    let mut look = feed::look_of(
        BRIGHTNESS,
        super::studio::Studio::default().key(),
        feed::background_of(c.back),
        floor_of(lo, hi),
        Default::default(),
        env,
    );
    look.bounces = 16;
    t.set_look(look);
    t.set_environment(Some(feed::environment_of((c.room, None, c.behind))));
    t.apply();
    for _ in 0..samples.div_ceil(64) {
        t.render_samples(64);
    }
    t.resolve()
}

fn keep(name: &str, px: &[u8], (w, h): (u32, u32)) {
    let Some(dir) = std::env::var_os("FUNDA_GLASS_SHOTS").map(std::path::PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    image::save_buffer(dir.join(format!("{name}.png")), px, w, h, image::ColorType::Rgba8).unwrap();
}

/// The case for another renderer to draw, beside its picture.
fn dump(c: &Case) {
    let Some(dir) = std::env::var_os("FUNDA_GLASS_DUMP").map(std::path::PathBuf::from) else { return };
    let mut scene = Scene::default();
    scene.set(&c.bodies.iter().map(|b| b.0.clone()).collect::<Vec<_>>());
    let (lo, hi) = scene.aabb().unwrap();
    let bodies: Vec<_> = c
        .bodies
        .iter()
        .map(|(b, f)| {
            serde_json::json!({
                "id": b.id, "positions": b.positions, "normals": b.normals, "indices": b.indices,
                "faceIds": b.face_ids, "color": f.base_color, "metallic": f.metallic, "roughness": f.roughness,
                "transmission": f.transmission_weight, "absorption_color": f.absorption_color,
                "absorption_distance": f.absorption_distance,
            })
        })
        .collect();
    let j = serde_json::json!({
        "bodies": bodies, "lo": lo.to_array(), "hi": hi.to_array(), "eye": c.cam.eye().to_array(),
        "target": c.cam.target.to_array(), "half": c.cam.distance * (super::camera::fov_y() * 0.5).tan(),
        "light": c.back == LIGHT,
    });
    std::fs::write(dir.join(format!("{}.json", c.name)), j.to_string()).unwrap();
}

#[test]
#[ignore = "needs a GPU, set FUNDA_GLASS_SHOTS and FUNDA_GLASS_POT"]
fn the_glass_pictures_for_the_eye() {
    set_sketch_flat(std::env::var_os("FUNDA_GLASS_PERSP").is_none());
    let at = (1200, 714);
    let mut r = renderer();
    let mut scene = Scene::default();
    let only = std::env::var("FUNDA_GLASS_ONLY").unwrap_or_default();
    let tag = std::env::var("FUNDA_GLASS_TAG").unwrap_or("now".into());
    let traces = std::env::var_os("FUNDA_GLASS_TRACE").is_some();
    for c in cases(at.0 as f32 / at.1 as f32) {
        if !c.name.contains(&only) {
            continue;
        }
        dump(&c);
        keep(&format!("{}-{tag}", c.name), &drawn((&mut r, &mut scene), &c, at, Refraction::Full), at);
        if traces {
            keep(&format!("{}-traced", c.name), &traced(&c, at, 1024), at);
        }
    }
    set_sketch_flat(false);
}

/// How long the glass takes at the size of a large window: the frame with it less the frame with the same shape solid.
#[test]
#[ignore = "needs a GPU, set FUNDA_GLASS_POT"]
fn the_glass_timing() {
    set_sketch_flat(true);
    let at = (3700, 2200);
    let (mut r, clock) = timed_renderer();
    let clock = clock.expect("timestamps");
    let mut scene = Scene::default();
    let px = size(DevicePixels(at.0 as i32), DevicePixels(at.1 as i32));
    for c in cases(at.0 as f32 / at.1 as f32).iter().filter(|c| c.name.ends_with("clear-dark")) {
        drawn((&mut r, &mut scene), c, at, Refraction::Full);
        let mut ms = |look: Overlay| {
            let mut one = || {
                clock.ms(|| {
                    r.picture(&scene, &c.cam, &look, px);
                })
            };
            let mut all: Vec<f64> = (0..24).map(|_| one()).skip(4).collect();
            all.sort_by(f64::total_cmp);
            // A picture blends as many frames as a view that holds still.
            all[all.len() / 4] / f64::from(super::jitter::FRAMES)
        };
        let mut solid = overlay(c, Refraction::Full);
        solid.materials = c.bodies.iter().map(|_| material::gpu(Some(&Finish::plain(0x808080)))).collect();
        let (none, walk, bend) = (ms(solid), ms(overlay(c, Refraction::Full)), ms(overlay(c, Refraction::Cheap)));
        println!("{}: frame {none:.2} ms solid, walk +{:.2}, bend +{:.2}", c.name, walk - none, bend - none);
    }
    set_sketch_flat(false);
}

/// Mean colors the tracer gives 24 pixel squares inside the glass at 1200x714, 1024 samples, by square center.
type Patch = ([usize; 2], [f32; 3]);
const TRACED: [(&str, [Patch; 5]); 6] = [
    (
        "ball-clear-light",
        [
            ([640, 330], [85.0, 87.0, 90.0]),
            ([640, 470], [50.0, 80.0, 152.0]),
            ([560, 470], [138.0, 141.0, 145.0]),
            ([690, 360], [61.0, 62.0, 65.0]),
            ([740, 440], [49.0, 70.0, 123.0]),
        ],
    ),
    (
        "ball-tinted-light",
        [
            ([640, 330], [32.0, 37.0, 37.0]),
            ([640, 470], [18.0, 20.0, 23.0]),
            ([560, 470], [102.0, 107.0, 108.0]),
            ([690, 360], [17.0, 21.0, 22.0]),
            ([740, 440], [18.0, 21.0, 23.0]),
        ],
    ),
    (
        "ball-frosted-light",
        [
            ([640, 330], [153.0, 154.0, 157.0]),
            ([640, 470], [111.0, 123.0, 163.0]),
            ([560, 470], [135.0, 138.0, 142.0]),
            ([690, 360], [79.0, 84.0, 100.0]),
            ([740, 440], [83.0, 94.0, 129.0]),
        ],
    ),
    (
        "cup-clear-light",
        [
            ([600, 270], [112.0, 54.0, 53.0]),
            ([600, 370], [58.0, 50.0, 53.0]),
            ([600, 470], [70.0, 71.0, 74.0]),
            ([480, 400], [204.0, 207.0, 212.0]),
            ([600, 600], [106.0, 104.0, 108.0]),
        ],
    ),
    (
        "cup-tinted-light",
        [
            ([600, 270], [66.0, 41.0, 21.0]),
            ([600, 370], [29.0, 36.0, 33.0]),
            ([600, 470], [25.0, 46.0, 39.0]),
            ([480, 400], [172.0, 189.0, 185.0]),
            ([600, 600], [79.0, 81.0, 84.0]),
        ],
    ),
    (
        "cup-frosted-light",
        [
            ([600, 270], [122.0, 74.0, 74.0]),
            ([600, 370], [112.0, 108.0, 111.0]),
            ([600, 470], [107.0, 106.0, 108.0]),
            ([480, 400], [191.0, 193.0, 198.0]),
            ([600, 600], [154.0, 154.0, 157.0]),
        ],
    ),
];

#[test]
#[ignore = "needs a GPU"]
fn glass_shows_the_colors_the_tracer_does() {
    set_sketch_flat(true);
    let at = (1200, 714);
    let mut r = renderer();
    let mut scene = Scene::default();
    let cases = cases(at.0 as f32 / at.1 as f32);
    let (mut sum, mut count) = (0.0, 0.0);
    for (name, squares) in TRACED {
        let c = cases.iter().find(|c| c.name == name).expect("a case");
        let px = drawn((&mut r, &mut scene), c, at, Refraction::Full);
        for ([x, y], want) in squares {
            let mut got = [0.0f32; 3];
            for (i, j) in (y - 12..y + 12).flat_map(|j| (x - 12..x + 12).map(move |i| (i, j))) {
                let p = (j * at.0 as usize + i) * 4;
                (0..3).for_each(|k| got[k] += f32::from(px[p + k]) / 576.0);
            }
            let off = (0..3).map(|k| (got[k] - want[k]).abs()).fold(0.0, f32::max);
            // The fill casts no shadow on the Realtime floor and the key a softer one, so shade seen through glass stays lighter.
            assert!(off < 39.0, "{name} at {x},{y}: {got:?}, the tracer has {want:?}");
            sum += off;
            count += 1.0;
        }
    }
    set_sketch_flat(false);
    assert!(sum / count < 16.0, "{} off on average", sum / count);
}

/// How much gray jumps from one pixel to the next over `x` by `y`, past the run of the pixels round it.
fn stripes(px: &[u8], w: usize, x: std::ops::Range<usize>, y: std::ops::Range<usize>) -> f32 {
    let gray = |x: usize, y: usize| {
        let p = &px[(y * w + x) * 4..];
        0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
    };
    let count = x.len() * y.len();
    let bent = |a: f32, b: f32, c: f32| (a + c - 2.0 * b).abs();
    let sum: f32 = y
        .flat_map(|j| x.clone().map(move |i| (i, j)))
        .map(|(i, j)| {
            let across = bent(gray(i - 1, j), gray(i, j), gray(i + 1, j));
            across.max(bent(gray(i, j - 1), gray(i, j), gray(i, j + 1)))
        })
        .sum();
    sum / count as f32
}

#[test]
#[ignore = "needs a GPU"]
fn a_glass_cup_on_the_floor_has_a_smooth_base_and_no_rings_round_it() {
    set_sketch_flat(true);
    let at = (1200, 714);
    let (mut r, mut scene) = (renderer(), Scene::default());
    let mut found = vec![];
    for c in cases(at.0 as f32 / at.1 as f32).iter().filter(|c| c.name.starts_with("cup-clear")) {
        let px = drawn((&mut r, &mut scene), c, at, Refraction::Full);
        let w = at.0 as usize;
        for (what, x, y, most) in [("middle", 560..640, 582..592, 1.0), ("left", 490..505, 560..580, 7.0)] {
            found.push((format!("{} base {what}", c.name), stripes(&px, w, x, y), most));
        }
        // Ripples are wider than a pixel: columns under the cup, each against its mean 6 pixels either way.
        let gray = |x: usize, y: usize| f32::from(px[(y * w + x) * 4 + 1]);
        let mean = |y: usize| (560..640).map(|x| gray(x, y)).sum::<f32>() / 80.0;
        let ripple = (636..690).map(|y| (mean(y - 6) + mean(y + 6) - 2.0 * mean(y)).abs()).fold(0.0, f32::max);
        found.push((format!("{} floor", c.name), ripple, 2.5));
    }
    set_sketch_flat(false);
    println!("{found:#?}");
    assert!(found.iter().all(|(_, got, most)| got < most), "{found:#?}");
}

#[test]
#[ignore = "needs a GPU"]
fn glass_shades_the_floor_as_dark_as_the_tracer_has_it() {
    set_sketch_flat(true);
    let at = (600, 400);
    let (mut r, mut scene) = (renderer(), Scene::default());
    let bodies = vec![
        (Arc::new(ball("ball", Vec3::new(4.0, -7.0, 32.0), 12.0)), glass(0.0, None)),
        (Arc::new(ball("other", Vec3::new(-50.0, -40.0, 3.0), 3.0)), glass(0.0, None)),
        (Arc::new(ball("foot", Vec3::new(70.0, 35.0, 3.0), 3.0)), glass(0.0, None)),
    ];
    let cam = framed(&bodies, 1.5);
    let mut off = vec![];
    for (back, room, behind) in [(LIGHT, Room::None, false), (DARK, Room::None, false), (LIGHT, Room::Softbox, true)] {
        let c = Case { name: "hung".into(), bodies: bodies.clone(), cam: cam.clone(), back, room, behind };
        let shots = [drawn((&mut r, &mut scene), &c, at, Refraction::Full), traced(&c, at, 256)];
        keep(&format!("hung-{room:?}-{}-new", back[0]), &shots[0], at);
        keep(&format!("hung-{room:?}-{}-traced", back[0]), &shots[1], at);
        // The key's shadow on the floor: from the ball along the light down to it.
        let key = Vec3::from(super::studio::Studio::default().key()).normalize();
        let floor = Vec3::new(4.0, -7.0, 32.0) - key * (32.0 / key.z);
        let p = (cam.projection(1.5) * cam.view()).project_point3(floor);
        let (x, y) = (((p.x * 0.5 + 0.5) * 600.0) as usize, ((0.5 - p.y * 0.5) * 400.0) as usize);
        let mean = |px: &[u8]| {
            let all = (y - 4..y + 4).flat_map(|j| (x - 4..x + 4).map(move |i| (j * 600 + i) * 4 + 1));
            all.map(|k| f32::from(px[k])).sum::<f32>() / 64.0
        };
        off.push((format!("{room:?} {}", back[0]), x, y, mean(&shots[0]), mean(&shots[1])));
    }
    set_sketch_flat(false);
    println!("{off:#?}");
    assert!(off.iter().all(|(_, _, _, got, want)| (got - want).abs() < 14.0), "{off:#?}");
}

#[test]
#[ignore = "needs a GPU"]
fn cut_glass_looks_the_same_whatever_order_its_triangles_are_drawn_in() {
    let at = (600, 400);
    let (mut r, mut scene) = (renderer(), Scene::default());
    let one = cup("cup", Vec3::new(10.0, -12.0, 0.0), (20.0, 17.0, 46.0, 4.0));
    let mut other = Body::clone(&one);
    other.indices = one.indices.chunks(3).rev().flatten().copied().collect();
    let [a, b] = [one, other].map(|b| {
        let bodies = vec![(Arc::new(b), glass(0.0, None))];
        let cam = framed(&bodies, 1.5);
        let c = Case { name: "cut".into(), bodies, cam, back: LIGHT, room: Room::None, behind: false };
        scene.set(&[c.bodies[0].0.clone()]);
        super::clip::set_content(&scene, None);
        r.set_background(c.back);
        let over = Overlay { clip: Some([-0.6, 0.8, 0.1, -8.0]), ..overlay(&c, Refraction::Full) };
        let px = size(DevicePixels(at.0), DevicePixels(at.1));
        r.picture(&scene, &c.cam, &over, px).read().expect("a picture")
    });
    keep("cut-one", &a, (at.0 as u32, at.1 as u32));
    keep("cut-other", &b, (at.0 as u32, at.1 as u32));
    let off = a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 24)).count();
    assert!(off < 60, "{off} pixels follow the draw order");
}

/// One picture of `bodies` in the light room with the overlay changed by `with`.
fn shot(
    (r, scene): (&mut Renderer, &mut Scene),
    bodies: &[(Arc<Body>, Finish)],
    cam: &Camera,
    at: (u32, u32),
    refraction: Refraction,
    with: &dyn Fn(&mut Overlay),
) -> Vec<u8> {
    let c = Case {
        name: String::new(),
        bodies: bodies.to_vec(),
        cam: cam.clone(),
        back: LIGHT,
        room: Room::None,
        behind: false,
    };
    drawn((r, scene), &c, at, refraction);
    let mut look = overlay(&c, refraction);
    with(&mut look);
    let px = size(DevicePixels(at.0 as i32), DevicePixels(at.1 as i32));
    r.picture(scene, cam, &look, px).read().expect("a picture")
}

/// The pixels whose colors changed by more than 12 of 255.
fn changed(a: &[u8], b: &[u8]) -> Vec<usize> {
    let pairs = a.chunks(4).zip(b.chunks(4)).enumerate();
    pairs.filter(|(_, (a, b))| (0..3).any(|k| a[k].abs_diff(b[k]) > 12)).map(|(i, _)| i).collect()
}

fn clear_ball() -> Vec<(Arc<Body>, Finish)> {
    vec![(Arc::new(ball("g", Vec3::new(3.0, -5.0, 20.0), 15.0)), glass(0.0, None))]
}

#[test]
#[ignore = "needs a GPU, set FUNDA_GLASS_SHOTS for the pictures"]
fn a_lamp_and_emission_show_on_clear_glass_in_both_ways() {
    set_sketch_flat(true);
    let at = (600, 400);
    let (mut r, mut scene) = (renderer(), Scene::default());
    let solo = clear_ball();
    let cam = framed(&solo, 1.5);
    let dir = (cam.eye() - cam.target).normalize();
    let lamp = |kind| {
        let mut l = super::lights::Light::new(kind, "l", "l");
        l.position = [f64::from(dir.x * 60.0 + 25.0), f64::from(dir.y * 60.0), 55.0];
        l.direction = [0, 1, 2].map(|k| [3.0, -5.0, 20.0][k] - l.position[k]);
        (l.color, l.power, l.radius, l.size) = (0x00ff00, 40.0, 3.0, [20.0, 20.0]);
        l
    };
    let mut glowing = solo.clone();
    (glowing[0].1.base_color, glowing[0].1.emission_strength) = (0xff4020, 1.0);
    let mut tinted = glowing.clone();
    tinted[0].1.emission_strength = 0.0;
    for refraction in [Refraction::Full, Refraction::Cheap] {
        let mut take = |b: &[_], with: &dyn Fn(&mut Overlay)| shot((&mut r, &mut scene), b, &cam, at, refraction, with);
        let plain = take(&solo, &|_| {});
        for kind in [super::lights::Kind::Point, super::lights::Kind::Area] {
            let l = lamp(kind);
            let lit = take(&solo, &|o| o.lights = vec![l.clone()]);
            keep(&format!("lamp-{kind:?}-{refraction:?}"), &lit, at);
            let green = changed(&plain, &lit).iter().filter(|&&i| lit[i * 4 + 1] > plain[i * 4 + 1]).count();
            println!("{refraction:?}, {kind:?}: {green} pixels greener");
            assert!(green > 10, "{refraction:?}, {kind:?}: {green}");
        }
        let (glow, dull) = (take(&glowing, &|_| {}), take(&tinted, &|_| {}));
        keep(&format!("glow-{refraction:?}"), &glow, at);
        let n = changed(&glow, &dull).len();
        println!("{refraction:?}: the glow changes {n} pixels");
        assert!(n > 5000, "{refraction:?}: {n}");
    }
    set_sketch_flat(false);
}

#[test]
#[ignore = "needs a GPU, set FUNDA_GLASS_SHOTS for the pictures"]
fn glass_shows_through_a_half_opaque_body_and_the_body_through_glass() {
    set_sketch_flat(true);
    let at = (600, 400);
    let (mut r, mut scene) = (renderer(), Scene::default());
    let mut red = clear_ball();
    red[0].1 = glass(0.0, Some((0xc01010, 40.0)));
    let mid = Vec3::new(3.0, -5.0, 20.0);
    let view = framed(&red, 1.5);
    let dir = (view.eye() - view.target).normalize();
    let flat = |o: &mut Overlay| {
        let s = o.look.studio.as_mut().unwrap();
        (s.floor, s.shadows) = (false, false);
    };
    for (side, way) in [("front", 30.0), ("behind", -30.0)] {
        let p = mid + dir * way;
        let mut b = crate::inspect::tests::solid(p - Vec3::splat(5.0), p + Vec3::splat(5.0));
        b.id = "pane".into();
        let pane = (Arc::new(b), Finish { alpha: 0.3, ..Finish::plain(0x2f66d0) });
        let cam = framed(&[red[0].clone(), pane.clone()], 1.5);
        for list in [vec![red[0].clone(), pane.clone()], vec![pane.clone(), red[0].clone()]] {
            let first = list[0].0.id.clone();
            let mut take = |b: &[_]| shot((&mut r, &mut scene), b, &cam, at, Refraction::Full, &flat);
            let (both, bare) = (take(&list), take(&red));
            let alone = take(std::slice::from_ref(&pane));
            keep(&format!("pane-{side}-{first}-first"), &both, at);
            let empty = &alone[..4];
            let under: Vec<usize> = (0..(at.0 * at.1) as usize)
                .filter(|&i| (0..3).any(|k| alone[i * 4 + k].abs_diff(empty[k]) > 12))
                .filter(|&i| (0..3).any(|k| bare[i * 4 + k].abs_diff(empty[k]) > 40))
                .collect();
            let lit = |v: u8| crate::viewport::look::linear(u32::from(v), 1.0)[2];
            let mean = |px: &[u8]| {
                let light = |k: usize| under.iter().map(|&i| lit(px[i * 4 + k])).sum::<f32>();
                Vec3::new(light(0), light(1), light(2)) / under.len() as f32
            };
            let (with, pane_only, ball_only) = (mean(&both), mean(&alone), mean(&bare));
            println!(
                "{side}, {first} first, {} pixels: {with:.3}, pane {pane_only:.3}, ball {ball_only:.3}",
                under.len()
            );
            assert!(under.len() > 500);
            if side == "front" {
                let void = Vec3::from([0, 1, 2].map(|k| lit(empty[k])));
                let want = pane_only + 0.7 * (ball_only - void);
                assert!((with - want).abs().max_element() < 0.03, "{first} first: {with} for {want}");
            } else {
                assert!(with.x > 2.0 * with.y && with.y < 0.5 * pane_only.y, "{first} first: the ball is cut out");
                assert!(changed(&both, &bare).len() > 500, "{first} first: the pane is lost");
            }
        }
    }
    set_sketch_flat(false);
}

#[test]
#[ignore = "needs a GPU, set FUNDA_GLASS_SHOTS for the pictures"]
fn a_graph_the_printed_look_and_body_colors_show_on_clear_glass_in_both_ways() {
    set_sketch_flat(true);
    let at = (600, 400);
    let (mut r, mut scene) = (renderer(), Scene::default());
    let solo = clear_ball();
    let cam = framed(&solo, 1.5);
    let graph = |j: serde_json::Value| {
        let all = serde_json::json!({"id": "m", "color": "#ffffff", "surfaceGraph": {"nodes": [
            {"id": "n", "type": "noise", "params": {"scale": 6}}, j,
            {"id": "o", "type": "output", "in": {"surface": "b"}}], "output": "o"}});
        wear_look_tests::finish(all).graph
    };
    let rough = graph(serde_json::json!({"id": "b", "type": "principled", "in": {"roughness": "n"}}));
    let color = wear_look_tests::finish(serde_json::json!({"id": "m", "color": "#ffffff", "surfaceGraph": {"nodes": [
        {"id": "n", "type": "noise", "params": {"scale": 6}},
        {"id": "r", "type": "colorramp", "in": {"t": "n"}, "params": {"stops": "0:#ff2010;1:#1020ff"}},
        {"id": "b", "type": "principled", "in": {"baseColor": "r"}},
        {"id": "o", "type": "output", "in": {"surface": "b"}}], "output": "o"}}))
    .graph;
    type With<'a> = &'a dyn Fn(&mut Overlay);
    let ways: [(&str, With, usize); 4] = [
        ("roughness", &|o| o.graphs = vec![rough.clone()], 5000),
        ("color", &|o| o.graphs = vec![color.clone()], 20000),
        ("printed", &|o| o.look.printed = 0.6, 5000),
        ("body-colors", &|o| o.look.body_colors = true, 20000),
    ];
    for refraction in [Refraction::Full, Refraction::Cheap] {
        let mut take = |with: &dyn Fn(&mut Overlay)| shot((&mut r, &mut scene), &solo, &cam, at, refraction, with);
        let plain = take(&|_| {});
        for (name, with, least) in ways {
            let got = take(with);
            keep(&format!("{name}-{refraction:?}"), &got, at);
            let n = changed(&plain, &got).len();
            println!("{refraction:?}: {name} changes {n} pixels");
            assert!(n > least || refraction == Refraction::Cheap, "{refraction:?}: {name} changes {n} pixels");
        }
        assert_eq!(changed(&plain, &take(&|_| {})).len(), 0, "{refraction:?}: the skins stay behind");
    }
    set_sketch_flat(false);
}
