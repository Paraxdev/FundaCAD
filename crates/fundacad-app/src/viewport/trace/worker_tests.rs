//! The loop stepped by hand on the machine's GPU, skipped where there is none.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::start::{Fail, Limits as StartLimits, Made, Step};
use super::ways::Bad;
use super::{
    avail, cpu_failed, create, feed, not_warm, self_check, serve, Avail, Cmd, Denoising, Dressed, Finish, Frame, Loop,
    Refusal, Run, Shared, Tracer, CREATE_LIMIT, SLICE_GAP,
};
use crate::viewport::trace::limits::{Limits, Side};
use crate::viewport::trace::prefs::{Denoise, TracerPref};
use crate::viewport::trace::state::IDLE_DISPOSE_MS;
use fundacad_tracer::Path as TracePath;

const CAP: u32 = 1_000_000;
const LIMIT: u32 = 30;

#[test]
fn only_a_view_at_rest_goes_without_a_gap() {
    use super::{gap_due, RESTED_RUN};
    assert_eq!([gap_due(false, Duration::ZERO), gap_due(false, RESTED_RUN)], [true; 2]);
    assert_eq!([gap_due(true, RESTED_RUN / 2), gap_due(true, RESTED_RUN)], [false, true]);
}

/// A still view traced up to a time limit no step here reaches by itself, a few samples in.
fn tracing(denoise: Denoise) -> Option<Loop> {
    let tracer = match create(CREATE_LIMIT) {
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
    l.step();
    assert!(l.start.waiting(), "a new one is on its way");
    let until = Instant::now() + CREATE_LIMIT;
    l.spare = loop {
        match l.start.poll(Instant::now()) {
            Step::Made(t, _) => break Some(t),
            Step::Wait(_) => std::thread::sleep(Duration::from_millis(5)),
            _ => panic!("no tracer"),
        }
        assert!(Instant::now() < until, "no tracer in time");
    };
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
    let ready = |l: &Loop| l.shared.status.lock().unwrap().kernels.get(need) == Some(&true);
    assert!(!ready(&l));
    l.take(Cmd::All(vec![
        Cmd::Bodies(vec![Dressed { body: Arc::new(body), finish: Some(frosted), ..Default::default() }]),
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

/// Runs the test `name` in a process of its own, as what the mode reads is one for the process. False in that process.
fn elsewhere(name: &str) -> bool {
    const ALONE: &str = "FUNDA_TEST_TRACE_WORKER";
    if std::env::var_os(ALONE).is_some() {
        return false;
    }
    let ran = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--nocapture", &format!("viewport::trace::worker::tests::{name}")])
        .env(ALONE, "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stdout).into_owned();
    assert!(ran.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&ran.stderr));
    true
}

fn reads(what: impl Fn(&Avail) -> bool) -> Avail {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let a = avail::get();
        if what(&a) {
            return a;
        }
        assert!(Instant::now() < until, "stuck at {a:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

const SOON: StartLimits = StartLimits { late: Duration::from_millis(50), stand_in: Duration::from_millis(150) };

type Asked = std::sync::mpsc::Receiver<(bool, std::sync::mpsc::Sender<Result<fundacad_tracer::Tracer, Fail>>)>;

/// The tracer thread's own loop, each attempt handed to the test to answer.
fn thread(pref: TracerPref) -> (std::sync::mpsc::Sender<Cmd>, Asked, Arc<Shared>, std::thread::JoinHandle<()>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let (ask, asked) = std::sync::mpsc::channel();
    let shared = Arc::new(Shared::default());
    let s = shared.clone();
    let make = move |cpu| {
        let (answer, answered) = std::sync::mpsc::channel();
        let _ = ask.send((cpu, answer));
        answered.recv().unwrap_or_else(|_| Err(Fail::Refused(Refusal::NoAdapter)))
    };
    let run = std::thread::spawn(move || {
        let mut l = Loop::making(s, pref, Arc::new(make));
        l.start.limits = SOON;
        serve(&rx, &mut l);
    });
    (tx, asked, shared, run)
}

const WAIT: Duration = Duration::from_secs(30);

#[test]
fn the_thread_answers_while_a_driver_hangs_and_starts_again_when_asked() {
    if elsewhere("the_thread_answers_while_a_driver_hangs_and_starts_again_when_asked") {
        return;
    }
    let (tx, asked, _, run) = thread(TracerPref::Gpu);
    let (cpu, hung) = asked.recv_timeout(WAIT).unwrap();
    assert!(!cpu);
    reads(|a| *a == Avail::Late);
    assert!(!avail::claim_retry(), "a driver still asked is not asked again");
    tx.send(Cmd::Tracer(TracerPref::Cpu)).unwrap();
    let (cpu, software) = asked.recv_timeout(WAIT).unwrap();
    assert!(cpu);
    reads(|a| *a == Avail::Preparing);
    assert!(avail::take_notices().is_empty());
    software.send(Err(Fail::WarmUp("too slow".into()))).unwrap();
    reads(|a| matches!(a, Avail::Refused { class: Some("warmup"), .. }));
    // The mode reads as refused a moment before the notice is out.
    let until = Instant::now() + WAIT;
    let said = loop {
        let said = avail::take_notices();
        if !said.is_empty() || Instant::now() > until {
            break said;
        }
    };
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("too slow"), "{said:?}");

    assert!(avail::claim_retry() && !avail::claim_retry(), "a double click starts one");
    tx.send(Cmd::Retry).unwrap();
    let (cpu, _software) = asked.recv_timeout(WAIT).unwrap();
    assert!(cpu);
    reads(|a| *a == Avail::Preparing);

    tx.send(Cmd::Tracer(TracerPref::Auto)).unwrap();
    reads(|a| *a == Avail::StandIn);
    hung.send(Err(Fail::Refused(Refusal::Device("lost".into())))).unwrap();
    reads(|a| *a == Avail::Preparing);
    assert!(asked.try_recv().is_err(), "both adapters are asked already");
    drop(tx);
    run.join().unwrap();
}

#[test]
fn a_failed_warm_up_names_the_limit_only_once_it_ran_out() {
    let (limit, broken) = (Duration::from_secs(1800), "the shader did not compile");
    let late = not_warm("the GPU did not finish a frame within 1800 s", limit, limit);
    assert_eq!(late, "the software adapter did not compile the kernels within 30 minutes");
    let early = not_warm(broken, limit - Duration::from_millis(1), limit);
    assert_eq!(early, "the software adapter could not compile the kernels, the shader did not compile");
}

#[test]
fn two_faults_stop_the_tracer_until_it_is_asked_again() {
    if elsewhere("two_faults_stop_the_tracer_until_it_is_asked_again") {
        return;
    }
    let make = |_| Err(Fail::Refused(Refusal::Device("lost".into())));
    let mut l = Loop::making(Arc::new(Shared::default()), TracerPref::Gpu, Arc::new(make));
    avail::set(Avail::Ready);
    l.fault("the device was lost".into());
    assert_eq!((avail::get(), l.faults), (Avail::Ready, 1));
    l.fault("the device was lost".into());
    assert_eq!(avail::get(), Avail::Fault);
    let said = avail::take_notices();
    assert!(said[1].ends_with("Path tracing is off, choose Path traced to try again."), "{said:?}");
    assert!(avail::claim_retry());
    l.take(Cmd::Retry);
    assert!(l.reprobe);
    l.probe();
    assert_eq!((avail::get(), l.faults, l.start.waiting()), (Avail::Probing, 0, true));
}

#[test]
fn a_late_card_traces_and_takes_over_from_the_stand_in() {
    if elsewhere("a_late_card_traces_and_takes_over_from_the_stand_in") {
        return;
    }
    // Both are made on the GPU here, what a software tracer draws is another test's matter.
    let (Ok(card), Ok(software)) = (create(CREATE_LIMIT), create(CREATE_LIMIT)) else {
        return eprintln!("skipped: no tracer");
    };
    let (tx, asked, shared, run) = thread(TracerPref::Auto);
    let settled = |mark: u64, after: u64| {
        let until = Instant::now() + WAIT;
        loop {
            assert_eq!(avail::get(), Avail::Ready, "the mode stays up through the change");
            match shared.frame.lock().unwrap().as_ref() {
                Some(f) if f.mark == mark && f.settled && f.seq > after => return f.seq,
                _ => assert!(Instant::now() < until, "no picture"),
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let (_, gpu) = asked.recv_timeout(WAIT).unwrap();
    let (cpu, stand_in) = asked.recv_timeout(WAIT).unwrap();
    assert!(cpu);
    reads(|a| *a == Avail::StandIn);
    tx.send(Cmd::All(vec![
        Cmd::Size(80, 64),
        Cmd::Camera(Default::default()),
        Cmd::Cap(32),
        Cmd::Mark(1),
        Cmd::Run(Run::Trace),
    ]))
    .unwrap();
    stand_in.send(Ok(software)).unwrap();
    reads(|a| *a == Avail::Ready);
    let first = settled(1, 0);
    // Both are the same card here, so only a new tracer's own label tells them apart.
    shared.status.lock().unwrap().adapter = "stand in".into();
    gpu.send(Ok(card)).unwrap();
    let until = Instant::now() + WAIT;
    while shared.status.lock().unwrap().adapter == "stand in" {
        assert!(Instant::now() < until, "the card never took over");
        std::thread::sleep(Duration::from_millis(2));
    }
    let second = settled(1, first);
    tx.send(Cmd::Mark(2)).unwrap();
    settled(2, second);
    assert!(asked.try_recv().is_err(), "nothing else was made");
    drop(tx);
    run.join().unwrap();
}

/// As a card whose ray queries draw wrong.
fn only_the_own_bvh(t: &mut Tracer) -> Result<(), Bad> {
    if t.path() == TracePath::RayQuery {
        Err(Bad::Drew("wrong".into()))
    } else {
        Ok(())
    }
}

#[test]
fn a_device_lost_in_the_check_can_be_tried_again() {
    let stopped = Bad::Stopped("the device was lost".into());
    assert!(cpu_failed(stopped).avail().can_retry());
    assert!(cpu_failed(Bad::Drew("off".into())).avail().is_final());
    if elsewhere("a_device_lost_in_the_check_can_be_tried_again") {
        return;
    }
    if create(CREATE_LIMIT).is_err() {
        return eprintln!("skipped: no tracer");
    }
    let mut l = Loop::new(Arc::new(Shared::default()), TracerPref::Gpu);
    l.check = |t| {
        t.lose_device_for_test();
        self_check(t)
    };
    l.take(Cmd::Run(Run::Trace));
    l.probe();
    started(&mut l, |_| matches!(avail::get(), Avail::Refused { .. }));
    assert!(matches!(avail::get(), Avail::Refused { class: None, .. }), "{:?}", avail::get());
    assert_eq!(avail::take_notices().len(), 1);

    assert!(avail::claim_retry());
    l.check = |_| Ok(());
    l.take(Cmd::Retry);
    l.probe();
    started(&mut l, |l| l.tracer.is_some());

    l.failed_check(Bad::Drew("off".into()));
    assert!(avail::get().is_final(), "a wrong picture stays refused");
}

fn with_wrong_rays(pref: TracerPref) -> Option<Loop> {
    match create(CREATE_LIMIT) {
        Ok(t) if t.path() == TracePath::RayQuery => {}
        _ => {
            eprintln!("skipped: no ray queries");
            return None;
        }
    }
    let mut l = Loop::new(Arc::new(Shared::default()), pref);
    l.check = only_the_own_bvh;
    l.take(Cmd::All(vec![
        Cmd::Size(80, 64),
        Cmd::Camera(Default::default()),
        Cmd::Cap(32),
        Cmd::Mark(1),
        Cmd::Run(Run::Trace),
    ]));
    Some(l)
}

fn started(l: &mut Loop, done: impl Fn(&Loop) -> bool) {
    let until = Instant::now() + CREATE_LIMIT;
    while !done(l) {
        assert!(Instant::now() < until, "stuck at {:?}", avail::get());
        l.step_start();
        if avail::get() == Avail::Ready {
            l.step();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_card_whose_rays_draw_wrong_traces_with_the_own_bvh() {
    if elsewhere("a_card_whose_rays_draw_wrong_traces_with_the_own_bvh") {
        return;
    }
    let Some(mut l) = with_wrong_rays(TracerPref::Gpu) else { return };
    l.probe();
    started(&mut l, |l| frame(l).is_some_and(|f| f.settled));
    let t = l.tracer.as_ref().unwrap();
    assert_eq!((t.path(), t.on_cpu(), l.gpu_fails), (TracePath::Software, false, 0));
    assert!(avail::take_notices().is_empty(), "nothing failed for the person");
    assert_eq!(create(CREATE_LIMIT).unwrap().path(), TracePath::Software, "previews follow");
}

#[test]
fn a_late_card_whose_rays_draw_wrong_comes_back_behind_the_stand_in() {
    if elsewhere("a_late_card_whose_rays_draw_wrong_comes_back_behind_the_stand_in") {
        return;
    }
    let Some(mut l) = with_wrong_rays(TracerPref::Auto) else { return };
    let (card, stand_in) = (create(CREATE_LIMIT).unwrap(), create(CREATE_LIMIT).unwrap());
    l.made(stand_in, Made::Cpu);
    l.step();
    assert!(l.tracer.is_some());
    l.made(card, Made::Gpu);
    assert!(l.tracer.is_some() && l.from_cpu, "the stand-in traces on");
    assert!(!l.start.waiting());
    started(&mut l, |l| !l.from_cpu && l.tracer.is_some());
    assert_eq!(l.tracer.as_ref().unwrap().path(), TracePath::Software);
    assert_eq!((avail::get(), l.use_cpu), (Avail::Ready, false));
}

fn one_body(etag: &str) -> Cmd {
    let body = crate::viewport::scene::Body {
        id: "b1".into(),
        etag: etag.into(),
        positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    Cmd::Bodies(vec![Dressed { body: Arc::new(body), ..Default::default() }])
}

fn picture(id: u64, samples: u32) -> Cmd {
    let limits = Limits { denoise: Denoise::Off, sample_cap: samples, ..Side::Picture.defaults() };
    Cmd::Picture(super::super::picture::Request { id, width: 256, height: 256, share: 1.0, limits })
}

#[test]
fn an_edit_during_a_picture_waits_for_it_and_is_not_shown_as_the_old_scene() {
    let Some(mut l) = tracing(Denoise::Off) else { return };
    l.take(picture(7, 1_000_000));
    l.step();
    assert!(l.picture.is_some(), "{:?}", l.shared.picture.lock().unwrap().as_ref().map(|p| p.id));
    l.take(Cmd::All(vec![one_body("e2"), Cmd::Mark(2)]));
    for _ in 0..10 {
        l.step();
        assert!(l.picture.is_some(), "the picture ended too soon to tell");
        assert_ne!(frame(&l).unwrap().mark, 2, "the old scene under the mark of the new one");
    }
    l.take(Cmd::CancelPicture(7));
    step_until(&mut l, |f| f.mark == 2 && f.samples > 0);
}

#[test]
fn an_edit_kept_for_a_picture_that_never_began_is_not_lost() {
    let Some(mut l) = tracing(Denoise::Off) else { return };
    l.take(Cmd::All(vec![picture(8, 5000), one_body("e2"), Cmd::Mark(2), Cmd::CancelPicture(8)]));
    assert!(!l.deferred, "the tracer still holds the scene before the edit");
    step_until(&mut l, |f| f.mark == 2 && f.samples > 0);
}

#[test]
fn a_picture_asked_for_during_another_shows_the_edit_made_meanwhile() {
    let Some(mut l) = tracing(Denoise::Off) else { return };
    l.take(picture(9, 5000));
    l.step();
    l.take(Cmd::All(vec![one_body("e2"), Cmd::Mark(2), picture(10, 5000)]));
    l.step();
    assert!(l.picture.as_ref().is_some_and(|p| p.id == 10) && !l.deferred);
}
