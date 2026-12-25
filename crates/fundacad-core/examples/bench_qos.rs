//! How long a short job someone waits for takes beside long work on every core, with and without thread classes,
//! and what the long work alone loses to its class.

use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use fundacad_core::qos::{set, Class};

fn work(rounds: u32) {
    let mut x = 1.0f64;
    for i in 0..rounds * 1000 {
        x = black_box(x * 1.000001 + i as f64).sqrt();
    }
    black_box(x);
}

/// The median time of one job on `width` threads beside `busy` busy ones, and the busy rounds done a second.
fn run(busy: usize, width: usize, classes: bool) -> (f64, f64) {
    let (stop, done) = (AtomicBool::new(false), AtomicU64::new(0));
    let start = Instant::now();
    let mut took: Vec<f64> = vec![];
    std::thread::scope(|s| {
        for _ in 0..busy {
            s.spawn(|| {
                if classes {
                    set(Class::Background);
                }
                while !stop.load(Ordering::Relaxed) {
                    work(1);
                    done.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        for _ in 0..if width > 0 { 15 } else { 0 } {
            let t = Instant::now();
            std::thread::scope(|s| {
                for _ in 0..width {
                    s.spawn(|| {
                        if classes {
                            set(Class::Waited);
                        }
                        work(10_000);
                    });
                }
            });
            took.push(t.elapsed().as_secs_f64() * 1e3);
        }
        if width == 0 {
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
        stop.store(true, Ordering::Relaxed);
    });
    took.sort_by(f64::total_cmp);
    (
        took.get(took.len() / 2).copied().unwrap_or(0.0),
        done.load(Ordering::Relaxed) as f64 / start.elapsed().as_secs_f64(),
    )
}

fn main() {
    let cores = std::thread::available_parallelism().map_or(4, usize::from);
    let wide = cores / 2;
    println!("{cores} cores");
    println!("job on 1 thread, nothing else: {:.1} ms", run(0, 1, false).0);
    println!("job on {wide} threads, nothing else: {:.1} ms", run(0, wide, false).0);
    for width in [1, wide] {
        for classes in [false, true] {
            let (ms, rate) = run(cores, width, classes);
            println!("job on {width} beside {cores} busy, classes {classes}: {ms:.1} ms, busy {rate:.0} rounds/s");
        }
    }
    for busy in [1, cores] {
        for classes in [false, true] {
            println!("{busy} busy alone, classes {classes}: {:.0} rounds/s", run(busy, 0, classes).1);
        }
    }
}
