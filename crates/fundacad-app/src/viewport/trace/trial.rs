//! The software tracer's first run on a build, in a process of its own. Note: Windows' software renderer can crash while
//! it compiles the kernels, which would end the app with every open document.

#[cfg(test)]
#[path = "trial_tests.rs"]
mod tests;

use super::start::Fail;
use std::io::Read;
use std::process::{Command, ExitCode, Stdio};

const FLAG: &str = "--try-cpu-tracer";
const DREW_WRONG: u8 = 3;
const NOT_READY: u8 = 4;

/// The exit code when this process was started for the trial.
pub fn dispatch() -> Option<ExitCode> {
    if std::env::args_os().nth(1)? != FLAG {
        return None;
    }
    // The app holds the other end, so the trial ends with it.
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        std::process::exit(NOT_READY.into());
    });
    Some(match super::worker::try_cpu() {
        Ok(()) => ExitCode::SUCCESS,
        Err(f) => {
            println!("{}", f.text());
            ExitCode::from(if matches!(f, Fail::CpuDrew(_)) { DREW_WRONG } else { NOT_READY })
        }
    })
}

/// Waits for the trial, which can take minutes.
pub(super) fn run() -> Result<(), Fail> {
    let failed = |e: std::io::Error| Fail::WarmUp(format!("the software adapter could not be tried, {e}"));
    let mut cmd = Command::new(std::env::current_exe().map_err(failed)?);
    cmd.arg(FLAG).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(failed)?;
    let held = child.stdin.take();
    let mut said = String::new();
    if let Some(mut out) = child.stdout.take() {
        let _ = out.read_to_string(&mut said);
    }
    let ended = child.wait().map_err(failed)?;
    drop(held);
    verdict(ended.code(), said.trim())
}

fn verdict(code: Option<i32>, said: &str) -> Result<(), Fail> {
    match code {
        Some(0) => Ok(()),
        Some(c) if c == i32::from(DREW_WRONG) => Err(Fail::CpuDrew(said.into())),
        Some(c) if c == i32::from(NOT_READY) => Err(Fail::WarmUp(said.into())),
        c => {
            let c = c.map_or_else(|| "a signal".into(), |c| format!("{c:#x}"));
            Err(Fail::CpuCrashed(format!("the software adapter crashed while it compiled the kernels ({c})")))
        }
    }
}
