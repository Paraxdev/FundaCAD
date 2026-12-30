//! The lighter view on a slow machine: chosen by itself on a computer known to be slow, offered where the view turns
//! out slow. A rendering mode the user picked always wins.

use gpui::App;

use super::render_mode::{self, RenderMode};
use crate::i18n;
use crate::overlay::Toast;
use crate::settings;

#[cfg(test)]
#[path = "lighter_tests.rs"]
mod tests;

const SAID_KEY: &str = "lighterViewSaid";
const NEVER_KEY: &str = "lighterViewNever";
/// Below this the pictures of a full view push the document out of memory, FundaCAD 1's detectLowPower.
const LITTLE_MEMORY: u64 = 5 << 29;

/// Why a computer starts in the lighter view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slow {
    Software,
    Memory,
}

pub fn slow(software: bool, memory: Option<u64>) -> Option<Slow> {
    match software {
        true => Some(Slow::Software),
        false => memory.is_some_and(|m| m <= LITTLE_MEMORY).then_some(Slow::Memory),
    }
}

/// Before the first frame: a slow computer starts in Performance mode unless the user picked a mode, and is told once.
pub fn at_start(cx: &mut App) {
    let Some(context) = gpui_wgpu::shared_context() else { return };
    let software = context.adapter.get_info().device_type == gpui_wgpu::wgpu::DeviceType::Cpu;
    start(slow(software, memory()), cx);
}

fn start(why: Option<Slow>, cx: &mut App) {
    render_mode::note_slow(why.is_some());
    let Some(why) = why.filter(|_| !render_mode::chosen()) else { return };
    if settings::read::<bool>(SAID_KEY).unwrap_or(false) {
        return;
    }
    settings::write(SAID_KEY, &true);
    let text = i18n::t(match why {
        Slow::Software => "viewControls.perf.startSoftware",
        Slow::Memory => "viewControls.perf.startMemory",
    });
    cx.defer(move |cx| crate::overlay::toast(cx, Toast::info(text).lasting(std::time::Duration::from_secs(12))));
}

/// The next lighter mode, None where there is none.
fn lighter(mode: RenderMode) -> Option<(RenderMode, &'static str, &'static str)> {
    match mode {
        RenderMode::Normal => {
            Some((RenderMode::Performance, "viewControls.perf.usePerformance", "viewControls.perf.performanceOn"))
        }
        RenderMode::Performance => {
            Some((RenderMode::Potato, "viewControls.perf.usePotato", "viewControls.perf.potatoOn"))
        }
        RenderMode::Potato => None,
    }
}

/// Offers the next lighter mode with one click, for a view that stays slow in `mode`.
pub fn offer(mode: RenderMode, cx: &mut App) {
    let Some((to, label, on)) = lighter(mode) else { return };
    if settings::read::<bool>(NEVER_KEY).unwrap_or(false) {
        return;
    }
    let toast = Toast::warning(i18n::t("viewControls.perf.slow"))
        .with_action("settings", i18n::t(label), move |_, cx| {
            render_mode::set(to, cx);
            crate::overlay::toast(cx, Toast::info(i18n::t(on)));
        })
        .or_never(|_| settings::write(NEVER_KEY, &true));
    cx.defer(move |cx| crate::overlay::toast(cx, toast));
}

/// The computer's memory in bytes, None where it cannot be told.
fn memory() -> Option<u64> {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: `m` is a live MEMORYSTATUSEX whose length is set, as the call asks for.
        unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
        Some(m.ullTotalPhys)
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let info = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kb = info.lines().find_map(|l| l.strip_prefix("MemTotal:"))?.trim().strip_suffix("kB")?.trim();
        Some(kb.parse::<u64>().ok()? * 1024)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
    None
}
