use std::io::Write;

use fundacad_client::WorkerCommand;

/// The engine to test against. Without one a run on CI fails, and any other says on the terminal what it left out:
/// the test harness swallows what a passing test prints, so the line goes to stderr itself.
pub fn engine(test: &str) -> Option<WorkerCommand> {
    let missing = match WorkerCommand::locate() {
        Ok(cmd) => return Some(cmd),
        Err(e) => e,
    };
    let how = "build it with `cargo build -p fundacad-cli` or name one in FUNDACAD_ENGINE_EXE";
    assert!(std::env::var_os("CI").is_none(), "{test} needs an engine: {missing}, {how}");
    let _ = writeln!(std::io::stderr(), "\nSKIPPED {test}: {missing}, {how}");
    None
}
