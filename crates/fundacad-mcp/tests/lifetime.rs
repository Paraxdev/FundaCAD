//! An engine goes with whoever started it, also one killed outright, which runs no cleanup: hosts kill servers
//! that way, and the engines of one test run once stayed behind by the hundred.

mod common;

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{env, Mcp, RealEngine};
use serde_json::json;

const GONE_WITHIN: Duration = Duration::from_secs(20);
/// Longer than any test here waits, so a job held this long is still running when the test judges. The engine
/// holds jobs only with its test ops on.
const HOLD: [(&str, &str); 2] = [("FUNDACAD_ENGINE_TEST_OPS", "1"), ("FUNDACAD_TEST_HOLD", "rebuild=120000")];

fn owner_binary() -> PathBuf {
    common::profile_dir().join("examples").join(if cfg!(windows) { "engine_owner.exe" } else { "engine_owner" })
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    let out = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .expect("tasklist is on Windows");
    String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
}

#[cfg(windows)]
fn kill(pid: u32) {
    let _ = Command::new("taskkill").args(["/F", "/PID", &pid.to_string()]).output();
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    // A zombie still answers signal 0, and whoever adopted the orphan may be slow to reap it.
    let zombie = std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|s| s.rsplit_once(") ").is_some_and(|(_, rest)| rest.starts_with('Z')));
    !zombie && unsafe { libc::kill(pid as libc::pid_t, 0) } == 0
}

#[cfg(unix)]
fn kill(pid: u32) {
    unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
}

fn gone_within(pid: u32, wait: Duration) -> bool {
    let deadline = Instant::now() + wait;
    while alive(pid) {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Start an owner, kill it alone and hard, and report its engine and whether that was gone within `wait`.
fn kill_owner(mode: &str, wait: Duration) -> (u32, bool) {
    let owner = owner_binary();
    assert!(owner.is_file(), "build the example first: {}", owner.display());
    let mut cmd = Command::new(&owner);
    cmd.arg(mode).stdout(Stdio::piped()).stderr(Stdio::null());
    if mode == "busy" {
        cmd.envs(HOLD);
    }
    let mut child = cmd.spawn().expect("the owner runs");
    let stdout = child.stdout.take().expect("piped");
    let pid = BufReader::new(stdout)
        .lines()
        .take(50)
        .filter_map(Result::ok)
        .find_map(|l| l.strip_prefix("PID ").and_then(|p| p.trim().parse().ok()))
        .unwrap_or_else(|| {
            let _ = child.kill();
            panic!("the owner never reported an engine pid")
        });
    assert!(alive(pid), "the engine was not running before the kill");

    // SIGKILL or TerminateProcess on the OWNER only: no tree sweep, and nothing in the owner gets to run.
    let _ = child.kill();
    let _ = child.wait();
    let gone = gone_within(pid, wait);
    if !gone {
        kill(pid);
    }
    (pid, gone)
}

#[test]
fn the_engine_dies_when_its_owner_is_killed_outright() {
    let (pid, gone) = kill_owner("link", GONE_WITHIN);
    assert!(gone, "{pid} outlived the process that started it");
}

#[test]
fn the_engine_dies_with_its_owner_in_the_middle_of_a_job() {
    let (pid, gone) = kill_owner("busy", GONE_WITHIN);
    assert!(gone, "{pid} outlived the process that started it, still computing");
}

#[test]
fn an_engine_started_with_no_owner_stays() {
    // A `--ws` started by hand, its stdin at end of file, serves on. This is also the control of the tests above:
    // something else on this machine reaping the engine would make them pass for nothing.
    let (pid, gone) = kill_owner("unowned", Duration::from_secs(3));
    assert!(!gone, "{pid} ended with nothing owning it");
}

#[test]
fn a_shared_engine_outlives_its_guests_and_goes_with_its_owner() {
    let mut engine = RealEngine::start();
    let port = engine.port.to_string();
    let shared = env(&[("FUNDACAD_ENGINE_TOKEN", &engine.token), ("FUNDACAD_ENGINE_PORT", &port)]);
    let build = |guest: &mut Mcp| {
        let out = guest.call("build", json!({}));
        assert!(!out.is_error, "{}\n{}", out.text, guest.log());
    };
    let mut first = Mcp::start(&shared, &std::env::temp_dir());
    let mut second = Mcp::start(&shared, &std::env::temp_dir());
    build(&mut first);
    build(&mut second);

    first.kill_hard();
    build(&mut second);
    second.hang_up();
    assert!(second.exited_within(GONE_WITHIN), "{}", second.log());
    assert!(engine.running(), "a guest leaving ended the engine it only borrowed");

    let mut third = Mcp::start(&shared, &std::env::temp_dir());
    build(&mut third);
    engine.let_go();
    let deadline = Instant::now() + GONE_WITHIN;
    while engine.running() {
        assert!(Instant::now() < deadline, "the engine stayed after its owner let go, a guest still on it");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_server_whose_client_left_in_the_middle_of_a_build_still_exits() {
    let mut server = Mcp::start(&env(&HOLD), &std::env::temp_dir());
    server.ask("build", json!({}));
    // The engine starts and takes the job; a build that answered would make this test prove nothing.
    std::thread::sleep(Duration::from_secs(5));
    server.hang_up();
    assert!(server.exited_within(Duration::from_secs(40)), "{}", server.log());
}

#[test]
fn a_file_the_client_asked_for_is_written_after_it_left() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("part.step");
    let hold = [("FUNDACAD_ENGINE_TEST_OPS", "1"), ("FUNDACAD_TEST_HOLD", "export=15000")];
    let mut server = Mcp::start(&env(&hold), &std::env::temp_dir());
    let added = server.call("feature_add", json!({"feature": {"type": "box", "length": 21, "width": 13, "height": 7}}));
    assert!(!added.is_error, "{}", added.text);
    server.ask("export", json!({"path": path.to_string_lossy(), "format": "step"}));
    server.hang_up();
    assert!(server.exited_within(Duration::from_secs(60)), "{}", server.log());
    let step = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(step.trim_end().ends_with("END-ISO-10303-21;"), "{}", server.log());
}
