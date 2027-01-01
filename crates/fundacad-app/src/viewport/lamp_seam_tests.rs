//! A big area lamp close over an open plate: nothing stands between them, so switching shadows on may change nothing.

use std::sync::Arc;

use glam::Vec3;
use gpui::{size, DevicePixels};
use gpui_wgpu::wgpu;

use super::camera::Camera;
use super::lights::{Kind, Light};
use super::look::Look;
use super::renderer::{Overlay, Renderer};
use super::scene::{tests::block, Scene};
use super::studio_look::StudioLook;
use super::trace::rooms::Room;

const SIDE: u32 = 256;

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

fn overlay(shadows: bool) -> Overlay {
    let look = StudioLook {
        room: Room::None,
        pano: None,
        turn: 0.0,
        behind: false,
        key: [0.0; 3],
        shadows,
        floor: false,
        placed: None,
        bloom: 0.0,
        refraction: Default::default(),
        rich: true,
    };
    let mut lamp = Light::new(Kind::Area, "key", "key");
    lamp.position = [30.0, 20.0, 40.0];
    lamp.direction = [-0.5, -0.3, -0.8];
    lamp.size = [60.0, 60.0];
    lamp.power = 0.25;
    Overlay { look: Look { studio: Some(look), ..Default::default() }, lights: vec![lamp], ..Default::default() }
}

fn drawn(r: &mut Renderer, scene: &Scene, shadows: bool) -> Vec<u8> {
    let cam = Camera { target: Vec3::ZERO, yaw: 0.6, pitch: 1.1, distance: 190.0 };
    let px = size(DevicePixels(SIDE as i32), DevicePixels(SIDE as i32));
    for _ in 0..500 {
        let got = r.picture(scene, &cam, &overlay(shadows), px);
        if !r.env_pending() && !r.uploading() {
            return got.read().expect("a picture");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the view never settled");
}

#[test]
#[ignore = "needs a GPU"]
fn a_big_lamp_close_to_an_open_plate_casts_no_shadow_on_it() {
    let mut ran = 0;
    for backends in [wgpu::Backends::VULKAN | wgpu::Backends::METAL, wgpu::Backends::GL] {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        let instance = wgpu::Instance::new(desc);
        let Ok(adapter) = now(instance.request_adapter(&Default::default())) else { continue };
        let limits = wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() };
        let (device, queue) = now(adapter.request_device(&limits)).expect("a device");
        let float = super::shadow::float_targets(&adapter);
        let mut r = Renderer::on((Arc::new(device), Arc::new(queue)), float, wgpu::TextureFormat::Bgra8Unorm, 0, 0);
        r.set_background([0x20, 0x20, 0x20]);
        let mut scene = Scene::default();
        scene.set(&[Arc::new(block(Vec3::new(-60.0, -60.0, -4.0), Vec3::new(60.0, 60.0, 0.0), "plate"))]);
        super::clip::set_content(&mut scene, None);
        let [open, shaded] = [false, true].map(|on| drawn(&mut r, &scene, on));
        let lit = open.chunks_exact(4).filter(|p| p[1] > 0x40).count();
        let darker = open.iter().zip(&shaded).filter(|(a, b)| a.abs_diff(**b) > 6).count() / 3;
        eprintln!("{:?}: {darker} of {lit} lit pixels differ", adapter.get_info().backend);
        assert!(lit > 5000, "the lamp lights the plate, {lit}");
        assert!(darker * 200 < lit, "{:?}: {darker} of {lit} pixels are shaded", adapter.get_info().backend);
        ran += 1;
    }
    assert!(ran > 0, "no adapter");
}
