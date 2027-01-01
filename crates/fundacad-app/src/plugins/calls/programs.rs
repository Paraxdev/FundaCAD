//! The programs a package may ask to start: the slicers found on this computer and those the person picked, each only
//! as a native executable started directly, with its arguments passed one by one.

#[cfg(test)]
#[path = "programs_tests.rs"]
pub mod tests;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use crate::plugins::ledger::{Ledger, Word, PROGRAM};
use crate::plugins::printing::slicer;

pub const MAX_ARGS: usize = 32;
pub const MAX_ARG: usize = 4096;
/// Programs of one plugin open at once.
const MAX_OPEN: usize = 8;

/// Programs that run whatever they are handed, so agreeing to one would be agreeing to all.
const RUNNERS: [&str; 45] = [
    "bash",
    "busybox",
    "bun",
    "cmd",
    "conhost",
    "cscript",
    "csh",
    "dash",
    "deno",
    "doas",
    "env",
    "fish",
    "java",
    "javaw",
    "ksh",
    "lua",
    "mshta",
    "msiexec",
    "node",
    "nohup",
    "nu",
    "osascript",
    "perl",
    "php",
    "pkexec",
    "powershell",
    "pwsh",
    "py",
    "python",
    "pythonw",
    "regsvr32",
    "ruby",
    "runas",
    "rundll32",
    "sh",
    "ssh",
    "su",
    "sudo",
    "tcsh",
    "wscript",
    "wsl",
    "wt",
    "xargs",
    "xdg-open",
    "zsh",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Text(String),
    /// A file a doc-export wrote, by its name.
    File(String),
}

/// How the plugin names a program, which tells it nothing of where the program is.
pub fn id_of(path: &Path) -> String {
    Sha256::digest(path.to_string_lossy().as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

fn slicer(path: &Path) -> bool {
    path.ancestors().take(5).filter_map(Path::file_name).any(|n| slicer::Kind::named(&n.to_string_lossy()).is_some())
}

/// Orca alone reads the print settings FundaCAD puts into a project.
pub fn takes_settings(path: &Path) -> bool {
    slicer(path) && slicer::Install::at(path.to_path_buf()).kind.takes_orca_presets()
}

pub fn label(path: &Path) -> String {
    match slicer(path) {
        true => slicer::Install::at(path.to_path_buf()).label,
        false => path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

fn runner(path: &Path) -> bool {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    RUNNERS.contains(&stem.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-')))
}

/// Why `path` is not started, whoever agreed to it.
pub fn check(path: &Path) -> Result<(), String> {
    if slicer::first_program(std::slice::from_ref(&path.to_path_buf())).is_none() {
        return Err(crate::i18n::tr!("plugins.program.notOne", program = path.display().to_string()));
    }
    let real = path.canonicalize().map_err(|e| e.to_string())?;
    let system = std::env::var_os("SystemRoot").and_then(|r| PathBuf::from(r).canonicalize().ok());
    if runner(path) || runner(&real) || system.is_some_and(|s| real.starts_with(s)) {
        return Err(crate::i18n::tr!("plugins.program.runner", program = label(path)));
    }
    Ok(())
}

pub fn entry(ledger: &Ledger, path: &Path) -> Value {
    let allowed = match ledger.word(PROGRAM, &path.to_string_lossy()) {
        Word::Yes => Value::Bool(true),
        Word::No => Value::Bool(false),
        Word::Ask => Value::Null,
    };
    let kind = if slicer(path) { "slicer" } else { "program" };
    json!({"id": id_of(path), "label": label(path), "kind": kind, "allowed": allowed})
}

/// The programs found and those the person answered for, as program-list tells them, and noted under their ids.
pub fn list(ledger: &mut Ledger, found: Vec<PathBuf>) -> Value {
    let mut all = found;
    for (item, _) in ledger.items(PROGRAM) {
        let path = PathBuf::from(item);
        if !all.contains(&path) && path.is_file() {
            all.push(path);
        }
    }
    all.retain(|p| check(p).is_ok());
    ledger.programs.extend(all.iter().map(|p| (id_of(p), p.clone())));
    all.iter().map(|p| entry(ledger, p)).collect()
}

pub fn slicers() -> Vec<PathBuf> {
    // A test run must never start the slicer of whoever sits at this computer.
    if cfg!(test) {
        return Vec::new();
    }
    slicer::detect(&slicer::SystemDirs::here(), &slicer::Disk).into_iter().map(|i| i.path).collect()
}

/// One already open on the same arguments is brought forward with `once`. Whether it was started or brought forward.
pub fn start(
    path: &Path,
    args: &[String],
    once: bool,
    open: &mut slicer::Sessions<Child>,
) -> Result<(bool, bool), String> {
    check(path)?;
    if cfg!(target_os = "ios") {
        return Err(crate::i18n::t("plugins.program.notHere"));
    }
    let key = PathBuf::from(args.join("\u{1f}"));
    if let slicer::Next::Focus(pid) = open.next(&key, path) {
        if once {
            return Ok((false, slicer::focus(pid, path)));
        }
    }
    if open.count() >= MAX_OPEN {
        return Err(crate::i18n::tr!("plugins.program.tooMany", n = MAX_OPEN));
    }
    let mut c = Command::new(path);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = path.parent() {
        c.current_dir(dir);
    }
    let child = c.spawn().map_err(|e| e.to_string())?;
    open.started(key, path.to_path_buf(), child);
    Ok((true, false))
}
