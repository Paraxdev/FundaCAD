use std::cell::Cell;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use fundacad_tracer::graph_preview::Failure;
use gpui::RenderImage;

use super::{after_probe, device, revision, run, Cache, Out, Render, BUSY_TRIES, CAP, SIDE};
use crate::viewport::shader_graph::Graph;

fn image() -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![image::Frame::new(image::RgbaImage::new(1, 1))]))
}

fn at(m: &str, n: &str) -> (String, String) {
    (m.into(), n.into())
}

#[test]
fn a_held_picture_stays_with_its_own_material() {
    let mut c = Cache::default();
    c.land(1, image());
    assert!(c.show(at("m-a", "n"), 1).0.is_some());
    let (pic, ask, _) = c.show(at("m-b", "n"), 2);
    assert!(pic.is_none(), "material B's node n does not show material A's picture");
    assert!(ask);
    let (pic, ask, _) = c.show(at("m-a", "n"), 3);
    assert!(pic.is_some() && ask, "the node's own last picture stays up while its new one renders");
}

#[test]
fn a_picture_no_node_shows_any_more_is_given_back_to_drop() {
    let mut c = Cache::default();
    let (one, two) = (image(), image());
    c.land(1, one.clone());
    c.land(2, two);
    c.show(at("m", "a"), 1);
    c.show(at("m", "b"), 1);
    let (_, _, gone) = c.show(at("m", "a"), 2);
    assert!(gone.is_empty(), "node b still shows it");
    let (_, _, gone) = c.show(at("m", "b"), 2);
    assert_eq!(gone.len(), 1);
    assert!(Arc::ptr_eq(&gone[0], &one));
    assert!(!c.images.contains_key(&1));
}

#[test]
fn past_the_cap_the_oldest_picture_is_evicted_and_dropped() {
    let mut c = Cache::default();
    let first = image();
    c.land(0, first.clone());
    for k in 1..CAP as u64 {
        assert!(c.land(k, image()).is_empty());
    }
    c.show(at("m", "a"), 0);
    let gone = c.land(CAP as u64, image());
    assert_eq!(gone.len(), 1);
    assert!(Arc::ptr_eq(&gone[0], &first));
    assert_eq!(c.images.len(), CAP);
    assert!(c.images.contains_key(&1), "only the oldest goes, the rest stay up");
    let (pic, ask, _) = c.show(at("m", "a"), 0);
    assert!(pic.is_none() && ask, "an evicted picture is asked for again");
}

struct Fake<F: Fn(usize) -> Result<Vec<u8>, Failure>> {
    calls: Cell<usize>,
    answer: F,
}

impl<F: Fn(usize) -> Result<Vec<u8>, Failure>> Render for Fake<F> {
    fn render(&self, _: &[[f32; 4]], _: u32, _: f32) -> Result<Vec<u8>, Failure> {
        let n = self.calls.get();
        self.calls.set(n + 1);
        (self.answer)(n)
    }
}

fn drive<F: Fn(usize) -> Result<Vec<u8>, Failure>>(
    make: impl FnOnce() -> Result<Fake<F>, String>,
    asks: u64,
) -> Vec<Out> {
    drive_wanting(make, asks, 0..asks)
}

