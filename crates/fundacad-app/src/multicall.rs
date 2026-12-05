//! A `portable` build is one executable: `--engine --stdio` is the app's engine worker, `--engine --ws` the MCP
//! server's private engine, `--mcp` the MCP server on stdio, anything else the app.

use std::process::ExitCode;

/// The exit code when the first argument picked a role other than the app, None to start the app.
pub fn dispatch() -> Option<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).take(2).collect();
    match args.first().map(String::as_str) {
        Some("--engine") => Some(engine(args.get(1).map(String::as_str))),
        Some("--mcp") => Some(mcp()),
        _ => None,
    }
}

fn engine(transport: Option<&str>) -> ExitCode {
    use fundacad_engine::sandbox;
    use fundacad_geom::jobs::GeomJobs;

    fundacad_engine::set_build(env!("FUNDACAD_BUILD"));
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
    // The server starts its private engine from this executable unless told otherwise.
    if std::env::var_os("FUNDACAD_ENGINE_CMD").is_none() {
        if let Ok(exe) = std::env::current_exe() {
            std::env::set_var("FUNDACAD_ENGINE_CMD", format!("\"{}\" --engine", exe.display()));
        }
    }
    match fundacad_mcp::run_stdio() {
        Ok(()) => ExitCode::SUCCESS,
        Err(()) => ExitCode::FAILURE,
    }
}
