use super::progress::{line, of, Progress};
use super::state::TraceState;

#[test]
fn progress_shows_only_while_samples_or_a_denoise_are_still_to_come() {
    let at = |samples, denoising| Some(Progress { samples, total: 256, denoising, preparing: false });
    assert_eq!(of(TraceState::Trace, 12, false, 256, false, false), at(12, false));
    assert_eq!(of(TraceState::Done, 256, false, 256, true, false), at(256, true));
    assert_eq!(of(TraceState::Trace, 300, false, 256, false, false), at(256, false), "never more than the total");
    assert_eq!(of(TraceState::Done, 256, true, 256, false, false), None, "settled");
    assert_eq!(of(TraceState::Off, 12, false, 256, false, false), None);
    assert_eq!(of(TraceState::Moving, 12, false, 256, false, true), None);
}

#[test]
fn the_status_line_names_the_samples_then_the_denoise() {
    let at = |denoising| Some(Progress { samples: 12, total: 256, denoising, preparing: false });
    assert_eq!(line("60 fps", false, None), "60 fps");
    assert_eq!(line("60 fps", true, None), "60 fps · Preparing Realtime");
    assert_eq!(line("60 fps", false, at(false)), "60 fps · 12 of 256 samples");
    assert_eq!(line("60 fps", true, at(true)), "60 fps · Denoising");
    let preparing = of(TraceState::Trace, 0, false, 256, true, true);
    assert_eq!(line("60 fps", true, preparing), "60 fps · Preparing the renderer");
}
