use super::*;
use std::time::Instant;

#[test]
fn the_live_engine_serves_while_held_and_ends_with_the_pipe() {
    let Ok(mut engine) = WorkerCommand::locate() else {
        eprintln!("no engine, set FUNDACAD_ENGINE_EXE");
        return;
    };
    engine.args.clear();
    let dir = std::env::temp_dir().join(format!("fundacad-live-host-{}", std::process::id()));
    let file = dir.join("session.json");
    let mut host = Host::start(engine, file.clone(), Arc::default(), &Mutex::new(3), 3).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert!(file.is_file() && !host.exited(), "the engine left while the app held it");

    host.child.stdin.take();
    let end = Instant::now() + Duration::from_secs(20);
    while !host.exited() {
        assert!(Instant::now() < end, "the engine outlived the pipe the app held");
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(host);
    assert!(!file.exists());
    let _ = std::fs::remove_dir_all(dir);
}
