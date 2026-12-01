use std::time::{Duration, Instant};

use super::fps::{FpsMeter, Reading};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn no_frames_reads_idle_and_steady_frames_read_their_rate() {
    let t0 = Instant::now();
    let mut m = FpsMeter::default();
    assert_eq!(m.reading(t0), Some(Reading::Idle));
    m.frame(t0);
    assert_eq!(m.reading(t0), None, "one frame is too few to say");
    for i in 1..=10 {
        m.frame(t0 + ms(20 * i));
    }
    match m.reading(t0 + ms(200)) {
        Some(Reading::Rate { fps, ms }) => assert!((fps - 50.).abs() < 0.01 && (ms - 20.).abs() < 0.01),
        other => panic!("{other:?}"),
    }
    assert_eq!(m.reading(t0 + ms(601)), Some(Reading::Idle));
}

#[test]
fn frames_past_the_window_drop_and_a_skipped_frame_is_not_counted() {
    let t0 = Instant::now();
    let mut m = FpsMeter::default();
    m.frame(t0);
    m.frame(t0 + ms(100));
    m.frame(t0 + ms(1500));
    m.skip_next();
    m.frame(t0 + ms(1510));
    assert_eq!(m.reading(t0 + ms(1520)), None, "only the 1500 ms frame is left");
}
