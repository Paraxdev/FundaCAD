//! The studio's pipelines built aside, and the depth filled before its bodies are lit.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::Vec3;
use gpui::{size, DevicePixels, Size};
use gpui_wgpu::wgpu;

use super::camera::Camera;
use super::look::Look;
use super::material::{self, Finish};
use super::renderer::{Overlay, Renderer};
use super::scene::{tests::block, Body, Scene};
use super::studio_look::StudioLook;
use super::trace::rooms::Room;

const W: u32 = 240;
const H: u32 = 180;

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

/// Serial on the driver, including when several tests build the same large pipelines for the first time.
pub(super) fn on_backends(mut check: impl FnMut(wgpu::Adapter, wgpu::Device, wgpu::Queue)) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for backends in [wgpu::Backends::VULKAN, wgpu::Backends::GL] {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        let instance = wgpu::Instance::new(desc);
        let Ok(adapter) = now(instance.request_adapter(&Default::default())) else {
            eprintln!("skipped: no {backends:?} adapter");
            continue;
        };
        let (device, queue) = now(adapter.request_device(&Default::default())).expect("device");
        check(adapter, device, queue);
    }
}

pub(super) fn renderer() -> Renderer {
    renderer_with(wgpu::Backends::VULKAN | wgpu::Backends::METAL, |a| a.limits())
}

fn renderer_with(backends: wgpu::Backends, limits: impl Fn(&wgpu::Adapter) -> wgpu::Limits) -> Renderer {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    let instance = wgpu::Instance::new(desc);
    let adapter = now(instance.request_adapter(&Default::default())).expect("an adapter");
    let asked = wgpu::DeviceDescriptor { required_limits: limits(&adapter), ..Default::default() };
    let (device, queue) = now(adapter.request_device(&asked)).expect("a device");
    let float = super::shadow::float_targets(&adapter);
    let mut r = Renderer::on((Arc::new(device), Arc::new(queue)), float, wgpu::TextureFormat::Bgra8Unorm, 0, 0);
    r.set_background([0xb0, 0xb4, 0xba]);
    r
}

fn px() -> Size<DevicePixels> {
    size(DevicePixels(W as i32), DevicePixels(H as i32))
}

fn body(id: &str, lo: Vec3, hi: Vec3) -> Arc<Body> {
    let mut b = block(lo, hi, id);
    b.id = id.into();
    Arc::new(b)
}

fn view(bodies: &[Arc<Body>]) -> (Scene, Camera) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    // The renderer tells scenes apart by their revision alone.
    let mut scene = Scene::default();
    scene.revision = NEXT.fetch_add(100, Ordering::Relaxed);
    scene.set(bodies);
    super::clip::set_content(&scene, None);
    let (lo, hi) = scene.aabb().unwrap();
    let mut cam = Camera::default();
    cam.fit_box(lo, hi, W as f32 / H as f32);
    (scene, cam)
}

fn overlay(colors: &[u32], realtime: bool) -> Overlay {
    let studio = realtime.then(|| StudioLook {
        room: Room::None,
        pano: None,
        turn: 0.0,
        behind: false,
        key: [0.4, -0.6, 1.0],
        shadows: true,
        floor: true,
        placed: None,
        bloom: 0.0,
        refraction: Default::default(),
        rich: true,
    });
    let finish = |c: &u32| material::gpu(Some(&Finish { metallic: 0.0, roughness: 0.6, ..Finish::plain(*c) }));
    Overlay {
        look: Look { studio, ..Default::default() },
        materials: colors.iter().map(finish).collect(),
        ..Default::default()
    }
}

