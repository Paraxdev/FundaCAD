//! FundaCAD 1's navigation preferences (ui/interactionPrefs.ts), one object under its key. FundaCAD 2 honours the
//! smoothing, the orbit pivot, what a scroll does and orbit inertia.

use gpui::App;
use serde_json::{Map, Value};

use crate::settings;
pub use crate::viewport::navigate::PivotPref;
use crate::viewport::{inertia, motion};

#[cfg(test)]
#[path = "navigation_tests.rs"]
mod tests;

const KEY: &str = "navigation";
pub const MAX_SMOOTH: f32 = 0.3;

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
    pub smooth_time: f32,
    pub wheel: Wheel,
    pub two_finger: TwoFinger,
    pub pivot: PivotPref,
    pub inertia: bool,
}

impl Default for Nav {
    fn default() -> Self {
        Self {
            smooth_time: motion::SMOOTH_TIME,
            wheel: Wheel::Auto,
            two_finger: TwoFinger::Orbit,
            pivot: PivotPref::Auto,
            inertia: false,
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
        let smooth = o.get("smoothTime").and_then(Value::as_f64).filter(|t| t.is_finite());
        Nav {
            smooth_time: smooth.map_or(d.smooth_time, |t| (t as f32).clamp(0.0, 0.5)),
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
            inertia: o.get("inertia").and_then(Value::as_bool).unwrap_or(d.inertia),
        }
    }

    /// `stored` with this one's fields written over it, the rest kept.
    pub fn merged(&self, stored: Option<Value>) -> Value {
        let mut o = match stored {
            Some(Value::Object(o)) => o,
            _ => Map::new(),
        };
        let smooth = (f64::from(self.smooth_time) * 1000.).round() / 1000.;
        o.insert("smoothTime".into(), smooth.into());
        o.insert("wheelDevice".into(), self.wheel.id().into());
        o.insert("touchpadScroll".into(), self.two_finger.id().into());
        o.insert("orbitPivot".into(), self.pivot.id().into());
        o.insert("inertia".into(), self.inertia.into());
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

    /// Whether a two-finger scroll pans, Shift doing the other.
    pub fn pans(&self, shift: bool) -> bool {
        (self.two_finger == TwoFinger::Pan) != shift
    }
}

pub fn current() -> Nav {
    Nav::parse(settings::read::<Value>(KEY).as_ref())
}

/// Puts the stored smoothing and inertia on the view, at startup.
pub fn apply() {
    let nav = current();
    motion::set_smooth_time(nav.smooth_time);
    inertia::set_on(nav.inertia);
}

pub fn set(cx: &mut App, f: impl FnOnce(&mut Nav)) {
    let mut nav = current();
    f(&mut nav);
    settings::write(KEY, &nav.merged(settings::read::<Value>(KEY)));
    motion::set_smooth_time(nav.smooth_time);
    inertia::set_on(nav.inertia);
    cx.refresh_windows();
}
