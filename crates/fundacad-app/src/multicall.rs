//! A `portable` build is one executable: `--engine --stdio` is the app's engine worker, `--engine --ws` the MCP
//! server's private engine, `--mcp` the MCP server on stdio, anything else the app.

use std::ffi::{OsStr, OsString};
use std::process::ExitCode;

/// The exit code when the first argument picked a role other than the app, None to start the app.
pub fn dispatch() -> Option<ExitCode> {
    let args: Vec<OsString> = std::env::args_os().skip(1).take(2).collect();
    let arg = |i: usize| args.get(i).map(OsString::as_os_str);
    if arg(0) == Some(OsStr::new("--engine")) {
        Some(engine(arg(1).map(|a| a.to_string_lossy())))
    } else if arg(0) == Some(OsStr::new("--mcp")) {
        Some(mcp())
    } else {
        None
    }
}

fn engine(transport: Option<std::borrow::Cow<str>>) -> ExitCode {
    use fundacad_engine::sandbox;
    use fundacad_geom::jobs::GeomJobs;

    fundacad_engine::set_build(env!("FUNDACAD_BUILD"));
    let transport = transport.as_deref();
    let entered = match transport {
        Some("--stdio") => sandbox::enter(sandbox::Policy::Tool, &fundacad_geom::engine_writes()),
        _ => sandbox::Outcome::NotAsked,
    };
    fundacad_geom::plugins::load();
    match transport {
        Some("--stdio") => fundacad_engine::stdio::serve(GeomJobs, |_| sandbox::close_network(&entered)),
        // The MCP server appends `--ws` to `<this exe> --engine`.
        Some("--ws") | None => fundacad_engine::ws::run(GeomJobs),
        Some(other) => {
            eprintln!("--engine takes --stdio or --ws, not {other}");
            ExitCode::from(2)
        }
    }
}

fn mcp() -> ExitCode {
    // The server starts its private engine from this executable unless told otherwise. Left unset while a shadow copy
    // is still to be made, so the copy points the engine at itself and the original exe stays unlocked.
    if std::env::var_os("FUNDACAD_ENGINE_CMD").is_none() && !fundacad_mcp::shadow::enabled() {
        if let Ok(exe) = std::env::current_exe() {
            std::env::set_var("FUNDACAD_ENGINE_CMD", format!("\"{}\" --engine", exe.display()));
        }
    }
    // Handed on in the environment, as the server may run from a shadow copy with no `portable` file beside it.
    if let (Some(_), Some(dir)) = (crate::settings::portable_root(), crate::settings::config_dir()) {
        std::env::set_var(crate::settings::DIR_ENV, dir);
    }
    match fundacad_mcp::run_stdio() {
        Ok(()) => ExitCode::SUCCESS,
        Err(()) => ExitCode::FAILURE,
    }
}
