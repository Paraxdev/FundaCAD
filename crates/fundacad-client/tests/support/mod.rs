use std::io::Write;
use std::path::PathBuf;

use fundacad_client::WorkerCommand;

/// The engine to test against. Without one a run on CI fails, and any other says on the terminal what it left out:
/// the test harness swallows what a passing test prints, so the line goes to stderr itself.
pub fn engine(test: &str) -> Option<WorkerCommand> {
    let missing = match WorkerCommand::locate() {
        Ok(cmd) => return Some(cmd),
        Err(e) => e,
    };
    if let Some(exe) = in_target() {
        return Some(WorkerCommand::new(exe));
    }
    let how = "build it with `cargo build -p fundacad-cli` or name one in FUNDACAD_ENGINE_EXE";
    assert!(std::env::var_os("CI").is_none(), "{test} needs an engine: {missing}, {how}");
    let _ = writeln!(std::io::stderr(), "\nSKIPPED {test}: {missing}, {how}");
    None
}

/// Newer cargo runs a test from `target/debug/build/<crate>/<hash>/out`, well below the engine in `target/debug`.
fn in_target() -> Option<PathBuf> {
    let name = format!("fundacad-engine{}", std::env::consts::EXE_SUFFIX);
    let here = std::env::current_exe().ok()?;
    here.ancestors().skip(1).take(6).map(|d| d.join(&name)).find(|p| p.is_file())
}
