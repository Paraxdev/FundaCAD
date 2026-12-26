//! An engine owner for `tests/lifetime.rs` to kill. `link` owns its engine as the MCP server does, `busy` the same
//! with a job running on it, `unowned` starts one the way a hand does, which must outlive the kill.

use std::io::Write;
use std::sync::Arc;

use fundacad_mcp::link::{engine_command, EngineLink};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let pid = if mode == "unowned" {
        let argv = engine_command();
        let mut cmd = std::process::Command::new(&argv[0]);
        cmd.args(&argv[1..])
            .arg("--ws")
            .env("FUNDACAD_ENGINE_PORT", "0")
            .env("FUNDACAD_ENGINE_TOKEN", "lifetime-control")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        cmd.spawn().expect("the engine binary is built").id()
    } else {
        let link = Arc::new(EngineLink::private());
        // A real request, since an engine that has not finished starting is not what leaks.
        link.call("ping", serde_json::json!({})).await.expect("the engine answers");
        let pid = link.engine_pid().await.expect("it spawned one");
        if mode == "busy" {
            let working = link.clone();
            let job = tokio::spawn(async move {
                let empty = serde_json::json!({"version": 9, "parameters": {}, "features": []});
                working.call("rebuild", serde_json::json!({"document": empty, "revision": 1, "tolerance": 0.1})).await
            });
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            assert!(!job.is_finished(), "the job is not being held, set FUNDACAD_TEST_HOLD");
        }
        // Leaked on purpose: dropping the link would kill the engine tidily.
        std::mem::forget(link);
        pid
    };
    println!("PID {pid}");
    let _ = std::io::stdout().flush();
    std::thread::sleep(std::time::Duration::from_secs(600));
}
