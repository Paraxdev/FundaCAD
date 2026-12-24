use super::limits::{Limits, Side};
use super::picture::{fraction, is_current, seeded, stall_slices, stalled_after, traced_size, PICTURE_PIXELS, SAMPLES};
use super::picture_state_ready;
use super::state::TraceState;

const GIB: u64 = 1 << 30;

#[test]
fn the_samples_are_fundacad_1s_with_256_picked() {
    assert_eq!(SAMPLES, [64, 256, 1024]);
    assert!(SAMPLES.contains(&Side::Picture.defaults().sample_cap));
}

#[test]
fn a_picture_takes_a_seed_of_its_own_only_when_asked() {
    let l = Limits { seed: 41, ..Side::Picture.defaults() };
    assert_eq!(seeded(l, 7_000_123), l);
    let new = Limits { new_seed: true, ..l };
    assert_eq!(seeded(new, 7_000_123), Limits { seed: 123, ..new });
    assert!(seeded(new, u64::MAX).seed <= fundacad_tracer::MAX_SEED);
}

#[test]
fn a_traced_picture_is_the_view_times_the_scale_when_it_fits() {
    assert_eq!(traced_size(800., 600., 1., GIB), Some((800, 600)));
    assert_eq!(traced_size(800., 600., 2., GIB), Some((1600, 1200)));
}

#[test]
fn a_traced_picture_stays_near_4k_and_keeps_the_view_aspect() {
    let (w, h) = traced_size(1920., 1080., 4., 8 * GIB).unwrap();
    assert!(u64::from(w) * u64::from(h) <= PICTURE_PIXELS, "{w}x{h}");
    assert!(w >= 3800, "{w}x{h}");
    assert!(((w as f32 / h as f32) - 16. / 9.).abs() < 0.01);
}

#[test]
fn a_traced_picture_shrinks_to_what_the_gpu_binds() {
    let limit = 64 << 20;
    let (w, h) = traced_size(1920., 1080., 4., limit).unwrap();
    assert!(fundacad_tracer::picture_refusal(w, h, limit).is_none(), "{w}x{h}");
    assert!(fundacad_tracer::picture_refusal(w + 64, h + 36, limit).is_some(), "{w}x{h} is far under the limit");
}

#[test]
fn an_empty_view_has_no_traced_size() {
    assert_eq!(traced_size(0., 600., 2., GIB), None);
    assert_eq!(traced_size(800., 600., 0., GIB), None);
}

#[test]
fn the_progress_bar_fills_by_the_samples_and_never_past_the_end() {
    assert_eq!(fraction(0, 256), 0.);
    assert_eq!(fraction(64, 256), 0.25);
    assert_eq!(fraction(300, 256), 1.);
    assert_eq!(fraction(3, 0), 0.);
}

#[test]
fn a_picture_is_offered_while_path_traced_runs_and_not_while_paused() {
    for s in [TraceState::Trace, TraceState::Done] {
        assert!(picture_state_ready(s), "{s:?}");
    }
    for s in [TraceState::Off, TraceState::Hidden, TraceState::Paused, TraceState::Moving] {
        assert!(!picture_state_ready(s), "{s:?}");
    }
}

#[test]
fn news_of_a_cancelled_or_older_picture_is_ignored() {
    assert!(is_current(5, 5));
    assert!(!is_current(4, 5));
    assert!(!is_current(5, 0));
    assert!(!is_current(0, 0));
}

#[test]
fn a_picture_with_no_new_sample_for_long_counts_as_stuck() {
    assert_eq!(stalled_after(10, 3, 4), 0);
    assert_eq!(stalled_after(10, 3, 3), 11);
    // A restart to 0 is no progress, so a picture restarted over and over still trips the watchdog.
    assert_eq!(stalled_after(10, 3, 0), 11);
    let mut stalled = 0;
    for _ in 0..=stall_slices(false) {
        stalled = stalled_after(stalled, 7, 7);
    }
    assert!(stalled > stall_slices(false));
    assert!(stall_slices(true) > stall_slices(false));
}
