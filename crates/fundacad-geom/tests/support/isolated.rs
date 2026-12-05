use std::env;
use std::process::Command;
use std::sync::Mutex;

const CHILD_TEST: &str = "FUNDACAD_GEOM_TEST_CHILD";
const CHILD_STARTED: &str = "FUNDACAD_GEOM_TEST_STARTED";

// Each native test may use its own OpenCASCADE and Rayon worker pools.
// Avoid starting a pool for every libtest thread at once.
static CHILD: Mutex<()> = Mutex::new(());

pub fn run(qualified_name: &str, test: impl FnOnce()) {
    let (_, name) = qualified_name.split_once("::").expect("integration test module");
    if let Some(child) = env::var_os(CHILD_TEST) {
        assert_eq!(child, name, "unexpected geometry test in child process");
        eprintln!("{CHILD_STARTED}");
        test();
        return;
    }

    let _slot = CHILD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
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
