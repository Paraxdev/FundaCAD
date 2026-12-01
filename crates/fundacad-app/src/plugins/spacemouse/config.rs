//! FundaCAD 1's spacemouse.ts: the axis filter, the bindings, the settings in the units the form shows, and the frame
//! that turns a filtered motion into a view nudge.

use glam::Vec2;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::viewport::device::Nudge;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub tx: f32,
    pub ty: f32,
    pub tz: f32,
    pub rx: f32,
    pub ry: f32,
    pub rz: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    Tx,
    Ty,
    Tz,
    Rx,
    Ry,
    Rz,
}

impl Axis {
    pub const ALL: [Axis; 6] = [Axis::Tx, Axis::Ty, Axis::Tz, Axis::Rx, Axis::Ry, Axis::Rz];

    pub fn id(self) -> &'static str {
        match self {
            Axis::Tx => "tx",
            Axis::Ty => "ty",
            Axis::Tz => "tz",
            Axis::Rx => "rx",
            Axis::Ry => "ry",
            Axis::Rz => "rz",
        }
    }

    pub fn of(self, m: &Motion) -> f32 {
        match self {
            Axis::Tx => m.tx,
            Axis::Ty => m.ty,
            Axis::Tz => m.tz,
            Axis::Rx => m.rx,
            Axis::Ry => m.ry,
            Axis::Rz => m.rz,
        }
    }

    fn slot(self, m: &mut Motion) -> &mut f32 {
        match self {
            Axis::Tx => &mut m.tx,
            Axis::Ty => &mut m.ty,
            Axis::Tz => &mut m.tz,
            Axis::Rx => &mut m.rx,
            Axis::Ry => &mut m.ry,
            Axis::Rz => &mut m.rz,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    PanX,
    PanY,
    Zoom,
    OrbitAz,
    OrbitPolar,
    Roll,
}

impl Action {
    pub const ALL: [Action; 6] =
        [Action::PanX, Action::PanY, Action::Zoom, Action::OrbitAz, Action::OrbitPolar, Action::Roll];

    pub fn id(self) -> &'static str {
        match self {
            Action::PanX => "panX",
            Action::PanY => "panY",
            Action::Zoom => "zoom",
            Action::OrbitAz => "orbitAz",
            Action::OrbitPolar => "orbitPolar",
            Action::Roll => "roll",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub src: Axis,
    #[serde(default)]
    pub invert: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Object,
    Camera,
}

pub const DEFAULT_BIND: [Binding; 6] = [
    Binding { src: Axis::Tx, invert: false },
    Binding { src: Axis::Tz, invert: false },
    Binding { src: Axis::Ty, invert: false },
    Binding { src: Axis::Rz, invert: true },
    Binding { src: Axis::Rx, invert: false },
    Binding { src: Axis::Ry, invert: false },
];

const PAN_SENS: f32 = 0.0000006;
const ZOOM_SENS: f32 = 0.0000007;
const ORBIT_SENS: f32 = 0.0000022;
pub const DEADZONE: f32 = 24.0;
pub const DEADZONE_MAX: f32 = 200.0;
pub const CROSS_AXIS: f32 = 0.25;
/// A filter of 1 or more silences every axis, a puck that looks dead.
pub const CROSS_AXIS_MAX: f32 = 0.9;
pub const PERCENT_MAX: f32 = 500.0;
pub const STALE_MS: f32 = 120.0;
/// A frame longer than this is taken as this, so a stall does not throw the view.
pub const MAX_FRAME_MS: f32 = 50.0;

/// The stored settings, FundaCAD 1's keys and units: sensitivities as a percent of the default.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub mode: Mode,
    pub pan_percent: f32,
    pub zoom_percent: f32,
    pub orbit_percent: f32,
    pub deadzone: f32,
    pub cross_axis_percent: f32,
    /// In `Action::ALL` order.
    pub bind: [Binding; 6],
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: Mode::Object,
            pan_percent: 100.0,
            zoom_percent: 100.0,
            orbit_percent: 100.0,
            deadzone: DEADZONE,
            cross_axis_percent: CROSS_AXIS * 100.0,
            bind: DEFAULT_BIND,
        }
    }
}

fn number(v: &Value, key: &str, lo: f32, hi: f32, dflt: f32) -> f32 {
    v.get(key).and_then(Value::as_f64).map(|n| n as f32).filter(|n| n.is_finite()).map_or(dflt, |n| n.clamp(lo, hi))
}

/// FundaCAD 1's parseBind: a known source axis, and `invert` read for truth as JavaScript's `!!` does.
fn parse_binding(v: &Value) -> Option<Binding> {
    let src = v.get("src").and_then(Value::as_str)?;
    let src = Axis::ALL.into_iter().find(|a| a.id() == src)?;
    let invert = match v.get("invert") {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
        Some(Value::Null) | None => false,
    };
    Some(Binding { src, invert })
}

