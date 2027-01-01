//! Every case is drawn with and without the shadow catcher: a pixel the model covers has to look the same in both.

use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use gpui::{size, DevicePixels};
use gpui_wgpu::wgpu;

use super::camera::Camera;
use super::lights::Flags;
use super::look::Look;
use super::renderer::{Overlay, Renderer};
use super::scene::{tests::block, Body, Scene};
use super::studio_look::{floor_of, StudioLook};
use super::trace::{feed, rooms::Room, TracePrefs};

const W: u32 = 320;
const H: u32 = 220;
const GROUND: [u8; 3] = [0xb0, 0xb4, 0xba];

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
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN | wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(desc);
    let adapter = now(instance.request_adapter(&Default::default())).expect("an adapter");
    let (device, queue) = now(adapter.request_device(&Default::default())).expect("a device");
    let float = super::shadow::float_targets(&adapter);
    let mut r = Renderer::on((Arc::new(device), Arc::new(queue)), float, wgpu::TextureFormat::Bgra8Unorm, 0, 0);
    r.set_background(GROUND);
    r
}

fn placed(id: &str, half: Vec3, m: Mat4) -> Arc<Body> {
    let mut b = block(-half, half, id);
    b.id = id.into();
    let each = |v: &mut Vec<f32>, f: &dyn Fn(Vec3) -> Vec3| {
        v.chunks_exact_mut(3).for_each(|p| p.copy_from_slice(&f(Vec3::from_slice(p)).to_array()));
    };
    each(&mut b.positions, &|p| m.transform_point3(p));
    each(b.normals.as_mut().unwrap(), &|n| m.transform_vector3(n));
    Arc::new(b)
}

fn yawed(at: Vec3, by: f32) -> Mat4 {
    Mat4::from_rotation_translation(Quat::from_rotation_z(by), at)
}

struct Case {
    name: &'static str,
    bodies: Vec<Arc<Body>>,
    moved: Option<(Vec<bool>, Mat4)>,
}

fn cases() -> Vec<Case> {
    let tilt = Mat4::from_rotation_translation(
        Quat::from_euler(glam::EulerRot::ZYX, 0.5, 0.35, 0.2),
        Vec3::new(14.0, -9.0, 1.0),
    );
    let stands = placed("a", Vec3::new(6.0, 4.0, 5.0), yawed(Vec3::new(8.0, -12.0, 8.0), 0.4));
    let beside = placed("b", Vec3::new(3.0, 4.0, 6.0), yawed(Vec3::new(21.0, -4.0, 9.0), 0.9));
    let down = |z: f32| Some((vec![false, true], Mat4::from_translation(Vec3::new(1.5, 1.0, z))));
    let two = || vec![stands.clone(), beside.clone()];
    vec![
        Case { name: "reaches", bodies: vec![placed("a", Vec3::new(7.0, 5.0, 8.0), tilt)], moved: None },
        Case { name: "rests", bodies: two(), moved: None },
        Case { name: "through", bodies: two(), moved: down(-7.0) },
        Case { name: "under", bodies: two(), moved: down(-15.0) },
    ]
}

fn overlay(c: &Case, floor: bool) -> Overlay {
    let look = StudioLook {
        room: Room::Softbox,
        pano: None,
        turn: 0.0,
        behind: false,
        key: [0.4, -0.6, 1.0],
        shadows: true,
        floor,
        placed: None,
        bloom: 0.0,
        refraction: Default::default(),
        rich: true,
    };
    Overlay { look: Look { studio: Some(look), ..Default::default() }, moved: c.moved.clone(), ..Default::default() }
}

fn drawn(r: &mut Renderer, scene: &mut Scene, c: &Case, cam: &Camera, over: &Overlay) -> Vec<u8> {
    scene.set(&c.bodies);
    super::clip::set_content(scene, None);
    let px = size(DevicePixels(W as i32), DevicePixels(H as i32));
    for _ in 0..500 {
        let got = r.picture(scene, cam, over, px);
        if !r.env_pending() && !r.uploading() {
            return got.read().expect("a picture");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the room never baked");
}

/// The tracer has no preview of a move, so it gets the carried mesh over the floor as it was.
fn traced(c: &Case, cam: &Camera, floor: bool) -> Vec<u8> {
    let mut scene = Scene::default();
    scene.set(&c.bodies);
    let (lo, hi) = scene.aabb().unwrap();
    let mut t = fundacad_tracer::Tracer::new(Default::default()).expect("a tracer");
    t.resize(W, H);
    let bodies: Vec<Body> = c
        .bodies
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let mut b = Body::clone(b);
            if let Some((_, m)) = c.moved.as_ref().filter(|(who, _)| who[i]) {
                b.positions
                    .chunks_exact_mut(3)
                    .for_each(|p| p.copy_from_slice(&m.transform_point3(Vec3::from_slice(p)).to_array()));
            }
            b
        })
        .collect();
    let descs = bodies.iter().map(|b| feed::body_desc(b, None, Flags::default(), &[])).collect();
    for key in t.set_bodies(descs) {
        let b = bodies.iter().find(|b| feed::mesh_key(b, &[]) == key).expect("asked for");
        t.add_mesh(&key, feed::mesh_of(b, &[]));
    }
    t.set_camera(feed::camera_of(cam, W as f32 / H as f32));
    let floor = floor_of(lo, hi).filter(|_| floor);
    let env = feed::Env::of(&TracePrefs::default());
    t.set_look(feed::look_of(
        1.0,
        crate::viewport::studio::Studio::default().key(),
        feed::background_of(GROUND),
        floor,
        Default::default(),
        env,
    ));
    t.set_environment(Some(feed::environment_of((Room::Softbox, None, false))));
    t.apply();
    t.render_samples(64);
    t.resolve()
}

