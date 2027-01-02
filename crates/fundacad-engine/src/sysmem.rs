//! Available physical memory. Every probe answers None rather than guessing: refusing an import on a failed probe is
//! worse than the out of memory kill the refusal is meant to prevent.

#[cfg(not(target_os = "ios"))]
use sysinfo::{MemoryRefreshKind, RefreshKind, System};

/// What the app may still take before the system ends it, in bytes. The simulator does not limit an app and says 0.
#[cfg(target_os = "ios")]
pub fn available_bytes() -> Option<u64> {
    unsafe extern "C" {
        fn os_proc_available_memory() -> usize;
    }
    // SAFETY: takes nothing and only reads a count, on every iOS since 13.
    Some(unsafe { os_proc_available_memory() } as u64).filter(|&left| left > 0)
}

/// Memory that can plausibly be allocated now, in bytes: MemAvailable on Linux (MemFree leaves out reclaimable page
/// cache), free plus reclaimable pages on macOS, `ullAvailPhys` on Windows.
#[cfg(not(target_os = "ios"))]
pub fn available_bytes() -> Option<u64> {
    let sys = System::new_with_specifics(RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()));
    if sys.total_memory() == 0 {
        return None;
    }
    // sysinfo takes a Mac's compressed pages off what is available, which arrives at 0 on a busy one.
    if cfg!(target_os = "macos") {
        return Some(sys.total_memory().saturating_sub(sys.used_memory()));
    }
    Some(sys.available_memory())
}

/// A human size for an error message, "1.8 GiB", `sysmem.describe`.
pub fn describe(nbytes: u64) -> String {
    fundacad_protocol::frame::describe_size(usize::try_from(nbytes).unwrap_or(usize::MAX))
}

/// `mesh_import.IMPORT_RSS_PER_FILE_BYTE`: peak resident bytes per file byte
/// while a large import is read and canonicalised.
pub const IMPORT_RSS_PER_FILE_BYTE: u64 = 10;
const MEMORY_HEADROOM: f64 = 1.25;

/// `mesh_import._refuse_if_memory_is_short`: the refusal for an import that
/// plainly will not fit, before the kernel starts on it. `available` None means
/// probe now.
pub fn refuse_if_memory_is_short(size: u64, available: Option<u64>) -> Result<(), String> {
    if size == 0 {
        return Ok(());
    }
    let Some(available) = available.or_else(available_bytes) else {
        return Ok(());
    };
    let need = size.saturating_mul(IMPORT_RSS_PER_FILE_BYTE);
    if need as f64 * MEMORY_HEADROOM <= available as f64 {
        return Ok(());
    }
    Err(format!(
        "not enough memory to import this file, it needs about {} and only {} is free. \
         Close some applications and try again, or import a smaller file.",
        describe(need),
        describe(available)
    ))
}