impl Config {
    /// A missing, garbled or out of range value falls back or is clamped, and every action keeps a binding.
    pub fn parse(v: Option<&Value>) -> Config {
        let d = Config::default();
        let Some(v) = v else { return d };
        let mut bind = DEFAULT_BIND;
        if let Some(b) = v.get("bind") {
            for (i, a) in Action::ALL.iter().enumerate() {
                if let Some(ok) = b.get(a.id()).and_then(parse_binding) {
                    bind[i] = ok;
                }
            }
        }
        Config {
            mode: if v.get("mode").and_then(Value::as_str) == Some("camera") { Mode::Camera } else { Mode::Object },
            pan_percent: number(v, "panPercent", 0.0, PERCENT_MAX, 100.0),
            zoom_percent: number(v, "zoomPercent", 0.0, PERCENT_MAX, 100.0),
            orbit_percent: number(v, "orbitPercent", 0.0, PERCENT_MAX, 100.0),
            deadzone: number(v, "deadzone", 0.0, DEADZONE_MAX, d.deadzone).round(),
            cross_axis_percent: number(v, "crossAxisPercent", 0.0, CROSS_AXIS_MAX * 100.0, d.cross_axis_percent)
                .round(),
            bind,
        }
    }

    pub fn to_value(&self) -> Value {
        let mut bind = serde_json::Map::new();
        for (a, b) in Action::ALL.iter().zip(self.bind) {
            bind.insert(a.id().into(), serde_json::to_value(b).unwrap_or(Value::Null));
        }
        serde_json::json!({
            "mode": if self.mode == Mode::Camera { "camera" } else { "object" },
            "panPercent": self.pan_percent,
            "zoomPercent": self.zoom_percent,
            "orbitPercent": self.orbit_percent,
            "deadzone": self.deadzone,
            "crossAxisPercent": self.cross_axis_percent,
            "bind": bind,
        })
    }

    pub fn binding(&self, a: Action) -> Binding {
        self.bind[Action::ALL.iter().position(|x| *x == a).unwrap_or(0)]
    }

    pub fn set_binding(&mut self, a: Action, b: Binding) {
        if let Some(i) = Action::ALL.iter().position(|x| *x == a) {
            self.bind[i] = b;
        }
    }

    fn cross_axis(&self) -> f32 {
        (self.cross_axis_percent / 100.0).clamp(0.0, CROSS_AXIS_MAX)
    }
}

/// The deadzone first, then every axis below the cross-axis share of the strongest mapped one. The peak counts mapped
/// axes only and the test is strict, so the strongest axis always survives.
pub fn filter_motion(m: &Motion, cfg: &Config) -> Motion {
    let mut out = Motion::default();
    for a in Axis::ALL {
        let v = a.of(m);
        *a.slot(&mut out) = if v.abs() < cfg.deadzone { 0.0 } else { v };
    }
    let ratio = cfg.cross_axis();
    if ratio <= 0.0 {
        return out;
    }
    let peak = cfg.bind.iter().map(|b| b.src.of(&out).abs()).fold(0.0, f32::max);
    if peak == 0.0 {
        return out;
    }
    let gate = peak * ratio;
    for a in Axis::ALL {
        if a.of(&out).abs() < gate {
            *a.slot(&mut out) = 0.0;
        }
    }
    out
}

fn value(cfg: &Config, a: Action, m: &Motion) -> f32 {
    let b = cfg.binding(a);
    if b.invert {
        -b.src.of(m)
    } else {
        b.src.of(m)
    }
}

/// One frame of `dt_ms` with the device at `raw`, `age_ms` after its last report. Object mode moves the model, the
/// camera the other way on pan and orbit; the zoom direction is its own setting. The camera has no roll, so the roll
/// action does nothing.
pub fn frame(raw: &Motion, age_ms: f32, dt_ms: f32, cfg: &Config) -> Nudge {
    if age_ms > STALE_MS {
        return Nudge::default();
    }
    let m = filter_motion(raw, cfg);
    let dt = dt_ms.clamp(0.0, MAX_FRAME_MS);
    let sign = if cfg.mode == Mode::Object { -1.0 } else { 1.0 };
    let pan = PAN_SENS * cfg.pan_percent / 100.0 * dt * sign;
    let orbit = ORBIT_SENS * cfg.orbit_percent / 100.0 * dt * sign;
    let zoom = ZOOM_SENS * cfg.zoom_percent / 100.0 * dt;
    // FundaCAD 1's panScreen works in half view heights, as `Nudge::pan` does.
    Nudge {
        // FundaCAD 1's panScreen and tumble take y down the screen, the nudge takes it up.
        pan: Vec2::new(value(cfg, Action::PanX, &m), -value(cfg, Action::PanY, &m)) * pan,
        zoom: -value(cfg, Action::Zoom, &m) * zoom,
        turn: Vec2::new(value(cfg, Action::OrbitAz, &m), -value(cfg, Action::OrbitPolar, &m)) * orbit,
    }
}

/// The axes the cross-axis filter drops while the deadzone lets them through, for the live readout.
pub fn suppressed(raw: &Motion, cfg: &Config) -> Vec<Axis> {
    let m = filter_motion(raw, cfg);
    Axis::ALL.into_iter().filter(|a| a.of(raw).abs() >= cfg.deadzone && a.of(&m) == 0.0).collect()
}

/// Newly pressed buttons from the mask before and now: the first fits the view, the second turns to the iso view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Fit,
    Iso,
}

pub fn press(before: u32, now: u32) -> Option<Press> {
    let pressed = now & !before;
    if pressed & 1 != 0 {
        Some(Press::Fit)
    } else if pressed & 2 != 0 {
        Some(Press::Iso)
    } else {
        None
    }
}
