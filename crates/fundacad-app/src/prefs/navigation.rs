//! FundaCAD 1's navigation preferences (ui/interactionPrefs.ts), one object under its key. FundaCAD 2 honours the
//! camera smoothing, the orbit pivot, what a scroll does and release inertia.

use gpui::{App, Global};
use serde_json::{Map, Value};

use crate::settings;
pub use crate::viewport::navigate::PivotPref;
use crate::viewport::{inertia, motion};

#[cfg(test)]
#[path = "navigation_tests.rs"]
mod tests;

const KEY: &str = "navigation";
const SMOOTHING_KEY: &str = "cameraSmoothing";
/// Not FundaCAD 1's orbit only `inertia`, which it stored off, so the new default reaches everyone.
const INERTIA_KEY: &str = "releaseInertia";

/// Off follows the hand at once with a short eased zoom, Classic is FundaCAD 1's spring on every gesture. Its own key,
/// so a smoothTime FundaCAD 1 wrote at its default does not bring the lag back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Smoothing {
    Off,
    Classic,
}

impl Smoothing {
    pub const ALL: [Smoothing; 2] = [Smoothing::Off, Smoothing::Classic];

    pub fn id(self) -> &'static str {
        match self {
            Smoothing::Off => "off",
            Smoothing::Classic => "classic",
        }
    }

    pub fn seconds(self) -> f32 {
        match self {
            Smoothing::Off => 0.0,
            Smoothing::Classic => motion::SMOOTH_TIME,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wheel {
    Auto,
    Touchpad,
    Mouse,
}

impl Wheel {
    pub const ALL: [Wheel; 3] = [Wheel::Auto, Wheel::Touchpad, Wheel::Mouse];

    pub fn id(self) -> &'static str {
        match self {
            Wheel::Auto => "auto",
            Wheel::Touchpad => "touchpad",
            Wheel::Mouse => "mouse",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwoFinger {
    Orbit,
    Pan,
}

impl TwoFinger {
    pub const ALL: [TwoFinger; 2] = [TwoFinger::Orbit, TwoFinger::Pan];

    pub fn id(self) -> &'static str {
        match self {
            TwoFinger::Orbit => "orbit",
            TwoFinger::Pan => "pan",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nav {
    pub smoothing: Smoothing,
    pub wheel: Wheel,
    pub two_finger: TwoFinger,
    pub pivot: PivotPref,
    pub inertia: bool,
}

impl Default for Nav {
    fn default() -> Self {
        Self {
            smoothing: Smoothing::Off,
            wheel: Wheel::Auto,
            two_finger: TwoFinger::Orbit,
            pivot: PivotPref::Auto,
            inertia: true,
        }
    }
}

impl Nav {
    /// FundaCAD 1's readStored: each field on its own, garbage at its default, and the old `scrollPans` read as a
    /// touchpad that pans.
    pub fn parse(v: Option<&Value>) -> Nav {
        let d = Nav::default();
        let Some(Value::Object(o)) = v else { return d };
        let str_of = |k: &str| o.get(k).and_then(Value::as_str);
        let legacy = o.get("scrollPans") == Some(&Value::Bool(true))
            && !o.contains_key("wheelDevice")
            && !o.contains_key("touchpadScroll");
        Nav {
            smoothing: Smoothing::ALL
                .into_iter()
                .find(|m| Some(m.id()) == str_of(SMOOTHING_KEY))
                .unwrap_or(d.smoothing),
            wheel: Wheel::ALL.into_iter().find(|w| Some(w.id()) == str_of("wheelDevice")).unwrap_or(if legacy {
                Wheel::Touchpad
            } else {
                d.wheel
            }),
            two_finger: TwoFinger::ALL
                .into_iter()
                .find(|t| Some(t.id()) == str_of("touchpadScroll"))
                .unwrap_or(if legacy { TwoFinger::Pan } else { d.two_finger }),
            pivot: PivotPref::parse(str_of("orbitPivot")),
            inertia: o.get(INERTIA_KEY).and_then(Value::as_bool).unwrap_or(d.inertia),
        }
    }

    /// `stored` with this one's fields written over it, the rest kept.
    pub fn merged(&self, stored: Option<Value>) -> Value {
        let mut o = match stored {
            Some(Value::Object(o)) => o,
            _ => Map::new(),
        };
        o.insert(SMOOTHING_KEY.into(), self.smoothing.id().into());
        o.insert("wheelDevice".into(), self.wheel.id().into());
        o.insert("touchpadScroll".into(), self.two_finger.id().into());
        o.insert("orbitPivot".into(), self.pivot.id().into());
        o.insert(INERTIA_KEY.into(), self.inertia.into());
        o.remove("scrollPans");
        Value::Object(o)
    }

    /// Whether a scroll is a touchpad's two fingers. `precise` is a scroll in pixels; Automatic takes that for a
    /// touchpad only on macOS, where a wheel reports lines, elsewhere a scroll zooms as before. A scroll with Ctrl
    /// held always zooms, as FundaCAD 1 does, since a touchpad pinch arrives that way.
    pub fn touchpad(&self, precise: bool, ctrl: bool) -> bool {
        if ctrl {
            return false;
        }
        match self.wheel {
            Wheel::Touchpad => true,
            Wheel::Mouse => false,
            Wheel::Auto => cfg!(target_os = "macos") && precise,
        }
    }

    /// [`touchpad`](Self::touchpad) for a scroll over the model, remembered for the Automatic readout. Ctrl decides
    /// without a look at the device, so it says nothing about one.
    pub fn read_scroll(&self, precise: bool, ctrl: bool, cx: &mut App) -> bool {
        let touchpad = self.touchpad(precise, ctrl);
        if self.wheel == Wheel::Auto && !ctrl {
            cx.set_global(Seen(touchpad));
        }
        touchpad
    }

    /// The readout's `seen` in the Scrolling hint.
    pub fn seen(&self, cx: &App) -> &'static str {
        match (self.wheel, cx.try_global::<Seen>()) {
            (Wheel::Auto, Some(Seen(true))) => "touchpad",
            (Wheel::Auto, Some(Seen(false))) => "mouse",
            (Wheel::Auto, None) => "unseen",
            _ => "none",
        }
    }

    /// Whether a two-finger scroll pans, Shift doing the other.
    pub fn pans(&self, shift: bool) -> bool {
        (self.two_finger == TwoFinger::Pan) != shift
    }
}

/// Whether Automatic read the last scroll over the model as a touchpad's.
struct Seen(bool);

impl Global for Seen {}

pub fn current() -> Nav {
    Nav::parse(settings::read::<Value>(KEY).as_ref())
}

/// Puts the stored smoothing and inertia on the view, at startup.
pub fn apply() {
    let nav = current();
    motion::set_smooth_time(nav.smoothing.seconds());
    inertia::set_on(nav.inertia);
}

pub fn set(cx: &mut App, f: impl FnOnce(&mut Nav)) {
    let mut nav = current();
    f(&mut nav);
    settings::write(KEY, &nav.merged(settings::read::<Value>(KEY)));
    motion::set_smooth_time(nav.smoothing.seconds());
    inertia::set_on(nav.inertia);
    cx.refresh_windows();
}
