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
    assert!(file.is_file() && host.exited().is_none(), "the engine left while the app held it");

    host.child.stdin.take();
    let end = Instant::now() + Duration::from_secs(20);
    while host.exited().is_none() {
        assert!(Instant::now() < end, "the engine outlived the pipe the app held");
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(host);
    assert!(!file.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_live_engine_that_stalls_ends_itself_and_says_why() {
    let Ok(mut engine) = WorkerCommand::locate() else {
        eprintln!("no engine, set FUNDACAD_ENGINE_EXE");
        return;
    };
    engine.args.clear();
    for (k, v) in [("FUNDACAD_ENGINE_TEST_OPS", "1"), ("FUNDACAD_STALL_TIMEOUT", "2")] {
        engine.env.push((k.into(), v.into()));
    }
    let dir = std::env::temp_dir().join(format!("fundacad-live-stall-{}", std::process::id()));
    let file = dir.join("session.json");
    let mut host = Host::start(engine, file.clone(), Arc::default(), &Mutex::new(3), 3).unwrap();
    let session: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let port = session["port"].as_u64().unwrap() as u16;
    let mut guest = connect(port, session["token"].as_str().unwrap()).unwrap();
    let deaf = json!({"id": HOST_ID, "op": "testSleep", "seconds": 60, "deaf": true});
    let answer = call(&mut guest, &deaf.to_string());
    assert!(answer.is_some_and(|a| a["ok"] == json!(false)), "the stalled job was not answered");

    let end = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = host.exited() {
            break status;
        }
        assert!(Instant::now() < end, "the engine kept its stuck kernel call");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(status.code(), Some(fundacad_engine::EXIT_BREACH));
    drop(host);
    let _ = std::fs::remove_dir_all(dir);
}
