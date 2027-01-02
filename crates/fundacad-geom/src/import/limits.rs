//! What a person may raise or lower. The app passes a changed limit to the engine as an environment variable, read once
//! since a new value comes with a new engine.

#[cfg(not(target_os = "ios"))]
use std::sync::OnceLock;

use super::{mesh, MAX_IMPORT_FILE_BYTES};

pub const TRIANGLES_ENV: &str = "FUNDACAD_IMPORT_TRIANGLES";
pub const FACES_ENV: &str = "FUNDACAD_IMPORT_FACES";
pub const FILE_ENV: &str = "FUNDACAD_IMPORT_MB";

const MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub triangles: u64,
    pub faces: usize,
    /// For a mesh or a drawing. A file of exact shapes may be [`BREP_FACTOR`] times as large.
    pub file_bytes: u64,
}

pub const BREP_FACTOR: u64 = 4;

impl Limits {
    /// From what `var` holds under each name, the default for one that is missing or not a whole number over 0.
    pub fn read(var: impl Fn(&str) -> Option<String>) -> Limits {
        let whole = |name: &str, default: u64| {
            var(name).and_then(|v| v.trim().parse::<u64>().ok()).filter(|n| *n > 0).unwrap_or(default)
        };
        Limits {
            triangles: whole(TRIANGLES_ENV, mesh::MAX_IMPORT_TRIANGLES),
            faces: whole(FACES_ENV, mesh::MAX_IMPORT_TOTAL_FACES as u64) as usize,
            file_bytes: whole(FILE_ENV, MAX_IMPORT_FILE_BYTES / MIB).saturating_mul(MIB),
        }
    }

    pub fn brep_bytes(self) -> u64 {
        self.file_bytes.saturating_mul(BREP_FACTOR)
    }

    /// How many ways the triangles of one mesh may face before it counts as a scan.
    pub fn directions(self) -> usize {
        self.faces / 3
    }
}

// An iOS worker restarts inside the same process, so the first worker's limits cannot be cached here.
#[cfg(target_os = "ios")]
pub fn current() -> Limits {
    Limits::read(|name| std::env::var(name).ok())
}

#[cfg(not(target_os = "ios"))]
pub fn current() -> Limits {
    static LIMITS: OnceLock<Limits> = OnceLock::new();
    *LIMITS.get_or_init(|| Limits::read(|name| std::env::var(name).ok()))
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;
