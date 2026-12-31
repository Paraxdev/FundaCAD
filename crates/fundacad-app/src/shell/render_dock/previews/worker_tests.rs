use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use fundacad_tracer::PageMaterial;

use super::{pace, serve_hit, Job, Queue, SLICE};
use crate::shell::render_dock::previews::{codec, key::file_name, store};

fn mat(r: f32, rough: f32) -> PageMaterial {
    PageMaterial { color: Some([r, 0.31, 0.07]), roughness: Some(rough), ior: Some(1.47), ..Default::default() }
}

fn entry(key: &str, r: f32) -> (String, PageMaterial) {
    (key.to_string(), mat(r, 0.37))
}

fn render(key: &str, r: f32) -> Job {
    Job::Render(key.to_string(), mat(r, 0.37))
}

fn hit(key: &str) -> Job {
    Job::Hit(key.to_string())
}

fn none(_: &str) -> bool {
    false
}

#[test]
fn an_empty_or_unset_list_idles() {
    let mut q = Queue::default();
    assert_eq!(q.next(none), Job::Idle);
    q.want(vec![]);
    assert_eq!(q.next(none), Job::Idle);
}

#[test]
fn one_miss_renders_and_then_idles() {
    let mut q = Queue::default();
    q.want(vec![entry("a7", 0.62)]);
    assert_eq!(q.next(none), render("a7", 0.62));
    q.done("a7");
    assert_eq!(q.next(none), Job::Idle);
}

#[test]
fn misses_render_in_the_order_given_so_the_picked_one_is_first() {
    let mut q = Queue::default();
    q.want(vec![entry("picked", 0.9), entry("b", 0.2), entry("c", 0.45)]);
    let mut order = vec![];
    while let Job::Render(k, _) = q.next(none) {
        q.done(&k);
        order.push(k);
    }
    assert_eq!(order, ["picked", "b", "c"]);
}

#[test]
fn disk_hits_anywhere_in_the_list_come_before_any_render() {
    let mut q = Queue::default();
    q.want(vec![entry("m1", 0.1), entry("h1", 0.2), entry("m2", 0.3), entry("h2", 0.4)]);
    let on_disk = |k: &str| k.starts_with('h');
    let mut jobs = vec![];
    loop {
        let j = q.next(on_disk);
        match &j {
            Job::Hit(k) | Job::Render(k, _) => q.done(&k.clone()),
            Job::Idle => break,
        }
        jobs.push(j);
    }
    assert_eq!(jobs, [hit("h1"), hit("h2"), render("m1", 0.1), render("m2", 0.3)]);
}

#[test]
fn a_newer_list_replaces_the_older_one() {
    let mut q = Queue::default();
    q.want(vec![entry("drag1", 0.11), entry("drag2", 0.12)]);
    q.want(vec![entry("drag3", 0.13)]);
    assert!(!q.wants("drag1"));
    assert!(q.wants("drag3"));
    assert_eq!(q.next(none), render("drag3", 0.13));
}

#[test]
fn a_newer_list_asks_again_for_a_key_served_before() {
    let mut q = Queue::default();
    q.want(vec![entry("k", 0.5)]);
    q.done("k");
    assert_eq!(q.next(|_| true), Job::Idle);
    q.want(vec![entry("k", 0.5)]);
    assert_eq!(q.next(|_| true), hit("k"));
}

#[test]
fn a_failed_key_is_skipped_for_the_session_even_in_a_newer_list() {
    let mut q = Queue::default();
    q.want(vec![entry("bad", 0.3), entry("good", 0.6)]);
    q.failed("bad");
    assert_eq!(q.next(none), render("good", 0.6));
    q.want(vec![entry("bad", 0.3)]);
    assert_eq!(q.next(none), Job::Idle);
    assert_eq!(q.next(|_| true), Job::Idle);
}

#[test]
fn dead_previews_still_serve_disk_hits_but_never_render() {
    let mut q = Queue::default();
    q.want(vec![entry("miss", 0.3), entry("cached", 0.6)]);
    q.die();
    let on_disk = |k: &str| k == "cached";
    assert_eq!(q.next(on_disk), hit("cached"));
    q.done("cached");
    assert_eq!(q.next(on_disk), Job::Idle);
}

