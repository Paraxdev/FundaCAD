use std::env;
use std::process::Command;
use std::sync::{Condvar, Mutex, PoisonError, RwLock};
use std::thread;

const CHILD_TEST: &str = "FUNDACAD_GEOM_TEST_CHILD";
const CHILD_STARTED: &str = "FUNDACAD_GEOM_TEST_STARTED";

// Each native test may use its own OpenCASCADE and Rayon worker pools and
// gigabytes of memory, so only a few run at once.
static RUNNING: Mutex<usize> = Mutex::new(0);
static FREED: Condvar = Condvar::new();
static ALONE: RwLock<()> = RwLock::new(());

struct Slot;

impl Slot {
    fn take() -> Self {
        let most = thread::available_parallelism().map_or(1, |cpus| (cpus.get() / 2).clamp(1, 4));
        let running = RUNNING.lock().unwrap();
        *FREED.wait_while(running, |running| *running >= most).unwrap() += 1;
        Self
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        *RUNNING.lock().unwrap() -= 1;
        FREED.notify_one();
    }
}

pub fn run(qualified_name: &str, alone: bool, test: impl FnOnce()) {
    let (_, name) = qualified_name.split_once("::").expect("integration test module");
    if let Some(child) = env::var_os(CHILD_TEST) {
        assert_eq!(child, name, "unexpected geometry test in child process");
        eprintln!("{CHILD_STARTED}");
        test();
        return;
    }

    // A failed test poisons the lock, which guards no data.
    let _alone = alone.then(|| ALONE.write().unwrap_or_else(PoisonError::into_inner));
    let _shared = (!alone).then(|| ALONE.read().unwrap_or_else(PoisonError::into_inner));
    let _slot = Slot::take();
    let output = Command::new(env::current_exe().expect("geometry test executable"))
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(CHILD_TEST, name)
        .output()
        .expect("run isolated geometry test");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    print!("{stdout}");
    for line in stderr.lines().filter(|line| *line != CHILD_STARTED) {
        eprintln!("{line}");
    }
    assert!(output.status.success(), "geometry test {name} exited with {}", output.status);
    assert!(stderr.lines().any(|line| line == CHILD_STARTED), "geometry test {name} did not run");
}