fn drive_wanting<F: Fn(usize) -> Result<Vec<u8>, Failure>>(
    make: impl FnOnce() -> Result<Fake<F>, String>,
    asks: u64,
    wanted: std::ops::Range<u64>,
) -> Vec<Out> {
    let (tx, jobs) = mpsc::channel();
    let (out, rx) = async_channel::unbounded();
    for k in 0..asks {
        tx.send((k, vec![[0.0; 4]])).unwrap();
    }
    drop(tx);
    run(make, jobs, out, Arc::new(Mutex::new([("editor", wanted.collect())].into())));
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

fn ok(_: usize) -> Result<Vec<u8>, Failure> {
    Ok(vec![0; (SIDE * SIDE * 4) as usize])
}

#[test]
fn no_device_reports_dead() {
    let got = drive(|| Err::<Fake<fn(usize) -> _>, _>("no GPU adapter".into()), 1);
    assert!(matches!(&got[..], [Out::Dead(e)] if e.contains("no GPU")), "{got:?}");
}

#[test]
fn a_device_that_panics_reports_dead_and_the_thread_ends_cleanly() {
    let fake =
        Fake { calls: Cell::new(0), answer: |_| -> Result<Vec<u8>, Failure> { panic!("shader compile failed") } };
    let got = drive(move || Ok(fake), 2);
    assert!(matches!(&got[..], [Out::Dead(e)] if e.contains("shader compile failed")), "{got:?}");
}

#[test]
fn a_lost_device_reports_dead() {
    let fake = Fake { calls: Cell::new(0), answer: |_| Err(Failure::Lost("removed".into())) };
    let got = drive(move || Ok(fake), 2);
    assert!(matches!(&got[..], [Out::Dead(e)] if e == "removed"), "{got:?}");
}

#[test]
fn one_failed_render_is_retried_not_dead() {
    let fake =
        Fake { calls: Cell::new(0), answer: |n| if n == 0 { Err(Failure::Failed("timed out".into())) } else { ok(n) } };
    let got = drive(move || Ok(fake), 2);
    assert!(matches!(&got[..], [Out::Failed(..), Out::Landed(..)]), "{got:?}");
}

#[test]
fn a_program_that_keeps_failing_never_ends_the_other_previews() {
    let fake =
        Fake { calls: Cell::new(0), answer: |n| if n % 2 == 0 { Err(Failure::Failed("bad".into())) } else { ok(n) } };
    let got = drive(move || Ok(fake), 40);
    assert!(!got.iter().any(|o| matches!(o, Out::Dead(_))), "{got:?}");
    assert_eq!(got.iter().filter(|o| matches!(o, Out::Landed(..))).count(), 20);
}

#[test]
fn a_queue_of_passed_over_values_costs_one_render() {
    let calls = std::rc::Rc::new(Cell::new(0));
    let seen = calls.clone();
    let answer = move |n| {
        seen.set(seen.get() + 1);
        ok(n)
    };
    let got = drive_wanting(move || Ok(Fake { calls: Cell::new(0), answer }), 60, 59..60);
    assert_eq!(calls.get(), 1);
    assert_eq!(got.iter().filter(|o| matches!(o, Out::Dropped(_))).count(), 59);
    assert!(matches!(got.first(), Some(Out::Landed(59, _))), "the newest value comes first");
}

#[test]
fn a_busy_gpu_says_so_and_does_not_fail_the_program() {
    let fake = Fake { calls: Cell::new(0), answer: |_| Err(Failure::Busy) };
    let got = drive(move || Ok(fake), 1);
    assert!(matches!(&got[..], [Out::Busy(0)]), "{got:?}");
}

#[test]
fn a_program_the_gpu_is_always_too_busy_for_waits_longer_each_time_and_then_fails() {
    let mut c = Cache::default();
    assert!(c.show(at("m", "a"), 7).1);
    let waits: Vec<u64> = (0..BUSY_TRIES).map(|_| c.wait(7).unwrap().as_secs()).collect();
    assert_eq!(waits, [1, 2, 4, 8, 16, 32]);
    assert!(!c.show(at("m", "a"), 7).1, "not asked while it waits");
    c.asked.remove(&7);
    assert!(c.show(at("m", "a"), 7).1, "asked again after the wait");
    assert_eq!(c.wait(7), None);
    assert!(!c.show(at("m", "a"), 7).1, "never again");
}

#[test]
fn a_picture_that_lands_after_a_busy_spell_starts_the_waits_over() {
    let mut c = Cache::default();
    let first = c.wait(7);
    assert!(c.wait(7) > first);
    c.land(7, image());
    assert_eq!(c.wait(7), first);
}

#[test]
fn a_failed_program_is_not_asked_again_and_shows_no_picture() {
    let mut c = Cache::default();
    assert!(c.show(at("m", "a"), 1).1);
    c.fail(1);
    let (pic, ask, _) = c.show(at("m", "a"), 1);
    assert!(pic.is_none() && !ask);
    assert!(c.show(at("m", "b"), 2).1, "other programs are still asked");
    assert!(!c.dead);
}

#[test]
fn no_device_is_made_while_the_probe_outlasts_its_wait() {
    let made = Cell::new(false);
    let got = device(false, || {
        made.set(true);
        Ok(())
    });
    assert!(got.is_err() && !made.get());
    assert!(device(true, || Ok(())).is_ok());
}

#[test]
fn the_revision_moves_with_a_param_and_not_with_a_card_position() {
    let g = Graph::implicit();
    let mut moved = g.clone();
    moved.nodes[0].pos.0 += 50.0;
    assert_eq!(revision(&g), revision(&moved));
    let mut edited = g.clone();
    edited.nodes[0].params.insert("roughness".into(), serde_json::json!(0.25));
    assert_ne!(revision(&g), revision(&edited));
    let mut nested = edited.clone();
    nested.nodes[0].params.insert("roughness".into(), serde_json::json!([0.25]));
    assert_ne!(revision(&edited), revision(&nested));
}

#[test]
fn the_device_waits_for_the_path_trace_probe_and_gives_up_waiting_after_the_limit() {
    use std::time::Duration;
    let left = Cell::new(3);
    let probing = || {
        left.set(left.get() - 1);
        left.get() > 0
    };
    assert!(after_probe(probing, Duration::from_secs(5), Duration::from_millis(1)));
    assert_eq!(left.get(), 0, "it asked until the probe ended");
    assert!(!after_probe(|| true, Duration::from_millis(20), Duration::from_millis(1)), "a probe that never ends");
}