#[test]
fn three_too_slow_previews_in_a_row_are_enough() {
    let mut q = Queue::default();
    assert!(!q.too_slow("a"));
    assert!(!q.too_slow("b"));
    q.done("a disk hit in between");
    assert!(q.too_slow("c"));
}

#[test]
fn a_finished_preview_starts_the_count_of_slow_ones_again() {
    let mut q = Queue::default();
    q.too_slow("a");
    q.too_slow("b");
    q.rendered("c");
    assert!(!q.too_slow("d"));
    assert!(!q.too_slow("e"));
    assert!(q.too_slow("f"));
}

#[test]
fn a_slice_of_exactly_the_budget_sleeps_three_times_as_long() {
    assert_eq!(SLICE, Duration::from_millis(4));
    assert_eq!(pace(SLICE), Duration::from_millis(12));
}

#[test]
fn a_short_or_empty_slice_still_sleeps_the_minimum() {
    assert_eq!(pace(Duration::ZERO), Duration::from_millis(12));
    assert_eq!(pace(Duration::from_micros(3999)), Duration::from_millis(12));
}

#[test]
fn a_slice_that_overran_sleeps_proportionally_longer() {
    assert_eq!(pace(Duration::from_micros(4001)), Duration::from_micros(12003));
    assert_eq!(pace(Duration::from_millis(9)), Duration::from_millis(27));
}

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc2-preview-worker-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_cached_file_is_served_decoded_and_a_second_key_is_its_own() {
    let dir = fresh("hit");
    let (w, h) = (6u32, 3u32);
    let mut red = vec![0u8; (w * h * 4) as usize];
    red.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[255, 0, 0, 255]));
    store::write(&dir, "k1", &codec::encode(&red, w, h).unwrap()).unwrap();
    let frame = serve_hit(&dir, "k1").expect("served");
    let px = frame.buffer().get_pixel(4, 1).0;
    assert_eq!((frame.buffer().dimensions(), px[0] < 20, px[2] > 235), ((6, 3), true, true));
    assert!(serve_hit(&dir, "k2").is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_cached_file_that_does_not_decode_is_deleted() {
    let dir = fresh("bad");
    store::write(&dir, "k1", b"not a jpeg at all").unwrap();
    assert!(serve_hit(&dir, "k1").is_none());
    assert!(!dir.join(file_name("k1")).exists());
    fs::remove_dir_all(&dir).unwrap();
}

// Manual GPU check: FUNDACAD_PREVIEW_DIR=<scratch> cargo test --bins gpu_renders -- --ignored --nocapture,
// with GPU busy watched in Task Manager or nvidia-smi meanwhile.
#[test]
#[ignore]
fn gpu_renders_a_library_one_at_a_time() {
    let list: Vec<(String, PageMaterial)> = (0..22)
        .map(|i| {
            let f = i as f32 / 21.0;
            let mut m = mat(0.2 + 0.7 * f, 0.05 + 0.6 * f);
            match i % 4 {
                1 => m.metalness = Some(1.0),
                2 => (m.transmission, m.ior) = (Some(1.0), Some(1.5 + f)),
                3 => (m.clearcoat, m.clearcoat_roughness) = (Some(1.0), Some(0.03)),
                _ => {}
            }
            (crate::shell::render_dock::previews::key::appearance_key(&m), m)
        })
        .collect();
    let (out_tx, out_rx) = async_channel::unbounded();
    let tx = super::spawn(out_tx);
    let started = std::time::Instant::now();
    tx.send(list.clone()).unwrap();
    let mut landed = std::collections::HashSet::new();
    while landed.len() < list.len() {
        match out_rx.recv_blocking().unwrap() {
            super::Out::Landed { key, frame } => {
                assert_eq!(frame.buffer().dimensions(), (160, 160));
                println!("{:6} ms {key}", started.elapsed().as_millis());
                landed.insert(key);
            }
            super::Out::Dead => panic!("previews died"),
        }
    }
    println!("{} previews in {} ms", landed.len(), started.elapsed().as_millis());
}
