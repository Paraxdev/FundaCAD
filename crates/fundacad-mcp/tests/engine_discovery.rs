//! Where the server looks for the engine: from a checkout, the binary this workspace built; installed as a
//! plugin, the path the app sets. An override ignored, or trusted unchecked, fails naming a path nobody set.

use std::path::{Path, PathBuf};

use fundacad_mcp::link::{engine_command, is_rust_engine_app, split_command, target_dir_engine};

const VARS: &[&str] = &["FUNDACAD_ENGINE_CMD"];

/// One test for all three cases, since the environment is the process's and parallel tests would read
/// each other's setting.
fn with_override<T>(value: Option<&str>, body: impl FnOnce() -> T) -> T {
    let saved: Vec<(&str, Option<String>)> = VARS.iter().map(|k| (*k, std::env::var(k).ok())).collect();
    for k in VARS {
        std::env::remove_var(k);
    }
    if let Some(v) = value {
        std::env::set_var("FUNDACAD_ENGINE_CMD", v);
    }
    let out = body();
    for (k, v) in saved {
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
    out
}

/// Worked out from where cargo put the server binary, not the code under test, since an expectation that
/// searched the same way would agree with a broken search.
fn built_engine() -> PathBuf {
    let profile = Path::new(env!("CARGO_BIN_EXE_fundacad-mcp")).parent().expect("target/<profile>");
    profile.join(if cfg!(windows) { "fundacad-engine.exe" } else { "fundacad-engine" })
}

#[test]
fn the_engine_is_found_the_three_ways_that_matter() {
    // The control for everything below: with nothing set, the answer is the
    // engine this workspace built, and it is really there.
    let found = with_override(None, engine_command);
    let engine = built_engine();
    assert!(engine.is_file(), "build the engine first: {}", engine.display());
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(same_file(Path::new(&found[0]), &engine), "{found:?} is not {}", engine.display());

    // An installed plugin is told where the engine is, and a command line with
    // arguments in it survives.
    let told = with_override(Some(&engine.to_string_lossy()), engine_command);
    assert!(same_file(Path::new(&told[0]), &engine), "{told:?}");

    // An override naming nothing is not believed, or a wrong setting becomes an error about a file nobody named.
    let missing = std::env::temp_dir().join("fundacad-no-such-engine.exe");
    assert!(!missing.exists());
    let fallen_back = with_override(Some(&missing.to_string_lossy()), engine_command);
    assert!(same_file(Path::new(&fallen_back[0]), &engine), "{fallen_back:?}");
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

#[test]
fn a_command_line_splits_the_way_a_shell_would() {
    // FUNDACAD_ENGINE_CMD is what the protocol suites drive both engines with,
    // and a path with a space in it is the ordinary case on Windows.
    assert_eq!(split_command("one two three"), ["one", "two", "three"]);
    assert_eq!(
        split_command("\"C:/Program Files/fundacad-engine.exe\" --flag"),
        ["C:/Program Files/fundacad-engine.exe", "--flag"]
    );
    assert_eq!(split_command("  spaced   out  "), ["spaced", "out"]);
    assert!(split_command("   ").is_empty());
}

#[test]
fn only_an_app_built_with_the_rust_engine_is_started_as_one() {
    // A Python engine build ignores `--engine` and opens a window, which is
    // not an engine however long the MCP server waits for LISTENING.
    let dir = tempfile::tempdir().unwrap();
    let rust = dir.path().join("rust.exe");
    let python = dir.path().join("python.exe");
    std::fs::write(&rust, b"MZ...\0engine_attach\0engine_send\0").unwrap();
    std::fs::write(&python, b"MZ...\0sidecar_token\0").unwrap();
    assert!(is_rust_engine_app(&rust));
    assert!(!is_rust_engine_app(&python));
    assert!(!is_rust_engine_app(&dir.path().join("absent.exe")));
}

#[test]
fn only_a_dev_build_takes_an_engine_from_a_target_dir_above_it() {
    let root = tempfile::tempdir().expect("temp dir");
    let built = root.path().join("target").join("release").join(if cfg!(windows) {
        "fundacad-engine.exe"
    } else {
        "fundacad-engine"
    });
    std::fs::create_dir_all(built.parent().unwrap()).unwrap();
    std::fs::write(&built, b"").unwrap();
    let start = root.path().join("bin").join("fundacad");
    std::fs::create_dir_all(&start).unwrap();

    assert_eq!(target_dir_engine(&start, true).as_deref(), Some(built.as_path()));
    assert_eq!(target_dir_engine(&start, false), None);
}

#[test]
fn a_dev_build_finds_the_engine_in_a_custom_cargo_target_directory() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("build").join("debug");
    let deps = profile.join("deps");
    std::fs::create_dir_all(&deps).unwrap();
    let engine = profile.join(built_engine().file_name().unwrap());
    std::fs::write(&engine, b"").unwrap();
    assert_eq!(target_dir_engine(&deps, true), Some(engine));
    assert_eq!(target_dir_engine(&deps, false), None);
}
