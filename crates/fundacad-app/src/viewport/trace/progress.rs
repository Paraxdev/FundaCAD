//! How far the path traced view is, for the status line.

use super::state::TraceState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub samples: u32,
    pub total: u32,
    pub denoising: bool,
    /// The kernel the scene's materials need is being built.
    pub preparing: bool,
}

/// None while nothing traces, and once the picture is as good as it gets.
pub fn of(
    state: TraceState,
    samples: u32,
    settled: bool,
    total: u32,
    denoising: bool,
    preparing: bool,
) -> Option<Progress> {
    let on = matches!(state, TraceState::Trace | TraceState::Done) && !settled;
    on.then_some(Progress { samples: samples.min(total), total, denoising, preparing })
}

/// The frame rate with the progress behind it, or that Realtime is still `preparing`.
pub fn line(rate: &str, preparing: bool, p: Option<Progress>) -> String {
    let Some(p) = p else {
        return match preparing {
            true => format!("{rate} · {}", crate::i18n::t("viewport.status.preparingRealtime")),
            false => rate.to_string(),
        };
    };
    let at = if p.preparing {
        crate::i18n::t("render.progress.preparing")
    } else if p.denoising {
        crate::i18n::t("render.progress.denoising")
    } else {
        crate::i18n::tr!("render.progress.samples", done = p.samples, total = p.total)
    };
    format!("{rate} · {at}")
}