fn pictured(r: &mut Renderer, (scene, cam): &(Scene, Camera), over: &Overlay) -> Vec<u8> {
    for _ in 0..500 {
        let got = r.picture(scene, cam, over, px());
        if !r.env_pending() && !r.uploading() {
            return got.read().expect("a picture");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the view never settled");
}

/// The mean difference per channel and the largest one.
fn apart(a: &[u8], b: &[u8]) -> (f64, u8) {
    let each = || a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
    (each().map(f64::from).sum::<f64>() / a.len() as f64, each().max().unwrap())
}

#[test]
#[ignore = "needs a GPU"]
fn the_view_draws_plain_until_the_studio_is_built_aside() {
    let v = view(&[body("a", Vec3::ZERO, Vec3::new(30.0, 20.0, 15.0))]);
    let (plain, real) = (overlay(&[0x2f66d0], false), overlay(&[0x2f66d0], true));
    let mut at_once = renderer();
    let shown = |r: &mut Renderer, over: &Overlay| {
        r.render(&v.0, &v.1, over, None, &[], px());
        r.shown().read().expect("a picture")
    };
    let want_plain = shown(&mut at_once, &plain);
    let want = pictured(&mut at_once, &v, &real);
    assert!(apart(&want_plain, &want).0 > 1.0, "the two looks differ");

    let mut r = renderer();
    let held = Arc::new(AtomicBool::new(true));
    let hold = held.clone();
    r.build_aside(move || hold.load(Ordering::Relaxed));
    let first = shown(&mut r, &real);
    assert!(r.env_pending(), "another frame is asked for");
    assert!(r.preparing(), "the view says what it waits for");
    assert_eq!(apart(&first, &want_plain), (0.0, 0));
    let card = r.picture(&v.0, &v.1, &plain, px()).read().expect("a picture");
    assert_eq!(apart(&card, &want_plain), (0.0, 0), "a plain picture does not wait");
    assert!(!r.studio_built() && r.env_pending(), "the view still waits after it");
    held.store(false, Ordering::Relaxed);
    let (mut tries, mut worst) = (0, Duration::ZERO);
    while r.env_pending() {
        tries += 1;
        assert!(tries < 6000, "the studio was never built");
        std::thread::sleep(Duration::from_millis(20));
        let turned = Camera { yaw: v.1.yaw + tries as f32 * 0.01, ..v.1.clone() };
        let began = Instant::now();
        r.render(&v.0, &turned, &real, None, &[], px());
        if r.env_pending() {
            worst = worst.max(began.elapsed());
        }
    }
    assert!(!r.preparing());
    println!("{tries} frames while the studio was built, the slowest {worst:?}");
    assert!(apart(&r.shown().read().unwrap(), &want_plain).0 > 1.0, "the studio took over");
    let (mean, most) = apart(&pictured(&mut r, &v, &real), &want);
    assert!(mean < 0.05 && most < 6, "{mean} {most}");
}

#[test]
#[ignore = "needs a GPU"]
fn a_picture_waits_for_the_studio_built_aside() {
    let v = view(&[body("a", Vec3::ZERO, Vec3::new(30.0, 20.0, 15.0))]);
    let real = overlay(&[0x2f66d0], true);
    let want = pictured(&mut renderer(), &v, &real);
    let mut r = renderer();
    r.build_aside(|| false);
    let (mean, most) = apart(&pictured(&mut r, &v, &real), &want);
    assert!(mean < 0.05 && most < 6, "{mean} {most}");
}

#[test]
#[cfg(windows)]
#[ignore = "needs a GPU"]
fn opengl_on_windows_stays_with_the_plain_look() {
    let v = view(&[body("a", Vec3::ZERO, Vec3::new(30.0, 20.0, 15.0))]);
    let mut r = renderer_with(wgpu::Backends::GL, |a| a.limits());
    let want = pictured(&mut r, &v, &overlay(&[0x2f66d0], false));
    r.build_aside(|| false);
    let began = Instant::now();
    let got = pictured(&mut r, &v, &overlay(&[0x2f66d0], true));
    assert_eq!(apart(&got, &want), (0.0, 0));
    assert!(!r.studio_built() && began.elapsed() < Duration::from_secs(1), "nothing was compiled");
}

#[test]
#[ignore = "needs a GPU"]
fn of_two_bodies_in_one_place_the_first_shows_and_a_hidden_one_does_not() {
    let at = |lo: Vec3, hi: Vec3, id: &str| body(id, lo, hi);
    let (lo, hi) = (Vec3::ZERO, Vec3::new(30.0, 20.0, 15.0));
    let mut r = renderer();
    let mut red_shows = |bodies: &[Arc<Body>], colors: &[u32]| {
        let got = pictured(&mut r, &view(bodies), &overlay(colors, true));
        let count = |hot: usize, cold: usize| {
            got.chunks_exact(4).filter(|p| i32::from(p[hot]) - i32::from(p[cold]) > 40).count()
        };
        (count(0, 2), count(2, 0))
    };
    let (red, blue) = red_shows(&[at(lo, hi, "a"), at(lo, hi, "b")], &[0xd02020, 0x2020d0]);
    assert!(red > 3000 && blue == 0, "{red} red, {blue} blue");
    let inner = at(lo + 4.0, hi - 4.0, "c");
    let (red, blue) = red_shows(&[inner, at(lo, hi, "d")], &[0x2020d0, 0xd02020]);
    assert!(red > 3000 && blue == 0, "{red} red, {blue} blue");
}

/// As gpui opens a device of OpenGL 3.3 or GLES 3.0, and wgpu refuses whatever goes past it.
#[test]
#[ignore = "needs a GPU"]
fn a_device_without_storage_buffers_draws_the_same_picture() {
    let mut small = renderer_with(wgpu::Backends::VULKAN | wgpu::Backends::METAL, |a| {
        wgpu::Limits::downlevel_webgl2_defaults().using_resolution(a.limits()).using_alignment(a.limits())
    });
    let mut full = renderer();
    let v = view(&[body("a", Vec3::ZERO, Vec3::new(30.0, 20.0, 15.0)), body("b", Vec3::X * 40.0, Vec3::splat(55.0))]);
    let checked = super::shader_program::patterns::tests::one("brick", serde_json::json!({"rounded": 0}), "");
    for realtime in [false, true] {
        let mut over = overlay(&[0x2f66d0, 0xd02020], realtime);
        over.graphs = vec![checked.clone(), Default::default()];
        let (got, want) = (pictured(&mut small, &v, &over), pictured(&mut full, &v, &over));
        assert!(apart(&got, &want).0 < 0.5, "realtime {realtime}, {:?}", apart(&got, &want));
    }
}
