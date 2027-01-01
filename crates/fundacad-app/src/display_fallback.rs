//! Linux: a compositor that refuses what the graphics driver sends cuts the Wayland connection, GPUI's event loop then
//! ends without a word. When that happens before the window is up, the app starts over on X11.

#[cfg(test)]
#[path = "display_fallback_tests.rs"]
mod tests;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::App;

/// How long after the first frame a lost display still counts as one that never worked.
const EARLY: Duration = Duration::from_secs(10);

static QUITTING: AtomicBool = AtomicBool::new(false);

/// Ends the app while its window is open, which would else look like a lost display.
pub fn quit(cx: &App) {
    QUITTING.store(true, Ordering::SeqCst);
    cx.quit();
}

#[derive(Debug, PartialEq, Eq)]
enum Next {
    End,
    X11,
    /// The display is lost and there is no X11 to go to.
    Lost,
}

fn next(lost: bool, wayland: bool, drawn: Option<Duration>, x11: bool) -> Next {
    match lost && wayland {
        false => Next::End,
        true if x11 && drawn.is_none_or(|d| d < EARLY) => Next::X11,
        true => Next::Lost,
    }
}

#[derive(Clone, Default)]
pub struct Watch(Rc<Seen>);

#[derive(Default)]
struct Seen {
    wayland: Cell<bool>,
    drawn: Cell<Option<Instant>>,
    lost: Cell<bool>,
    no_window: Cell<bool>,
}

impl Watch {
    pub fn start(&self, cx: &App) {
        self.0.wayland.set(cx.compositor_name() == "Wayland");
        let seen = self.0.clone();
        cx.on_app_quit(move |cx| {
            seen.lost.set(!cx.windows().is_empty() && !QUITTING.load(Ordering::SeqCst));
            std::future::ready(())
        })
        .detach();
    }

    pub fn drawn(&self) {
        self.0.drawn.set(Some(Instant::now()));
    }

    pub fn no_window(&self) {
        self.0.no_window.set(true);
    }

    /// Called after the event loop. Returns only when the app is to end.
    pub fn settle(&self) {
        let no_window = self.0.no_window.get();
        let x11 = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
        let drawn = self.0.drawn.get().map(|at| at.elapsed());
        match next(self.0.lost.get() || no_window, self.0.wayland.get(), drawn, x11) {
            Next::End => {}
            Next::X11 => {
                log::warn!("Wayland closed the connection before the window was up, FundaCAD starts again on X11");
                crate::safe_mode::call_off();
                restart();
            }
            Next::Lost if no_window => {}
            Next::Lost if x11 => log::error!("the connection to the Wayland display was lost, FundaCAD ends"),
            Next::Lost => log::error!(
                "the connection to the Wayland display was lost and there is no X11 display to use instead, FundaCAD ends"
            ),
        }
    }
}

#[cfg(target_os = "linux")]
fn restart() {
    use std::os::unix::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else { return };
    let error = std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .exec();
    log::error!("FundaCAD could not start again on X11: {error}");
}

#[cfg(not(target_os = "linux"))]
fn restart() {}
