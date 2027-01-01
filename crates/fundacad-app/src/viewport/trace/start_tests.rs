//! The start of a tracer against drivers that answer late, never or with a refusal, on a clock the test moves.

use std::collections::VecDeque;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::avail::Avail;
use super::prefs::TracerPref::{Auto, Cpu, Gpu};
use super::start::{launch, reason, Fail, Limits, Made, Start, Step};
use fundacad_tracer::Refusal;

type Answer = Result<&'static str, Fail>;

const LIMITS: Limits = Limits { late: Duration::from_secs(8), stand_in: Duration::from_secs(60) };

type Calls = VecDeque<(bool, Sender<Answer>)>;

/// Every attempt made, each held until the test answers it.
#[derive(Clone, Default)]
struct Driver(Arc<Mutex<Calls>>);

struct Bench {
    driver: Driver,
    start: Start<&'static str>,
    zero: Instant,
    attempts: usize,
}

impl Bench {
    fn new() -> Self {
        let driver = Driver::default();
        let d = driver.clone();
        let make = move |cpu| {
            let (tx, rx) = channel();
            d.0.lock().unwrap().push_back((cpu, tx));
            rx.recv().unwrap_or(Err(no("dropped")))
        };
        Bench { driver, start: Start::new(Arc::new(make), LIMITS), zero: Instant::now(), attempts: 0 }
    }

    fn at(&mut self, s: u64) -> Step<&'static str> {
        self.start.poll(self.zero + Duration::from_secs(s))
    }

    /// The attempt started last, which adapter it is on and what answers it.
    fn started(&mut self) -> (bool, Sender<Answer>) {
        self.attempts += 1;
        let got = until(|| self.driver.0.lock().unwrap().pop_front());
        self.none_started();
        got
    }

    fn none_started(&self) {
        std::thread::sleep(Duration::from_millis(20));
        assert!(self.driver.0.lock().unwrap().is_empty(), "another attempt after {}", self.attempts);
    }

    /// The step that an answer just sent leads to, past the ones before it reached the channel.
    fn next(&mut self, s: u64, before: Step<&'static str>) -> Step<&'static str> {
        until(|| Some(self.at(s)).filter(|now| *now != before))
    }
}

