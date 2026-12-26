use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{claim, decode, encode, key_of, launch_paths, takes_part, Claim, Endpoint, Reach, Request, Waits};

/// For what has to happen, which a loaded machine may be slow at.
const PATIENT: Waits =
    Waits { connect: Duration::from_secs(20), ack: Duration::from_secs(20), reply: Duration::from_secs(25) };
/// For waits that have to run out.
const QUICK: Waits =
    Waits { connect: Duration::from_millis(300), ack: Duration::from_millis(300), reply: Duration::from_millis(900) };

fn args(list: &[&str]) -> Vec<OsString> {
    std::iter::once("fundacad-app").chain(list.iter().copied()).map(OsString::from).collect()
}

fn env<'a>(set: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
    move |k| set.iter().find(|(n, _)| *n == k).map(|(_, v)| OsString::from(v))
}

/// An endpoint for one test. On unix its socket and lock file live in a folder of their own that goes with it.
struct Spot {
    e: Endpoint,
    #[cfg(unix)]
    dir: PathBuf,
}

impl std::ops::Deref for Spot {
    type Target = Endpoint;
    fn deref(&self) -> &Endpoint {
        &self.e
    }
}

#[cfg(unix)]
impl Drop for Spot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn endpoint(name: &str) -> Spot {
    let key = key_of(&format!("test:{}:{name}", std::process::id()));
    #[cfg(unix)]
    {
        let dir = std::env::temp_dir().join(format!("fundacad2-test-{key}"));
        std::fs::create_dir_all(&dir).unwrap();
        Spot { e: Endpoint::in_dir(&dir, &key).expect("an endpoint in the temp folder"), dir }
    }
    #[cfg(windows)]
    Spot { e: Endpoint::for_key(&key).expect("a pipe name") }
}

fn primary(e: &Endpoint) -> super::Server {
    match claim(e, &[], QUICK) {
        Claim::Primary(s) => s,
        _ => panic!("the first launch runs the listener"),
    }
}

fn kind(c: &Claim) -> &'static str {
    match c {
        Claim::Primary(_) => "primary",
        Claim::Forwarded => "forwarded",
        Claim::Alone => "alone",
    }
}

/// Takes every request on a thread, as the window does, and hands back what it took.
fn taking(rx: async_channel::Receiver<Request>) -> std::sync::mpsc::Receiver<Vec<PathBuf>> {
    let (tx, got) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(r) = rx.recv_blocking() {
            if let Some(p) = r.take() {
                let _ = tx.send(p);
            }
        }
    });
    got
}

#[test]
fn a_plain_launch_takes_part() {
    assert!(takes_part(&args(&[]), env(&[])));
    assert!(takes_part(&args(&["D:/w/lid.funda"]), env(&[])));
}

#[test]
fn cli_modes_never_take_part() {
    for a in [
        &["--thumbnail", "a.funda", "a.png"][..],
        &["--mcp"],
        &["--engine", "--stdio"],
        &["--safe-mode"],
        &["a.funda", "--safe-mode"],
    ] {
        assert!(!takes_part(&args(a), env(&[])), "{a:?}");
    }
}

#[test]
fn shot_and_test_runs_and_safe_mode_never_take_part() {
    for k in ["FUNDA_SHOT", "FUNDA_SHOT_RUN", "FUNDA_KIT", "FUNDA_CONFIG_DIR"] {
        assert!(!takes_part(&args(&["a.funda"]), env(&[(k, "x")])), "{k}");
    }
    assert!(!takes_part(&args(&[]), env(&[("FUNDA_SHOT", "")])), "present counts, as for the settings folder");
    assert!(!takes_part(&args(&[]), env(&[("FUNDACAD_SAFE_MODE", "1")])));
}

#[test]
fn a_test_run_with_its_own_key_takes_part() {
    assert!(takes_part(&args(&[]), env(&[("FUNDA_SHOT", "a.png"), ("FUNDA_INSTANCE_KEY", "t1")])));
    assert!(!takes_part(&args(&["--mcp"]), env(&[("FUNDA_INSTANCE_KEY", "t1")])));
}

#[test]
fn launch_paths_are_absolute_and_skip_switches() {
    let cwd = std::env::temp_dir();
    let abs = cwd.join("b.fundab").to_string_lossy().into_owned();
    let got = launch_paths(&args(&["a.funda", "-psn_0_1", &abs]), &cwd).expect("UTF-8 paths");
    assert_eq!(got, [cwd.join("a.funda").to_string_lossy().into_owned(), abs]);
    assert_eq!(launch_paths(&args(&[]), &cwd), Some(vec![]));
}

