use super::picture::{fraction, traced_size, DEFAULT_SAMPLES, PICTURE_PIXELS, SAMPLES};
use super::picture_state_ready;
use super::state::TraceState;

const GIB: u64 = 1 << 30;

#[test]
fn the_samples_are_fundacad_1s_with_256_picked() {
    assert_eq!(SAMPLES, [64, 256, 1024]);
    assert!(SAMPLES.contains(&DEFAULT_SAMPLES));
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
    for s in [TraceState::Trace, TraceState::Done, TraceState::Moving] {
        assert!(picture_state_ready(s), "{s:?}");
    }
    for s in [TraceState::Off, TraceState::Hidden, TraceState::Paused] {
        assert!(!picture_state_ready(s), "{s:?}");
    }
}
