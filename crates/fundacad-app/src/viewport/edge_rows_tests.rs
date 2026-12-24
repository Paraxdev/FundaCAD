use glam::Vec3;

use super::*;
use crate::viewport::scene::tests::block;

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

fn body(id: &str, size: f32) -> Arc<Body> {
    let at = Vec3::new(12.5, -31.0, 7.0);
    Arc::new(Body { id: id.into(), ..block(at, at + Vec3::splat(size), "ex1") })
}

#[test]
fn bodies_lie_one_after_the_other_in_the_order_of_their_ids() {
    let (a, b) = (read(body("b2", 4.0)), read(body("b10", 9.0)));
    let (rows, bases) = packed([(&"b2".to_string(), &a), (&"b10".to_string(), &b)].into_iter());
    assert_eq!((bases["b10"], bases["b2"]), (0, b.rows.len() as u32));
    assert_eq!(rows, [&b.rows[..], &a.rows[..]].concat());
    assert!(packed(std::iter::empty()).0.is_empty());
}

#[test]
fn the_rows_follow_a_rebuilt_body_and_leave_with_the_last_wearer() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = now(instance.request_adapter(&Default::default())) else {
        eprintln!("no GPU, the edge rows are not checked");
        return;
    };
    let (device, queue) = now(adapter.request_device(&Default::default())).expect("device");
    let mut e = EdgeRows::new(&device);
    let (small, twin) = (body("b1", 4.0), body("b2", 6.0));
    assert!(!e.prepare(&device, &queue, &[], false), "nothing wears");
    assert!(e.prepare(&device, &queue, &[small.clone(), twin.clone()], false));
    assert_eq!(e.base(&small), Some(0));
    assert!(e.base(&twin).unwrap() > 0 && !e.pending());
    assert!(!e.prepare(&device, &queue, &[small.clone(), twin.clone()], false), "a still scene uploads nothing");
    let grown = body("b1", 20.0);
    assert!(e.prepare(&device, &queue, &[grown.clone(), twin.clone()], false));
    assert_eq!(e.held["b1"].rows, read(grown).rows);
    assert_ne!(e.held["b1"].rows, read(small).rows);
    assert!(e.prepare(&device, &queue, std::slice::from_ref(&twin), false));
    assert_eq!((e.held.len(), e.base(&twin), e.revision), (1, Some(0), 3));
    assert!(e.prepare(&device, &queue, &[], false));
    assert!(e.held.is_empty() && e.base(&twin).is_none());
}
