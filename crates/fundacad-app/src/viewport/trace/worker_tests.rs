//! The loop stepped by hand on the machine's GPU, skipped where there is none.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{create, feed, Cmd, Denoising, Finish, Frame, Loop, Run, Shared, PROBE_LIMIT, SLICE_GAP};
use crate::viewport::trace::limits::{Limits, Side};
use crate::viewport::trace::prefs::{Denoise, TracerPref};
use crate::viewport::trace::state::IDLE_DISPOSE_MS;

const CAP: u32 = 1_000_000;
const LIMIT: u32 = 30;

/// A still view traced up to a time limit no step here reaches by itself, a few samples in.
fn tracing(denoise: Denoise) -> Option<Loop> {
    let tracer = match create(PROBE_LIMIT, TracerPref::Gpu) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("skipped: no tracer, {e}");
            return None;
        }
    };
    let mut l = Loop::new(Arc::new(Shared::default()), TracerPref::Gpu);
    (l.spare, l.checked) = (Some(tracer), true);
    let limits = Limits { denoise, ..Side::View.defaults() };
    l.take(Cmd::All(vec![
        Cmd::Size(80, 64),
        Cmd::Camera(Default::default()),
        Cmd::Look(Default::default()),
        Cmd::Denoise(Denoising::of(&limits)),
        Cmd::TimeLimit(LIMIT),
        Cmd::Cap(CAP),
        Cmd::Mark(1),
        Cmd::Run(Run::Trace),
    ]));
    // A view that comes to rest starts over, which would hide what a test sets up.
    l.moved_at = None;
    let first = step_until(&mut l, |f| f.samples > 0);
    assert!(!first.settled, "time is left");
    Some(l)
}

fn frame(l: &Loop) -> Option<Arc<Frame>> {
    l.shared.frame.lock().unwrap().clone()
}

fn step_until(l: &mut Loop, done: impl Fn(&Frame) -> bool) -> Arc<Frame> {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        l.step();
        match frame(l) {
            Some(f) if done(&f) => return f,
            f => assert!(Instant::now() < until, "stuck at {:?}", f.map(|f| (f.samples, f.settled, f.denoised))),
        }
    }
}

fn run_out_of_time(l: &mut Loop) -> Arc<Frame> {
    l.spent = Duration::from_secs(LIMIT.into());
    step_until(l, |f| f.settled)
}

/// It goes on past the first slices, where a view with no time left would settle.
fn goes_on(l: &mut Loop) {
    let first = step_until(l, |f| f.samples > 0 && !f.settled).samples;
    let later = step_until(l, |f| f.samples > first + 20);
    assert!(!later.settled);
}

#[test]
fn a_view_out_of_time_settles_with_and_without_a_denoise() {
    for denoise in [Denoise::Off, Denoise::Standard] {
        let Some(mut l) = tracing(denoise) else { return };
        let f = run_out_of_time(&mut l);
        assert!(f.samples > 0 && f.samples < CAP);
        assert_eq!(f.denoised, denoise != Denoise::Off);
        let seq = f.seq;
        (0..5).for_each(|_| l.step());
        assert_eq!(frame(&l).unwrap().seq, seq, "a settled picture is sent once");
    }
}

#[test]
fn a_count_lowered_under_the_samples_taken_settles_the_view() {
    let Some(mut l) = tracing(Denoise::Off) else { return };
    l.take(Cmd::Cap(1));
    assert!(step_until(&mut l, |f| f.settled).samples >= 1);
}

#[test]
fn a_new_count_or_time_keeps_the_denoised_picture_of_a_view_out_of_time() {
    let Some(mut l) = tracing(Denoise::Standard) else { return };
    let f = run_out_of_time(&mut l);
    assert!(f.denoised);
    for c in [Cmd::Cap(CAP * 2), Cmd::Cap(1), Cmd::Cap(CAP), Cmd::TimeLimit(LIMIT / 2)] {
        l.take(c);
        (0..5).for_each(|_| l.step());
        let now = frame(&l).unwrap();
        assert_eq!((now.seq, now.denoised), (f.seq, true));
    }
    l.take(Cmd::TimeLimit(LIMIT * 2));
    goes_on(&mut l);
}

#[test]
fn a_new_tracer_gets_the_whole_time_limit() {
    let Some(mut l) = tracing(Denoise::Standard) else { return };
    run_out_of_time(&mut l);
    l.take(Cmd::Run(Run::Off));
    l.off_since = Instant::now().checked_sub(Duration::from_secs_f64(IDLE_DISPOSE_MS / 1e3 + 1.0));
    l.step();
    assert!(l.tracer.is_none() && frame(&l).is_none(), "let go");
    l.take(Cmd::Run(Run::Trace));
    goes_on(&mut l);
}

#[test]
fn a_kernel_being_built_uses_up_no_time() {
    let Some(mut l) = tracing(Denoise::Standard) else { return };
    let body = crate::viewport::scene::Body {
        id: "b1".into(),
        etag: "e1".into(),
        positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    let frosted = Finish { transmission_weight: 1.0, roughness: 0.5, ..Finish::plain(0xffffff) };
    let need = fundacad_tracer::kernel_of([feed::page_material(Some(&frosted))].iter());
    let ready = |l: &Loop| l.shared.status.lock().unwrap().kernels[need];
    assert!(!ready(&l));
    l.take(Cmd::All(vec![
        Cmd::Bodies(vec![(Arc::new(body), Some(frosted), Default::default(), vec![])]),
        Cmd::Mark(2),
    ]));
    let started = Instant::now();
    l.step();
    let took = started.elapsed();
    assert!(ready(&l));
    let built = l.trace_since.unwrap().duration_since(started);
    assert!(built > Duration::from_millis(1));
    assert!(l.spent + built <= took + SLICE_GAP, "{:?} and {built:?} in {took:?}", l.spent);
    step_until(&mut l, |f| f.mark == 2 && f.samples > 0);
}

#[test]
fn light_held_back_for_a_picture_gets_the_whole_time_limit() {
    let Some(mut l) = tracing(Denoise::Standard) else { return };
    run_out_of_time(&mut l);
    (l.wanted.room.2, l.deferred) = (true, true);
    l.end_picture();
    goes_on(&mut l);
}
