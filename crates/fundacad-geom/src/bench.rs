//! Phase timings for the benchmarks, the Rust side of `_timed` in `bench_import.py`. Recording is off unless
//! `FUNDACAD_BENCH_PHASES` is set. A job thread also publishes its phases, so a reaped job says where it was.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static ON: AtomicBool = AtomicBool::new(false);
static TRACE: AtomicBool = AtomicBool::new(false);
static READ: OnceLock<()> = OnceLock::new();

fn table() -> &'static Mutex<BTreeMap<&'static str, (f64, u64)>> {
    static T: OnceLock<Mutex<BTreeMap<&'static str, (f64, u64)>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn on() -> bool {
    READ.get_or_init(|| {
        let set = std::env::var_os("FUNDACAD_BENCH_PHASES").is_some_and(|v| v != "0");
        ON.store(set, Ordering::Relaxed);
        TRACE.store(set && std::env::var_os("FUNDACAD_BENCH_TRACE").is_some_and(|v| v != "0"), Ordering::Relaxed);
    });
    ON.load(Ordering::Relaxed)
}

fn since_start() -> f64 {
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// Times `f` under `name`, summing calls. An outer phase includes nested ones, as in bench_import.py.
/// `FUNDACAD_BENCH_TRACE` prints each phase as it opens and closes, so a hanging run names its phase.
pub fn phase<T>(name: &'static str, f: impl FnOnce() -> T) -> T {
    let _at = Inside::enter(name);
    if !on() {
        return f();
    }
    let trace = TRACE.load(Ordering::Relaxed);
    if trace {
        eprintln!("[{:9.3}] > {name}", since_start());
    }
    let began = Instant::now();
    let out = f();
    let secs = began.elapsed().as_secs_f64();
    if trace {
        eprintln!("[{:9.3}] < {name} {secs:.3}s", since_start());
    }
    if let Ok(mut t) = table().lock() {
        let e = t.entry(name).or_insert((0.0, 0));
        e.0 += secs;
        e.1 += 1;
    }
    out
}

/// `phase` for a runtime name. The name is leaked once so the table stays keyed by `&'static str`,
/// and nothing is leaked while recording is off.
pub fn phase_named<T>(name: &str, f: impl FnOnce() -> T) -> T {
    if !on() {
        let _at = Inside::enter(name);
        return f();
    }
    static NAMES: OnceLock<Mutex<std::collections::HashSet<&'static str>>> = OnceLock::new();
    let names = NAMES.get_or_init(|| Mutex::new(std::collections::HashSet::new()));
    let interned = match names.lock() {
        Ok(mut set) => match set.get(name) {
            Some(s) => *s,
            None => {
                let s: &'static str = Box::leak(name.to_owned().into_boxed_str());
                set.insert(s);
                s
            }
        },
        Err(_) => return f(),
    };
    phase(interned, f)
}

/// A plain number in the report, for a count a phase cannot show.
pub fn note(name: &'static str, value: usize) {
    if !on() {
        return;
    }
    if let Ok(mut t) = table().lock() {
        t.insert(name, (0.0, value as u64));
    }
}

/// Every phase recorded so far, as `{"name": [seconds, calls]}`.
pub fn report() -> serde_json::Value {
    let Ok(t) = table().lock() else {
        return serde_json::Value::Null;
    };
    serde_json::Value::Object(
        t.iter().map(|(k, (s, n))| ((*k).to_string(), serde_json::json!([(s * 1000.0).round() / 1000.0, n]))).collect(),
    )
}

/// Prints the phases since the last dump, with the process's peak memory, to stderr and starts over.
/// The worker calls it after each job, so a bench run through the real worker still sees its phases.
pub fn dump(label: &str) {
    if !on() {
        return;
    }
    let mut r = report();
    if let (serde_json::Value::Object(m), Some(peak)) = (&mut r, peak_memory()) {
        m.insert("peakMiB".into(), serde_json::json!(peak / (1024 * 1024)));
    }
    eprintln!("[bench] {label} {r}");
    reset();
}

/// The peak working set of this process in bytes.
#[cfg(windows)]
pub fn peak_memory() -> Option<u64> {
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut c: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    (ok != 0).then_some(c.PeakWorkingSetSize as u64)
}

/// The peak resident set of this process in bytes.
#[cfg(unix)]
pub fn peak_memory() -> Option<u64> {
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) } != 0 {
        return None;
    }
    let scale = if cfg!(target_os = "macos") { 1 } else { 1024 };
    Some(u.ru_maxrss as u64 * scale)
}

pub fn reset() {
    if let Ok(mut t) = table().lock() {
        t.clear();
    }
}

thread_local! {
    static STACK: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

fn published() -> &'static Mutex<String> {
    static W: OnceLock<Mutex<String>> = OnceLock::new();
    W.get_or_init(|| Mutex::new(String::new()))
}

fn publish(stack: &[String]) {
    if let Ok(mut w) = published().lock() {
        *w = stack.join(" > ");
    }
}

/// While alive, the phases this thread enters are what [`doing`] reports.
pub struct Tracked(());

impl Drop for Tracked {
    fn drop(&mut self) {
        STACK.with(|s| *s.borrow_mut() = None);
        publish(&[]);
    }
}

pub fn track_this_thread() -> Tracked {
    STACK.with(|s| *s.borrow_mut() = Some(Vec::new()));
    publish(&[]);
    Tracked(())
}

/// The phases the tracked thread is inside, outermost first.
pub fn doing() -> Option<String> {
    published().lock().ok().map(|w| w.clone()).filter(|w| !w.is_empty())
}

struct Inside(bool);

impl Inside {
    fn enter(name: &str) -> Inside {
        Inside(STACK.with(|s| match s.borrow_mut().as_mut() {
            Some(stack) => {
                stack.push(name.to_owned());
                publish(stack);
                true
            }
            None => false,
        }))
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        if !self.0 {
            return;
        }
        STACK.with(|s| {
            if let Some(stack) = s.borrow_mut().as_mut() {
                stack.pop();
                publish(stack);
            }
        });
    }
}
