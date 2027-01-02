use super::state::*;

fn tracing() -> Inputs {
    Inputs {
        pathtraced: true,
        visible: true,
        realtime_while_moving: true,
        still_ms: 1e9,
        cap: CAP,
        ..Default::default()
    }
}

#[test]
fn the_state_reads_like_fundacad_1() {
    assert_eq!(trace_state(&Inputs::default()), TraceState::Off);
    assert_eq!(trace_state(&Inputs { visible: false, ..tracing() }), TraceState::Hidden);
    assert_eq!(trace_state(&Inputs { xray: true, ..tracing() }), TraceState::Paused);
    assert_eq!(trace_state(&Inputs { sectioned: true, ..tracing() }), TraceState::Paused);
    assert_eq!(trace_state(&Inputs { still_ms: 100.0, ..tracing() }), TraceState::Moving);
    assert_eq!(trace_state(&Inputs { dragging: true, ..tracing() }), TraceState::Moving);
    assert_eq!(trace_state(&Inputs { samples: CAP, ..tracing() }), TraceState::Done);
    assert_eq!(trace_state(&tracing()), TraceState::Trace);
}

#[test]
fn with_realtime_while_moving_off_a_move_keeps_tracing() {
    let i = Inputs { realtime_while_moving: false, still_ms: 0.0, dragging: true, ..tracing() };
    assert_eq!(trace_state(&i), TraceState::Trace);
}

#[test]
fn the_trace_is_rendered_smaller_on_dense_or_tall_screens() {
    assert_eq!(render_scale(1.0, 900.0, 0.0, false), 0.75);
    assert_eq!(render_scale(2.0, 700.0, 0.0, false), 0.5);
    assert_eq!(render_scale(1.0, 1500.0, 0.0, false), 0.5);
}

#[test]
fn a_stored_trace_scale_replaces_the_automatic_one() {
    assert_eq!(render_scale(2.0, 700.0, 0.9, false), 0.9);
    assert_eq!(render_scale(1.0, 900.0, 0.3, false), 0.3);
}

#[test]
fn a_print_is_traced_at_every_pixel_of_the_view() {
    assert_eq!(render_scale(1.0, 900.0, 0.0, true), 1.0);
    assert_eq!(render_scale(2.0, 700.0, 0.0, true), 1.0);
    assert_eq!(render_scale(1.0, 900.0, 0.5, true), 0.5);
}

#[test]
fn the_stored_sample_cap_is_where_the_trace_settles() {
    assert_eq!(cap(512), 512);
    assert_eq!(cap(0), 1);
}

#[test]
fn the_trace_comes_back_no_sooner_than_the_return_delay() {
    let mut s = Shown::default();
    s.tracing(0.0, true, false, 1e9);
    assert!(s.on, "the first show waits for nothing");
    s.set(2000.0, false, true);
    s.tracing(2500.0, true, false, 1e9);
    assert!(!s.on);
    s.tracing(2000.0 + TRACE_RETURN_MS, true, false, 1e9);
    assert!(s.on);
}

#[test]
fn a_quick_return_then_move_waits_for_a_longer_rest() {
    let mut s = Shown::default();
    s.tracing(0.0, true, false, 1e9);
    s.set(5000.0, false, true);
    s.tracing(6200.0, true, false, 500.0);
    assert!(s.on);
    s.set(6500.0, false, true);
    s.tracing(8000.0, true, false, 1000.0);
    assert!(!s.on, "a move rhythm wants {RHYTHM_STILL_MS} ms of rest");
    s.tracing(8000.0, true, false, RHYTHM_STILL_MS);
    assert!(s.on);
}

#[test]
fn the_picture_fades_in() {
    let mut s = Shown::default();
    assert_eq!(s.opacity(0.0), 0.0);
    s.tracing(100.0, true, false, 1e9);
    assert_eq!(s.opacity(100.0), 0.0);
    assert!((s.opacity(160.0) - 0.5).abs() < 1e-6);
    assert_eq!(s.opacity(1000.0), 1.0);
}

#[test]
fn a_trace_prepares_from_a_missing_kernel_to_its_first_sample() {
    let mut p = Preparing::default();
    let (none, plain, both) = ([false; 2], [true, false], [true; 2]);
    assert!(!p.step(1, &none, 1, false), "no tracer yet");
    assert!(!p.step(1, &plain, 0, false), "the plain kernel is there");
    assert!(p.step(2, &plain, 1, false));
    assert!(p.step(2, &both, 1, false), "built, no sample yet");
    assert!(!p.step(2, &both, 1, true));
    assert!(!p.step(3, &both, 1, false), "built once");
    assert!(!p.step(4, &plain, 1, true), "a picture under way holds the new bodies back");
}

#[test]
fn realtime_stands_until_the_traced_picture_is_clean_or_took_too_long() {
    assert!(!clean(0, false, 1e6));
    assert!(!clean(1, false, 400.0));
    assert!(!clean(CLEAN_SAMPLES - 1, false, CLEAN_WAIT_MS - 1.0));
    assert!(clean(CLEAN_SAMPLES, false, 0.0));
    assert!(clean(1, false, CLEAN_WAIT_MS));
    // A cap under the count, or an early denoise.
    assert!(clean(4, true, 0.0));
}

#[test]
fn each_new_picture_is_waited_for_from_its_own_first_sample() {
    let mut c = Came::default();
    // The kernel took a minute, which says nothing about the samples.
    assert!(!c.ready(1, 60_000.0, false, 1, false));
    assert!(!c.ready(1, 60_000.0 + CLEAN_WAIT_MS - 1.0, false, 5, false));
    assert!(c.ready(1, 60_000.0 + CLEAN_WAIT_MS, false, 6, false));
    // A material changed long after the view came to rest.
    assert!(!c.ready(2, 90_000.0, false, 1, false));
    assert!(c.ready(2, 90_100.0, false, 20, true));
    assert!(c.ready(2, 90_120.0, false, 21, false), "a picture that is up stays");
    assert!(c.ready(3, 90_200.0, true, 1, false));
}
