//! Open in OrcaSlicer, slicer.ts and the native plugin_launch of FundaCAD 1: `slicer.json` in the plugin's folder can
//! name the program, else the usual install places are tried, and the first that exists is started on the model with
//! no shell between, each argument passed as one.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

#[cfg(test)]
#[path = "slicer_tests.rs"]
mod tests;

pub const SETTINGS: &str = "slicer.json";

/// Where programs usually live on this machine, as plugin_system_dirs reported them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemDirs {
    pub os: &'static str,
    pub home: Option<PathBuf>,
    /// Per-user installs: %LOCALAPPDATA%, and the settings folder elsewhere.
    pub local_data: Option<PathBuf>,
    /// System-wide install roots, most likely first.
    pub programs: Vec<PathBuf>,
}

impl SystemDirs {
    pub fn here() -> SystemDirs {
        let os = std::env::consts::OS;
        let programs = match os {
            "windows" => ["ProgramFiles", "ProgramFiles(x86)"]
                .iter()
                .filter_map(|k| std::env::var_os(k).map(PathBuf::from))
                .collect(),
            "macos" => vec!["/Applications".into()],
            _ => vec!["/usr/bin".into(), "/usr/local/bin".into()],
        };
        SystemDirs { os, home: dirs::home_dir(), local_data: dirs::data_local_dir(), programs }
    }
}

fn join(base: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(base.to_path_buf(), |p, part| p.join(part))
}

/// Where OrcaSlicer usually installs, most likely first.
pub fn candidates(dirs: &SystemDirs) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let add = |out: &mut Vec<PathBuf>, base: Option<&PathBuf>, rel: &str| out.extend(base.map(|b| join(b, rel)));
    match dirs.os {
        "windows" => {
            add(&mut out, dirs.programs.first(), "OrcaSlicer/orca-slicer.exe");
            add(&mut out, dirs.local_data.as_ref(), "Programs/OrcaSlicer/orca-slicer.exe");
            add(&mut out, dirs.programs.get(1), "OrcaSlicer/orca-slicer.exe");
        }
        "macos" => {
            out.push("/Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer".into());
            add(&mut out, dirs.home.as_ref(), "Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer");
        }
        _ => {
            add(&mut out, dirs.home.as_ref(), "Applications/OrcaSlicer_V2.4.0-alpha.AppImage");
            add(&mut out, dirs.home.as_ref(), "Applications/OrcaSlicer.AppImage");
            out.extend(
                [
                    "/usr/bin/orca-slicer",
                    "/usr/local/bin/orca-slicer",
                    "/var/lib/flatpak/exports/bin/io.github.softfever.OrcaSlicer",
                ]
                .map(PathBuf::from),
            );
        }
    }
    out
}

/// The program `slicer.json` names, FundaCAD 1's `{ slicer_path, orca_datadir }`.
pub fn stored_program(text: Option<&str>) -> Option<PathBuf> {
    let v: Value = serde_json::from_str(text?).ok()?;
    v.get("slicer_path").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// The programs to try: the stored one alone, else the install places.
pub fn programs(plugin_dir: Option<&Path>, dirs: &SystemDirs) -> Vec<PathBuf> {
    let text = plugin_dir.and_then(|d| std::fs::read_to_string(d.join(SETTINGS)).ok());
    match stored_program(text.as_deref()) {
        Some(p) => vec![p],
        None => candidates(dirs),
    }
}

/// The first candidate that is an absolute path to an existing file.
pub fn first_program(candidates: &[PathBuf]) -> Option<&PathBuf> {
    candidates.iter().find(|p| p.is_absolute() && p.is_file())
}

/// A file name for the model the slicer opens, its stem cut to safe characters.
pub fn staging_name(stem: &str, ext: &str) -> String {
    let safe: String = stem
        .chars()
        .take(80)
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    format!("{}.{ext}", if safe.is_empty() { "part" } else { &safe })
}

pub fn command(program: &Path, model: &Path) -> Command {
    let mut c = Command::new(program);
    c.arg(model);
    c
}

/// Starts the first program that exists on `model` and says which, or why none started.
pub fn launch(programs: &[PathBuf], model: &Path) -> Result<PathBuf, String> {
    let Some(bin) = first_program(programs) else {
        return Err(match programs.first() {
            Some(p) => format!("no program found at {}", p.display()),
            None => "no program was named".into(),
        });
    };
    command(bin, model).spawn().map_err(|e| format!("failed to start {}: {e}", bin.display()))?;
    Ok(bin.clone())
}
