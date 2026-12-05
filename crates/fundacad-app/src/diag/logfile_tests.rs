use super::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-log-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_full_log_starts_a_new_generation_and_keeps_two_old_ones() {
    let dir = temp("rotate");
    let mut log = LogFile::open(&dir, 20).unwrap();
    for i in 0..8 {
        log.write_line(&format!("line {i} of the run")).unwrap();
    }
    let read = |n| fs::read_to_string(generation(&dir, n)).unwrap_or_default();
    assert_eq!(read(0), "line 6 of the run\nline 7 of the run\n");
    assert_eq!(read(1), "line 4 of the run\nline 5 of the run\n");
    assert_eq!(read(2), "line 2 of the run\nline 3 of the run\n");
    assert!(!dir.join("fundacad.3.log").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_log_over_the_cap_from_the_last_run_moves_down_at_open() {
    let dir = temp("open");
    fs::create_dir_all(&dir).unwrap();
    fs::write(generation(&dir, 0), "x".repeat(30)).unwrap();
    let mut log = LogFile::open(&dir, 20).unwrap();
    log.write_line("fresh").unwrap();
    assert_eq!(fs::read_to_string(generation(&dir, 0)).unwrap(), "fresh\n");
    assert_eq!(fs::read_to_string(generation(&dir, 1)).unwrap().len(), 30);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_tail_reads_across_generations_from_a_line_start() {
    let dir = temp("tail");
    fs::create_dir_all(&dir).unwrap();
    fs::write(generation(&dir, 1), "old one\nold two\n").unwrap();
    fs::write(generation(&dir, 0), "new one\nnew two\n").unwrap();
    assert_eq!(tail(&dir, 1000).unwrap(), "old one\nold two\nnew one\nnew two\n");
    assert_eq!(tail(&dir, 24).unwrap(), "old two\nnew one\nnew two\n");
    assert_eq!(tail(&dir, 20).unwrap(), "new one\nnew two\n");
    assert_eq!(tail(&dir, 3).unwrap_or_default(), "");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_tail_hides_user_names() {
    let dir = temp("redact");
    fs::create_dir_all(&dir).unwrap();
    fs::write(generation(&dir, 0), "opened C:\\Users\\alice\\part.funda\n").unwrap();
    assert_eq!(tail(&dir, 1000).unwrap(), "opened C:\\Users\\[REDACTED]\\part.funda\n");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_panicking_thread_does_not_wait_on_a_held_lock() {
    let m = std::sync::Mutex::new(0);
    let held = m.lock().unwrap();
    let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        struct Probe<'a>(&'a std::sync::Mutex<i32>);
        impl Drop for Probe<'_> {
            fn drop(&mut self) {
                assert!(guard(self.0).is_none());
            }
        }
        let _p = Probe(&m);
        panic!("probe");
    }));
    assert!(got.is_err());
    drop(held);
    assert!(guard(&m).is_some());
}

#[test]
fn the_log_level_reads_its_names_and_aliases() {
    for l in Level::ALL {
        assert_eq!(Level::parse(l.id()), Some(l));
    }
    assert_eq!(Level::parse(" Verbose "), Some(Level::Verbose));
    assert_eq!(Level::parse("debug"), Some(Level::Verbose));
    assert_eq!(Level::parse("WARN"), Some(Level::Warning));
    assert_eq!(Level::parse("loud"), None);
    assert_eq!(Level::parse(""), None);
}

#[test]
fn the_log_level_is_warning_unless_set_and_the_override_wins() {
    assert_eq!(Level::default(), Level::Warning);
    assert_eq!(Level::chosen(None, None), Level::Warning);
    assert_eq!(Level::chosen(None, Some("loud")), Level::Warning);
    assert_eq!(Level::chosen(None, Some("error")), Level::Error);
    assert_eq!(Level::chosen(Some("verbose"), Some("error")), Level::Verbose);
    assert_eq!(Level::chosen(Some("loud"), Some("info")), Level::Info);
}

#[test]
fn each_level_keeps_what_is_at_least_as_severe() {
    use log::Level as R;
    let app = "fundacad_app::viewport";
    assert!(Level::Error.passes(R::Error, app));
    assert!(!Level::Error.passes(R::Warn, app));
    assert!(Level::Warning.passes(R::Warn, app));
    assert!(!Level::Warning.passes(R::Info, app));
    assert!(Level::Info.passes(R::Info, app));
    assert!(!Level::Info.passes(R::Debug, app));
    assert!(Level::Verbose.passes(R::Debug, app));
    assert!(Level::Verbose.passes(R::Info, "wgpu_core::device"));
    assert!(!Level::Verbose.passes(R::Debug, "wgpu_core::device"));
    assert!(!Level::Verbose.passes(R::Trace, app));
}

#[test]
fn the_file_keeps_info_at_least_whatever_the_console_shows() {
    assert_eq!(Level::Error.file(), Level::Info);
    assert_eq!(Level::Warning.file(), Level::Info);
    assert_eq!(Level::Info.file(), Level::Info);
    assert_eq!(Level::Verbose.file(), Level::Verbose);
    assert!(Level::Warning.file().passes(log::Level::Info, "fundacad_app"));
    assert!(!Level::Warning.passes(log::Level::Info, "fundacad_app"));
}

#[test]
fn an_unreadable_level_is_named_and_a_readable_or_missing_one_is_not() {
    assert_eq!(
        unreadable("FUNDA_LOG", Some("loud")).as_deref(),
        Some("FUNDA_LOG \"loud\" is not a log level, it takes error, warning, info or verbose")
    );
    assert_eq!(unreadable("FUNDA_LOG", Some("Verbose")), None);
    assert_eq!(unreadable("FUNDA_LOG", None), None);
}
