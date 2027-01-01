//! Whether this machine can path trace, which greys the mode with FundaCAD 1's reasons, and the guard that opens
//! the next start in Realtime when the app died while the tracer was starting.

use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Avail {
    Probing,
    /// Only the software adapter was found, and it compiles its kernels, a minute or two on each start.
    Preparing,
    /// The graphics driver has not made a device yet, which is taken once it does.
    Late,
    /// As Preparing, beside a graphics card that is Late.
    StandIn,
    Ready,
    /// `class` is noadapter, cpu, limits, selfcheck, cpucheck or warmup, None for a device that failed.
    Refused {
        class: Option<&'static str>,
        storage: Option<u32>,
        text: String,
    },
    /// A second GPU fault this session.
    Fault,
}

impl Avail {
    /// While the tracer is still making or preparing its device.
    pub fn starting(&self) -> bool {
        matches!(self, Avail::Probing | Avail::Preparing | Avail::Late | Avail::StandIn)
    }

    /// Whether a new start may go better: not for a graphics card that lacks something or draws wrong.
    pub fn can_retry(&self) -> bool {
        matches!(self, Avail::Fault | Avail::Refused { class: None | Some("warmup"), .. })
    }

    /// Refused for good, a new start would end the same.
    pub fn is_final(&self) -> bool {
        matches!(self, Avail::Refused { .. }) && !self.can_retry()
    }
}

static AVAIL: Mutex<Avail> = Mutex::new(Avail::Probing);
/// The adapter the probe settled on, as the tracer labels it.
static ADAPTER: Mutex<Option<String>> = Mutex::new(None);

pub fn adapter() -> Option<String> {
    ADAPTER.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

pub(super) fn set_adapter(label: String) {
    *ADAPTER.lock().unwrap_or_else(|p| p.into_inner()) = Some(label);
}

pub fn get() -> Avail {
    AVAIL.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

pub(crate) fn set(a: Avail) {
    *AVAIL.lock().unwrap_or_else(|p| p.into_inner()) = a;
}

/// Takes a refusal that can be tried again back to probing, true for the one caller that then starts the tracer.
pub(super) fn claim_retry() -> bool {
    let mut a = AVAIL.lock().unwrap_or_else(|p| p.into_inner());
    let can = a.can_retry();
    if can {
        *a = Avail::Probing;
    }
    can
}

pub(super) fn fault(count: u32) {
    if count >= 2 {
        set(Avail::Fault);
    }
}

/// The i18n key and its `n` for why Path traced is greyed, None when it can be chosen.
pub fn block_of(a: &Avail) -> Option<(&'static str, Option<u32>)> {
    match a {
        Avail::Ready => None,
        Avail::Probing => Some(("viewMode.blocked.probing", None)),
        Avail::Preparing => Some(("viewMode.blocked.preparing", None)),
        Avail::Late => Some(("viewMode.blocked.late", None)),
        Avail::StandIn => Some(("viewMode.blocked.standIn", None)),
        Avail::Fault => Some(("viewMode.blocked.fault", None)),
        Avail::Refused { class, storage, .. } => Some(match *class {
            Some("noadapter") => ("viewMode.blocked.noAdapter", None),
            Some("cpu") => ("viewMode.blocked.cpu", None),
            Some("limits") => ("viewMode.blocked.limits", Some(storage.unwrap_or(0))),
            Some("selfcheck") => ("viewMode.blocked.selfCheck", None),
            Some("cpucheck") => ("viewMode.blocked.cpuCheck", None),
            Some("warmup") => ("viewMode.blocked.warmUp", None),
            _ => ("viewMode.blocked.noGpu", None),
        }),
    }
}

pub fn block_text() -> Option<String> {
    let (key, n) = block_of(&get())?;
    Some(match n {
        Some(n) => crate::i18n::t_with(key, &[("n", (n as f64).into())]),
        None => crate::i18n::t(key),
    })
}

fn guard_path() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join("trace-starting"))
}

/// Set before the tracer starts tracing, cleared at its first sample.
pub fn arm() {
    if let Some(p) = guard_path() {
        let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
        // Note: a GPU hang can take the whole OS down, so the guard is flushed before the tracer starts.
        if let Ok(mut f) = std::fs::File::create(&p) {
            use std::io::Write;
            let _ = f.write_all(b"1").and_then(|_| f.sync_all());
        }
    }
}

pub fn disarm() {
    if let Some(p) = guard_path().filter(|p| p.exists()) {
        let _ = std::fs::remove_file(p);
    }
}

/// True once when the last run died with the guard set, which it clears.
pub fn died_starting() -> bool {
    let had = guard_path().is_some_and(|p| p.exists());
    disarm();
    had
}

static BOOT_FALLBACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn note_boot_fallback() {
    BOOT_FALLBACK.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// True once after the start fell back to Realtime, for its notice.
pub fn take_boot_fallback() -> bool {
    BOOT_FALLBACK.swap(false, std::sync::atomic::Ordering::Relaxed)
}

static NOTICES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A message for a toast, after FundaCAD 1's onTraceFault and onRefuse.
pub(super) fn notice(text: String) {
    NOTICES.lock().unwrap_or_else(|p| p.into_inner()).push(text);
}

pub fn take_notices() -> Vec<String> {
    std::mem::take(&mut *NOTICES.lock().unwrap_or_else(|p| p.into_inner()))
}
