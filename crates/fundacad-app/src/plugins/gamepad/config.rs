//! FundaCAD 1's gamepad.ts: the stick response, the motion a frame asks for and the button bindings, with no device in
//! here so the tests drive it with plain arrays.

use std::collections::BTreeMap;

use glam::Vec2;
use serde_json::{json, Value};

use crate::viewport::device::Nudge;

/// The standard layout: 0 A, 1 B, 2 X, 3 Y, 4 LB, 5 RB, 6 LT, 7 RT, 8 View, 9 Menu, 10 L3, 11 R3, 12 to 15 the pad up,
/// down, left, right, 16 Guide. The analog triggers zoom, so they are not bindable.
pub const BUTTONS: usize = 17;
pub const BINDABLE: [usize; 14] = [0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15];
pub const LT: usize = 6;
pub const RT: usize = 7;

/// The on-screen cursor of FundaCAD 1, kept so a stored binding survives, FundaCAD 2 runs nothing for it.
pub const CURSOR: &str = "cursor";

/// The name of a button, or the catalog key of it when it has words.
pub fn button_label(i: usize) -> (&'static str, bool) {
    match i {
        0 => ("A", false),
        1 => ("B", false),
        2 => ("X", false),
        3 => ("Y", false),
        4 => ("LB", false),
        5 => ("RB", false),
        8 => ("View / Back", false),
        9 => ("Menu / Start", false),
        10 => ("gamepad.button.leftStick", true),
        11 => ("gamepad.button.rightStick", true),
        12 => ("gamepad.button.dpadUp", true),
        13 => ("gamepad.button.dpadDown", true),
        14 => ("gamepad.button.dpadLeft", true),
        15 => ("gamepad.button.dpadRight", true),
        _ => ("", false),
    }
}