fn until<R>(mut f: impl FnMut() -> Option<R>) -> R {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(r) = f() {
            return r;
        }
        assert!(Instant::now() < end, "nothing came");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn no(why: &str) -> Fail {
    Fail::Refused(Refusal::Device(why.into()))
}

fn slow() -> Fail {
    Fail::WarmUp("too slow".into())
}

fn crashed() -> Fail {
    Fail::CpuCrashed("0xc0000005".into())
}

const PROBING: Step<&str> = Step::Wait(Avail::Probing);
const LATE: Step<&str> = Step::Wait(Avail::Late);
const STAND_IN: Step<&str> = Step::Wait(Avail::StandIn);
const PREPARING: Step<&str> = Step::Wait(Avail::Preparing);

#[test]
fn a_late_graphics_card_is_said_to_be_late_and_still_taken() {
    let mut b = Bench::new();
    b.start.begin(Auto);
    assert_eq!(b.at(0), PROBING);
    let (cpu, gpu) = b.started();
    assert!(!cpu);
    assert_eq!((b.at(7), b.at(8), b.at(59)), (PROBING, LATE, LATE));
    b.none_started();
    gpu.send(Ok("card")).unwrap();
    assert_eq!(b.next(59, LATE), Step::Made("card", Made::Gpu));
    assert!(!b.start.waiting());
    assert_eq!(b.at(100), Step::Idle);
    b.none_started();
}

#[test]
fn auto_starts_the_cpu_beside_a_hung_driver_and_the_card_wins_during_the_warm_up() {
    let mut b = Bench::new();
    b.start.begin(Auto);
    b.at(0);
    let (_, gpu) = b.started();
    assert_eq!(b.at(60), STAND_IN);
    let (cpu, software) = b.started();
    assert!(cpu);
    assert_eq!(b.at(900), STAND_IN);
    gpu.send(Ok("card")).unwrap();
    assert_eq!(b.next(900, STAND_IN), Step::Made("card", Made::Gpu));
    software.send(Ok("software")).unwrap();
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!((b.at(901), b.at(902)), (Step::Idle, Step::Idle), "nobody waits for it any more");
}

#[test]
fn the_card_replaces_a_software_tracer_that_already_traces() {
    let mut b = Bench::new();
    b.start.begin(Auto);
    b.at(0);
    let (_, gpu) = b.started();
    b.at(60);
    let (_, software) = b.started();
    software.send(Ok("software")).unwrap();
    assert_eq!(b.next(300, STAND_IN), Step::Made("software", Made::Cpu));
    assert!(!b.start.waiting());
    assert_eq!(b.at(301), Step::Idle);
    gpu.send(Ok("card")).unwrap();
    assert_eq!(b.next(4000, Step::Idle), Step::Made("card", Made::Gpu));
    b.none_started();
}

#[test]
fn a_card_that_refuses_after_the_stand_in_traces_changes_nothing() {
    let mut b = Bench::new();
    b.start.begin(Auto);
    b.at(0);
    let (_, gpu) = b.started();
    b.at(60);
    let (_, software) = b.started();
    software.send(Ok("software")).unwrap();
    b.next(300, STAND_IN);
    gpu.send(Err(no("lost"))).unwrap();
    for s in 301..320 {
        assert_eq!(b.at(s), Step::Idle);
        std::thread::sleep(Duration::from_millis(2));
    }
    b.none_started();
}

#[test]
fn a_true_refusal_goes_to_the_cpu_at_once() {
    let mut b = Bench::new();
    b.start.begin(Auto);
    b.at(0);
    b.started().1.send(Err(Fail::Refused(Refusal::NoAdapter))).unwrap();
    assert_eq!(b.next(1, PROBING), PREPARING);
    let (cpu, software) = b.started();
    assert!(cpu);
    software.send(Err(no("no compiler"))).unwrap();
    assert_eq!(b.next(2, PREPARING), Step::Failed(Fail::Refused(Refusal::NoAdapter)));
    assert_eq!(b.at(3), Step::Idle);
}

#[test]
fn the_gpu_choice_never_starts_the_cpu_and_the_cpu_choice_never_the_gpu() {
    let mut b = Bench::new();
    b.start.begin(Gpu);
    b.at(0);
    let (cpu, gpu) = b.started();
    assert!(!cpu);
    assert_eq!(b.at(4000), LATE);
    b.none_started();
    gpu.send(Err(no("lost"))).unwrap();
    assert_eq!(b.next(4000, LATE), Step::Failed(no("lost")));

    let mut b = Bench::new();
    b.start.begin(Cpu);
    assert_eq!(b.at(0), PREPARING);
    let (cpu, software) = b.started();
    assert!(cpu);
    software.send(Ok("software")).unwrap();
    assert_eq!(b.next(5, PREPARING), Step::Made("software", Made::Cpu));
    b.none_started();
}

#[test]
fn a_hung_driver_is_asked_once_however_often_it_is_tried_again() {
    let mut b = Bench::new();
    for (s, pref) in [(0, Gpu), (20, Auto), (30, Cpu), (40, Gpu), (50, Auto)] {
        b.start.begin(pref);
        b.at(s);
    }
    let first = until(|| b.driver.0.lock().unwrap().pop_front());
    let second = until(|| b.driver.0.lock().unwrap().pop_front());
    assert_ne!(first.0, second.0, "one attempt an adapter");
    b.none_started();
    assert_eq!(b.at(60), STAND_IN, "the wait counts from the first ask");
    b.none_started();
    let gpu = if first.0 { &second.1 } else { &first.1 };
    gpu.send(Ok("card")).unwrap();
    assert_eq!(b.next(60, STAND_IN), Step::Made("card", Made::Gpu));
}

#[test]
fn a_warm_up_that_ran_out_is_told_while_the_card_may_still_come_and_can_be_tried_again() {
    let mut b = Bench::new();
    b.start.begin(Auto);
    b.at(0);
    let (_, gpu) = b.started();
    b.at(60);
    b.started().1.send(Err(slow())).unwrap();
    assert_eq!(b.next(1900, STAND_IN), Step::Failed(slow()));
    assert_eq!(b.at(1901), Step::Idle);
    b.none_started();
    b.start.begin(Auto);
    assert_eq!(b.at(1902), STAND_IN);
    // The sender stays, a dropped one answers as a refusal and can beat the card.
    let (cpu, _software) = b.started();
    assert!(cpu, "only the CPU starts again, the card is still asked");
    gpu.send(Ok("card")).unwrap();
    assert_eq!(b.next(1903, STAND_IN), Step::Made("card", Made::Gpu));
}

#[test]
fn a_crash_is_told_while_the_card_may_still_come_and_can_be_tried_again() {
    let mut b = Bench::new();
    b.start.begin(Auto);
    b.at(0);
    let (_, _gpu) = b.started();
    b.at(60);
    b.started().1.send(Err(crashed())).unwrap();
    assert_eq!(b.next(1900, STAND_IN), Step::Failed(crashed()));
}

#[test]
fn a_card_that_drew_wrong_gives_way_to_the_cpu() {
    let mut b = Bench::new();
    let wrong = Fail::Refused(Refusal::SelfCheck("off".into()));
    b.start.begin_without_gpu(wrong.clone());
    assert_eq!(b.at(0), PREPARING);
    let (cpu, software) = b.started();
    assert!(cpu);
    software.send(Err(no("lost"))).unwrap();
    assert_eq!(b.next(1, PREPARING), Step::Failed(wrong));
}

#[test]
fn a_start_that_panics_is_a_refusal() {
    let make = |_| -> Answer { panic!("expected here") };
    let mut s = Start::new(Arc::new(make), LIMITS);
    s.begin(Gpu);
    let now = Instant::now();
    let step = until(|| Some(s.poll(now)).filter(|n| *n != PROBING));
    assert_eq!(step, Step::Failed(no("the tracer panicked while starting")));
}

#[test]
fn a_refused_auto_greys_the_mode_for_the_gpu_unless_only_software_was_found() {
    let limits = Fail::Refused(Refusal::Limits { name: "GPU".into(), storage: 8 });
    let cpu = Fail::Refused(Refusal::Cpu { name: "WARP".into() });
    assert_eq!(reason(Some(limits.clone()), Some(no("lost"))), limits);
    assert_eq!(reason(Some(limits.clone()), Some(slow())), slow());
    assert_eq!(reason(Some(limits), Some(crashed())), crashed());
    assert_eq!(reason(Some(cpu.clone()), Some(no("lost"))), no("lost"));
    assert_eq!(reason(Some(cpu.clone()), None), cpu);
    assert_eq!(reason(None, Some(no("lost"))), no("lost"));
    assert_eq!(reason(None, None), Fail::Refused(Refusal::NoAdapter));
}

#[test]
fn a_start_runs_on_a_thread_the_system_does_not_throttle() {
    let held = launch(|| fundacad_core::qos::holds(fundacad_core::qos::Class::Waited)).unwrap();
    assert_eq!(held.recv_timeout(Duration::from_secs(10)), Ok(true));
}

#[test]
fn a_card_asked_again_behind_a_stand_in_only_ever_brings_a_tracer() {
    let mut b = Bench::new();
    b.start.begin_behind(b.zero);
    let (cpu, card) = b.started();
    assert!(!cpu && !b.start.waiting());
    assert_eq!(b.at(100), Step::Idle, "no lateness and no second software tracer");
    card.send(Ok("card")).unwrap();
    assert_eq!(b.next(101, Step::Idle), Step::Made("card", Made::Gpu));

    b.start.begin_behind(b.zero);
    let (_, card) = b.started();
    card.send(Err(no("lost"))).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!((b.at(1), b.at(2)), (Step::Idle, Step::Idle), "the stand-in stays without a word");
    b.none_started();
}
