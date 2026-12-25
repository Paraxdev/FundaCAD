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

fn far(b: &Arc<Body>) -> Wearing {
    (b.clone(), [1.5, 0.0])
}

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    // Note: without GL, whose thread on its way out can deadlock the driver with a Vulkan device made beside it.
    desc.backends = wgpu::Backends::PRIMARY;
    let instance = wgpu::Instance::new(desc);
    let Ok(adapter) = now(instance.request_adapter(&Default::default())) else {
        eprintln!("no GPU, the edge rows are not checked");
        return None;
    };
    Some(now(adapter.request_device(&Default::default())).expect("device"))
}

#[test]
fn bodies_lie_one_after_the_other_in_the_order_of_their_ids() {
    let (a, b) = (read(body("b2", 4.0)), read(body("b10", 9.0)));
    let (rows, bases) = packed([(&"b2".to_string(), &a), (&"b10".to_string(), &b)].into_iter(), 100_000);
    assert_eq!((bases["b10"], bases["b2"]), (0, b.rows.len() as u32));
    assert_eq!(rows, [&b.rows[..], &a.rows[..]].concat());
    assert!(packed(std::iter::empty(), 9).0.is_empty());
}

#[test]
fn rows_past_the_device_leave_the_cells_out_before_the_trees() {
    let go = AtomicBool::new(false);
    let trees = [read(body("b1", 4.0)), read(body("b2", 9.0))];
    let full = trees.each_ref().map(|h| celled(h, [2.0, 1.0], &go).unwrap());
    let ids = ["b1", "b2"].map(String::from);
    let of = |h: &[Held; 2], most: usize| packed(ids.iter().zip(h), most);
    let count = |h: &[Held; 2]| h.iter().map(|h| h.rows.len()).sum::<usize>();
    assert!(count(&full) > count(&trees));
    assert_eq!(of(&full, count(&full)).0, [&full[0].rows[..], &full[1].rows[..]].concat());
    assert_eq!(of(&full, count(&full) - 1), of(&trees, usize::MAX));
    assert_eq!(of(&full, count(&trees)), of(&trees, usize::MAX));
    assert_eq!(of(&full, count(&trees) - 1), (vec![], HashMap::new()));
}

#[test]
fn cells_no_body_waits_for_are_stopped() {
    let Some((d, _)) = device() else { return };
    let mut e = EdgeRows::new(&d);
    let b = body("b1", 6.0);
    let ask = |e: &mut EdgeRows, wearing: &[Wearing]| {
        e.gather(wearing, false);
        e.cells.get("b1").map(|a| (a.cells, a.stop.clone()))
    };
    let stopped = |s: &Arc<AtomicBool>| s.load(Ordering::Relaxed);
    let (reach, first) = ask(&mut e, &[(b.clone(), [1.5, 0.0])]).unwrap();
    assert!(reach == [2.0, 0.0] && !stopped(&first));
    let (reach, wider) = ask(&mut e, &[(b.clone(), [30.0, 0.0])]).unwrap();
    assert!(reach == [32.0, 0.0] && stopped(&first) && !stopped(&wider));
    let rebuilt = body("b1", 8.0);
    let (_, again) = ask(&mut e, &[(rebuilt.clone(), [30.0, 0.0])]).unwrap();
    assert!(stopped(&wider) && !stopped(&again));
    assert!(ask(&mut e, &[]).is_none() && stopped(&again));
    let (_, last) = ask(&mut e, &[(rebuilt, [30.0, 0.0])]).unwrap();
    drop(e);
    assert!(stopped(&last));
}

#[test]
fn the_rows_follow_a_rebuilt_body_and_leave_with_the_last_wearer() {
    let Some((device, queue)) = device() else { return };
    let mut e = EdgeRows::new(&device);
    let (small, twin) = (body("b1", 4.0), body("b2", 6.0));
    assert!(!e.prepare(&device, &queue, &[], true), "nothing wears");
    assert!(e.prepare(&device, &queue, &[far(&small), far(&twin)], true));
    assert_eq!(e.base(&small), Some(0));
    assert!(e.base(&twin).unwrap() > 0 && !e.pending());
    assert!(!e.prepare(&device, &queue, &[far(&small), far(&twin)], true), "a still scene uploads nothing");
    let grown = body("b1", 20.0);
    assert!(e.prepare(&device, &queue, &[far(&grown), far(&twin)], true));
    assert_eq!(e.held["b1"].rows, read(grown).rows);
    assert_ne!(e.held["b1"].rows, read(small).rows);
    assert!(e.prepare(&device, &queue, &[far(&twin)], true));
    assert_eq!((e.held.len(), e.base(&twin), e.revision), (1, Some(0), 3));
    assert!(e.prepare(&device, &queue, &[], true));
    assert!(e.held.is_empty() && e.base(&twin).is_none());
}

#[test]
fn the_cells_come_from_a_thread_and_grow_with_the_reach() {
    let mut e = EdgeRows::new(&match device() {
        Some((d, _)) => d,
        None => return,
    });
    let b = body("b1", 6.0);
    let settle = |e: &mut EdgeRows, reach: [f32; 2]| {
        assert!(!e.pending(), "the look does not wait for the cells");
        (0..500).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            e.gather(&[(b.clone(), reach)], false)
        })
    };
    assert!(e.gather(&[(b.clone(), [1.5, 0.0])], false));
    assert_eq!((e.held["b1"].cells, &e.held["b1"].rows), ([0.0; 2], &read(b.clone()).rows));
    assert!(settle(&mut e, [1.5, 0.0]));
    assert_eq!(e.held["b1"].cells, [2.0, 0.0]);
    assert!(e.held["b1"].rows[1][0] > 0.0);
    assert!(!e.gather(&[(b.clone(), [1.9, 0.0])], false) && e.cells.is_empty(), "near enough");
    READS.set(0);
    e.gather(&[(b.clone(), [2.5, 0.7])], false);
    assert_eq!(READS.get(), 0, "a wider reach reads no body again in the frame");
    assert!(settle(&mut e, [2.5, 0.7]));
    let want = [4.0, 1.0];
    let fresh = celled(&read(b.clone()), want, &AtomicBool::new(false)).unwrap();
    assert_eq!((e.held["b1"].cells, &e.held["b1"].rows), (want, &fresh.rows));
}