/// The key choices of a binding, as "key:<Key>", with the catalog key of the label, or the label itself.
pub const KEY_CHOICES: [(&str, &str); 5] = [
    ("key:Enter", "gamepad.key.enter"),
    ("key:Escape", "gamepad.key.escape"),
    ("key:Delete", "gamepad.key.delete"),
    ("key:Tab", "Tab"),
    ("key:Ctrl+K", "gamepad.key.palette"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Stick travel ignored around the centre, as a fraction of full deflection.
    pub deadzone: f32,
    /// Half view heights per second at full deflection.
    pub pan_sens: f32,
    /// Radians per second at full deflection.
    pub orbit_sens: f32,
    /// ln(zoom factor) per second with one trigger fully in.
    pub zoom_sens: f32,
    pub cursor_speed: f32,
    pub invert_orbit_x: bool,
    pub invert_orbit_y: bool,
    /// "" nothing, "key:<Key>" a key press such as "key:Ctrl+K", else a command id.
    pub buttons: BTreeMap<usize, String>,
}

impl Default for Config {
    fn default() -> Self {
        let buttons = [
            (0, "key:Enter"),
            (1, "key:Escape"),
            (2, "undo"),
            (3, "key:Ctrl+K"),
            (4, ""),
            (5, "redo"),
            (8, "reset-camera"),
            (9, "save"),
            (10, ""),
            (11, "fit"),
            (12, "top"),
            (13, "front"),
            (14, "iso"),
            (15, "right"),
        ];
        Self {
            deadzone: 0.15,
            pan_sens: 1.2,
            orbit_sens: 2.4,
            zoom_sens: 1.6,
            cursor_speed: 900.0,
            invert_orbit_x: false,
            invert_orbit_y: false,
            buttons: buttons.into_iter().map(|(i, b)| (i, b.to_string())).collect(),
        }
    }
}

fn num(v: Option<&Value>, lo: f32, hi: f32, dflt: f32) -> f32 {
    v.and_then(Value::as_f64).map_or(dflt, |n| (n as f32).clamp(lo, hi))
}

impl Config {
    /// A stored config repaired field by field, so a hand edited value never leaves a button unbound or a speed at NaN.
    pub fn parse(v: Option<&Value>) -> Config {
        let mut c = Config::default();
        let Some(o) = v.and_then(Value::as_object) else { return c };
        c.deadzone = num(o.get("deadzone"), 0.0, 0.9, c.deadzone);
        c.pan_sens = num(o.get("panSens"), 0.0, 20.0, c.pan_sens);
        c.orbit_sens = num(o.get("orbitSens"), 0.0, 20.0, c.orbit_sens);
        c.zoom_sens = num(o.get("zoomSens"), 0.0, 20.0, c.zoom_sens);
        c.cursor_speed = num(o.get("cursorSpeed"), 50.0, 5000.0, c.cursor_speed);
        c.invert_orbit_x = o.get("invertOrbitX").and_then(Value::as_bool).unwrap_or(false);
        c.invert_orbit_y = o.get("invertOrbitY").and_then(Value::as_bool).unwrap_or(false);
        if let Some(b) = o.get("buttons").and_then(Value::as_object) {
            for i in BINDABLE {
                if let Some(s) = b.get(&i.to_string()).and_then(Value::as_str) {
                    c.buttons.insert(i, s.to_string());
                }
            }
        }
        c
    }

    pub fn to_value(&self) -> Value {
        let buttons: serde_json::Map<String, Value> =
            self.buttons.iter().map(|(i, b)| (i.to_string(), Value::from(b.as_str()))).collect();
        json!({
            "deadzone": self.deadzone,
            "panSens": self.pan_sens,
            "orbitSens": self.orbit_sens,
            "zoomSens": self.zoom_sens,
            "cursorSpeed": self.cursor_speed,
            "invertOrbitX": self.invert_orbit_x,
            "invertOrbitY": self.invert_orbit_y,
            "buttons": buttons,
        })
    }

    pub fn binding(&self, i: usize) -> &str {
        self.buttons.get(&i).map_or("", String::as_str)
    }
}

/// A stick with a radial deadzone, rescaled so motion starts at zero just past it, with a squared response for fine
/// control near the centre. Radial so a diagonal is not pulled onto the nearest straight line.
pub fn stick(x: f32, y: f32, deadzone: f32) -> Vec2 {
    let mag = x.hypot(y);
    if mag <= deadzone || mag == 0.0 {
        return Vec2::ZERO;
    }
    let scaled = ((mag - deadzone) / (1.0 - deadzone)).min(1.0);
    let k = scaled * scaled / mag;
    Vec2::new(x * k, y * k)
}

/// One frame of pad state: `axes` left x, left y, right x, right y with down and right positive, `triggers` left and
/// right from 0 to 1, `dt` in seconds. The right trigger zooms in.
pub fn frame(axes: [f32; 4], triggers: [f32; 2], dt: f32, cfg: &Config) -> Nudge {
    let l = stick(axes[0], axes[1], cfg.deadzone);
    let r = stick(axes[2], axes[3], cfg.deadzone);
    let pull = |v: f32| if v > cfg.deadzone { v } else { 0.0 };
    let zoom_in = pull(triggers[1]) - pull(triggers[0]);
    let az = if cfg.invert_orbit_x { 1.0 } else { -1.0 } * r.x * cfg.orbit_sens;
    // FundaCAD 1's orbitBy lowers the eye for a positive polar turn, the nudge raises it.
    let pol = if cfg.invert_orbit_y { 1.0 } else { -1.0 } * r.y * cfg.orbit_sens;
    Nudge {
        pan: Vec2::new(l.x, -l.y) * cfg.pan_sens * dt,
        zoom: -zoom_in * cfg.zoom_sens * dt,
        turn: Vec2::new(az, pol) * dt,
    }
}

/// The presses of a frame: buttons down that were up, and any pressed again since the last frame, up or held now.
pub fn taps(prev: &[bool], now: &[bool], tapped: &[bool]) -> Vec<usize> {
    let was = |i: usize| prev.get(i).copied().unwrap_or(false);
    (0..now.len()).filter(|&i| tapped.get(i).copied().unwrap_or(false) || (now[i] && !was(i))).collect()
}

#[derive(Debug, PartialEq, Eq)]
pub enum Run<'a> {
    Nothing,
    /// A key in gpui's spelling, such as "k" or "enter".
    Key {
        key: String,
        ctrl: bool,
        shift: bool,
    },
    Command(&'a str),
}

/// What a binding does: "key:Ctrl+K" presses Ctrl K, anything else but the cursor is a command id.
pub fn run_of(b: &str) -> Run<'_> {
    if b.is_empty() || b == CURSOR {
        return Run::Nothing;
    }
    let Some(key) = b.strip_prefix("key:") else { return Run::Command(b) };
    let mut parts: Vec<&str> = key.split('+').collect();
    let Some(last) = parts.pop().filter(|k| !k.is_empty()) else { return Run::Nothing };
    Run::Key { key: last.to_lowercase(), ctrl: parts.contains(&"Ctrl"), shift: parts.contains(&"Shift") }
}

/// A 3D mouse can show up as a pad, the SpaceMouse plugin reads it instead.
pub fn is_three_d_mouse(name: &str, vendor: Option<u16>, product: Option<u16>) -> bool {
    const LOGITECH_3D: [u16; 12] =
        [0xc603, 0xc605, 0xc606, 0xc621, 0xc623, 0xc625, 0xc626, 0xc627, 0xc628, 0xc629, 0xc62b, 0xc640];
    let squash: String = name.to_lowercase().chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    let named = squash.contains("3dconnexion")
        || ["mouse", "navigator", "pilot", "explorer", "traveler", "traveller", "ball"]
            .iter()
            .any(|k| squash.contains(&format!("space{k}")))
        || squash.contains("cadman")
        || squash.contains("nulooq");
    named || vendor == Some(0x256f) || (vendor == Some(0x046d) && product.is_some_and(|p| LOGITECH_3D.contains(&p)))
}