#[test]
fn the_request_reads_back_and_strangers_are_refused() {
    let paths = vec!["C:/w/Lid v2.funda".to_string(), "/home/é/a b.step".to_string()];
    let line = encode(&paths);
    assert_eq!(line.last(), Some(&b'\n'));
    assert_eq!(decode(&line), Some(paths));
    assert_eq!(decode(&encode(&[])), Some(vec![]));
    assert_eq!(decode(br#"{"magic":"other","paths":[]}"#), None);
    assert_eq!(decode(br#"{"magic":"fundacad2-launch","paths":[1]}"#), None);
    assert_eq!(decode(b"GET / HTTP/1.1\r\n"), None);
}

#[test]
fn the_key_is_short_and_follows_its_source() {
    let a = key_of("dir:c:\\users\\a\\appdata\\roaming\\fundacad 2");
    assert_eq!(a.len(), 16);
    assert_eq!(a, key_of("dir:c:\\users\\a\\appdata\\roaming\\fundacad 2"));
    assert_ne!(a, key_of("dir:c:\\users\\b\\appdata\\roaming\\fundacad 2"));
}

#[test]
fn a_second_launch_hands_its_files_to_the_first() {
    let e = endpoint("forward");
    let got = taking(primary(&e).serve(PATIENT.ack));
    let files = vec!["D:/w/lid.funda".to_string(), "D:/w/bolt.step".to_string()];
    let second = claim(&e, &files, PATIENT);
    assert_eq!(kind(&second), "forwarded");
    assert_eq!(got.recv_timeout(PATIENT.reply).unwrap(), [PathBuf::from("D:/w/lid.funda"), "D:/w/bolt.step".into()]);
    assert_eq!(kind(&claim(&e, &[], PATIENT)), "forwarded", "a launch with no files brings the first to the front");
    assert_eq!(got.recv_timeout(PATIENT.reply).unwrap(), Vec::<PathBuf>::new());
}

#[test]
fn launches_one_after_another_all_reach_the_first() {
    let e = endpoint("many");
    let got = taking(primary(&e).serve(PATIENT.ack));
    for i in 0..5 {
        let f = format!("D:/w/{i}.funda");
        assert_eq!(kind(&claim(&e, std::slice::from_ref(&f), PATIENT)), "forwarded", "launch {i}");
        assert_eq!(got.recv_timeout(PATIENT.reply).unwrap(), [PathBuf::from(f)]);
    }
}

#[test]
fn a_window_that_never_takes_the_files_lets_the_launch_open_its_own() {
    let e = endpoint("wedged-window");
    // Long enough for the request to reach the channel before the listener gives up on the window.
    let requests = primary(&e).serve(Duration::from_secs(5));
    let at = Instant::now();
    assert_eq!(kind(&claim(&e, &["D:/w/a.funda".into()], PATIENT)), "alone");
    assert!(at.elapsed() < PATIENT.reply, "told no before the launch gave up, {:?}", at.elapsed());
    let late = requests.try_recv().expect("the request reached the channel");
    assert_eq!(late.take(), None, "the window does not open what the launch opened itself");
}

#[test]
fn a_listener_that_never_answers_lets_the_launch_open_its_own() {
    let e = endpoint("wedged-listener");
    let _held = primary(&e);
    let at = Instant::now();
    assert_eq!(kind(&claim(&e, &["D:/w/a.funda".into()], QUICK)), "alone");
    assert!(at.elapsed() < PATIENT.reply, "{:?}", at.elapsed());
}

#[test]
fn a_request_the_window_drops_is_refused_at_once() {
    let e = endpoint("dropped");
    let rx = primary(&e).serve(Duration::from_secs(60));
    std::thread::spawn(move || {
        while let Ok(r) = rx.recv_blocking() {
            drop(r);
        }
    });
    let at = Instant::now();
    assert_eq!(kind(&claim(&e, &[], PATIENT)), "alone");
    assert!(at.elapsed() < PATIENT.reply);
}

#[test]
fn a_gone_first_launch_leaves_the_name_free() {
    let e = endpoint("stale");
    drop(primary(&e));
    let again = claim(&e, &[], QUICK);
    assert_eq!(kind(&again), "primary");
}

#[cfg(unix)]
#[test]
fn a_socket_left_by_a_crash_is_replaced() {
    use std::os::unix::net::UnixListener;
    let e = endpoint("stale-socket");
    let socket = e.dir.join(format!("fundacad2-{}.sock", key_of(&format!("test:{}:stale-socket", std::process::id()))));
    drop(UnixListener::bind(&socket).unwrap());
    assert!(socket.exists(), "a dropped listener leaves its file, as a crash does");
    let got = taking(primary(&e).serve(PATIENT.ack));
    assert_eq!(kind(&claim(&e, &["/w/a.funda".into()], PATIENT)), "forwarded");
    assert_eq!(got.recv_timeout(PATIENT.reply).unwrap(), [PathBuf::from("/w/a.funda")]);
}

#[test]
fn a_second_running_listener_cannot_claim_the_name() {
    let e = endpoint("twice");
    let _first = primary(&e);
    let other = endpoint("twice");
    assert!(matches!(other.listen(), Ok(None)));
}

#[test]
fn a_launch_that_never_writes_does_not_hold_up_the_next() {
    let e = endpoint("silent");
    let got = taking(primary(&e).serve(Duration::from_secs(60)));
    let Reach::Ours(_silent) = e.connect() else { panic!("the listener is ours") };
    // Behind the silent one this launch would give up long before the listener does.
    assert_eq!(kind(&claim(&e, &["D:/w/a.funda".into()], PATIENT)), "forwarded");
    assert_eq!(got.recv_timeout(PATIENT.reply).unwrap(), [PathBuf::from("D:/w/a.funda")]);
}

#[test]
fn a_silent_launch_is_let_go_and_the_listener_keeps_serving() {
    let e = endpoint("silent-then");
    let got = taking(primary(&e).serve(Duration::from_secs(3)));
    let Reach::Ours(mut silent) = e.connect() else { panic!("the listener is ours") };
    let mut rest = Vec::new();
    use std::io::Read;
    let _ = silent.read_to_end(&mut rest);
    assert!(
        rest.is_empty()
            || rest
                == b"no
",
        "{rest:?}"
    );
    assert_eq!(kind(&claim(&e, &[], PATIENT)), "forwarded");
    assert_eq!(got.recv_timeout(PATIENT.reply).unwrap(), Vec::<PathBuf>::new());
}