/// How many pixels well inside the model differ by more than `slack` between the pictures, and how many there are.
fn hidden(with: &[u8], without: &[u8], slack: u8) -> (usize, usize) {
    let at = |p: &[u8], x: u32, y: u32| -> [u8; 3] { std::array::from_fn(|k| p[((y * W + x) * 4) as usize + k]) };
    let far = |a: [u8; 3], b: [u8; 3], s: u8| (0..3).any(|k| a[k].abs_diff(b[k]) > s);
    let open = at(without, 0, 0);
    let (mut bad, mut all) = (0, 0);
    for (x, y) in (3..H - 3).flat_map(|y| (3..W - 3).map(move |x| (x, y))) {
        let inside = (y - 3..=y + 3).all(|v| (x - 3..=x + 3).all(|u| far(at(without, u, v), open, 6)));
        if inside {
            all += 1;
            bad += usize::from(far(at(with, x, y), at(without, x, y), slack));
        }
    }
    (bad, all)
}

fn keep(name: &str, px: &[u8]) {
    let Some(dir) = std::env::var_os("FUNDA_FLOOR_SHOTS").map(std::path::PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    image::save_buffer(dir.join(format!("{name}.png")), px, W, H, image::ColorType::Rgba8).unwrap();
}

/// How many pixels off the model the floor darkens.
fn shaded(with: &[u8], without: &[u8]) -> usize {
    let open = &without[..3];
    let near = |a: &[u8], b: &[u8], s: u8| (0..3).all(|k| a[k].abs_diff(b[k]) <= s);
    with.chunks_exact(4).zip(without.chunks_exact(4)).filter(|(a, b)| near(b, open, 2) && !near(a, b, 12)).count()
}

/// The straight view's eye stands past the model, so it is under the floor when it looks down and over it when up.
fn view(pitch: f32, flat: bool) -> Camera {
    let mut cam = Camera { target: Vec3::new(14.0, -8.0, 4.0), yaw: -0.9, pitch, distance: 75.0 };
    if flat {
        cam.target -= (cam.eye() - cam.target) * 2.0;
        assert!(cam.eye().z * pitch < 0.0);
    }
    cam
}

#[test]
#[ignore = "needs a GPU"]
fn the_floor_hides_no_part_of_a_model_from_above_or_below() {
    let (mut r, mut scene) = (renderer(), Scene::default());
    let mut wrong = Vec::new();
    for (c, flat) in cases().iter().flat_map(|c| [(c, false), (c, true)]) {
        super::display::set_sketch_flat(flat);
        for (side, pitch) in [("above", 0.45), ("below", -0.45)] {
            let cam = view(pitch, flat);
            let real = [true, false].map(|f| drawn(&mut r, &mut scene, c, &cam, &overlay(c, f)));
            let path = [true, false].map(|f| traced(c, &cam, f));
            for (view, [with, without]) in [("realtime", real), ("traced", path)] {
                let name = format!("{}-{side}-{view}{}", c.name, if flat { "-flat" } else { "" });
                keep(&name, &with);
                keep(&format!("{name}-open"), &without);
                let ((bad, all), shade) = (hidden(&with, &without, 24), shaded(&with, &without));
                eprintln!("{name}: {bad} of {all}, shade on {shade}");
                assert!(all > 1500, "{name}: the model shows on {all} pixels");
                if bad * 200 > all {
                    wrong.push(format!("{name}: {bad} of {all} hidden"));
                }
                if (side == "above") != (shade > 100) || (side == "below" && shade > 0) {
                    wrong.push(format!("{name}: shade on {shade}"));
                }
            }
        }
    }
    super::display::set_sketch_flat(false);
    assert!(wrong.is_empty(), "the floor covers the model or lost its shade: {wrong:#?}");
}
