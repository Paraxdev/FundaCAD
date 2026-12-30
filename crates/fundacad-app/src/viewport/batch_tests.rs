//! Many bodies share buffers and come out of a kept bundle, which must draw what a few drawn one by one draw.

use std::sync::Arc;

use glam::Vec3;
use gpui::{size, DevicePixels};
use gpui_wgpu::wgpu;

use super::camera::Camera;
use super::renderer::{Overlay, Renderer};
use super::scene::{tests::block, Body, Scene};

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
    Renderer::on((Arc::new(device), Arc::new(queue)), float, wgpu::TextureFormat::Bgra8Unorm, 0, 0)
}

fn cube(id: usize, at: Vec3, half: f32) -> Arc<Body> {
    let id = format!("b{id}");
    let mut b = block(at - Vec3::splat(half), at + Vec3::splat(half), &id);
    b.id = id.as_str().into();
    let ring = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)];
    b.edges.counts.push(ring.len() as u32);
    b.edges.points.extend(ring.iter().flat_map(|(x, y)| (at + Vec3::new(*x, *y, 1.0) * half).to_array()));
    Arc::new(b)
}

/// A picture after others from elsewhere, whose draws are recorded one by one first and into the bundles then.
fn drawn(r: &mut Renderer, scene: &mut Scene, bodies: &[Arc<Body>]) -> Vec<u8> {
    scene.set(bodies);
    let mut cam = Camera::default();
    cam.fit(Vec3::new(20.0, -10.0, 5.0), 60.0);
    let over = Overlay { edges: true, ..Default::default() };
    let px = size(DevicePixels(320), DevicePixels(220));
    let turned = |by: f32| {
        let mut cam = cam.clone();
        cam.yaw += by;
        cam
    };
    for i in 0..500 {
        r.picture(scene, &turned(1.0 + i as f32 * 0.01), &over, px);
        if !r.uploading() {
            break;
        }
    }
    for i in 1..4 {
        r.picture(scene, &turned(i as f32 * 0.1), &over, px);
    }
    r.picture(scene, &cam, &over, px).read().expect("a picture")
}

#[test]
#[ignore = "needs a GPU"]
fn bodies_in_shared_buffers_drawn_from_a_bundle_look_as_drawn_one_by_one() {
    let at = |i: usize| Vec3::new((i % 10) as f32 * 9.0 - 20.0, (i / 10) as f32 * 9.0 - 50.0, (i % 7) as f32 * 2.0);
    let mut bodies: Vec<_> = (0..100).map(|i| cube(i, at(i), 2.0 + (i % 3) as f32 * 0.5)).collect();
    let (mut r, mut scene) = (renderer(), Scene::default());
    let few = drawn(&mut r, &mut scene, &bodies);
    assert_eq!(r.bundles(), 0, "a hundred bodies are drawn one by one");
    let ground = few[..4].to_vec();
    let covered = few.chunks_exact(4).filter(|p| *p != ground).count();
    assert!(covered > 5000, "{covered} pixels show the bodies");

    // Out of the picture, to make the list long enough.
    bodies.extend((100..200).map(|i| cube(i, Vec3::new(9000.0, i as f32 * 9.0, 0.0), 2.0)));
    let many = drawn(&mut r, &mut scene, &bodies);
    assert_eq!(r.bundles(), 2, "the faces and the edges are kept");
    let off = few.iter().zip(&many).filter(|(a, b)| a.abs_diff(**b) > 2).count();
    assert_eq!(off, 0, "of {} bytes", few.len());

    // Another body in the place of one, with the rest left where they are.
    bodies[44] = cube(300, at(44) + Vec3::Z * 9.0, 4.0);
    let changed = drawn(&mut r, &mut scene, &bodies);
    bodies.truncate(100);
    let alone = drawn(&mut renderer(), &mut Scene::default(), &bodies);
    assert_ne!(changed, many);
    let off = alone.iter().zip(&changed).filter(|(a, b)| a.abs_diff(**b) > 2).count();
    assert_eq!(off, 0, "of {} bytes", alone.len());
}
