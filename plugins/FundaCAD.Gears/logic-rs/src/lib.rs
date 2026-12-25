//! The window side of Gears. The host draws the form from ui/gear.json and the engine builds the feature with
//! geometry.wasm; this starts a tool, reads the part's sizes out in a panel and keeps the saved clearances.

wit_bindgen::generate!({ world: "app", path: "../../../crates/fundacad-app/wit" });

#[allow(dead_code)]
#[path = "../../shared/bearing.rs"]
mod bearing_maths;
#[allow(dead_code)]
#[path = "../../shared/gear.rs"]
mod maths;
mod panel;
#[allow(dead_code)]
#[path = "../../shared/pulley.rs"]
mod pulley_maths;
mod values;

use std::cell::RefCell;

use fundacad::app::host;
use serde_json::{json, Map, Value};

use values::Values;

/// (command, its label, the feature type its tool makes, the panel beside its card). The commands keep the rail's
/// tool ids.
const TOOLS: [(&str, &str, &str, &str); 3] = [
    ("gear", "tool.gear", "gear", "gear"),
    ("belt-pulley", "tool.pulley", "beltPulley", "pulley"),
    ("printed-bearing", "tool.bearing", "printedBearing", "bearing"),
];

/// A clearance new steps start with. Everything from `min` to `max` builds with the forms' other values, any belt
/// included.
struct Saved {
    setting: &'static str,
    field: &'static str,
    default: f64,
    min: f64,
    max: f64,
    step: f64,
    types: &'static [&'static str],
}

const SAVED: [Saved; 4] = [
    Saved { setting: "backlash", field: "backlash", default: 0.2, min: 0.0, max: 1.0, step: 0.05, types: &["gear"] },
    Saved {
        setting: "beltClearance",
        field: "clearance",
        default: 0.1,
        min: 0.0,
        max: 0.16,
        step: 0.01,
        types: &["beltPulley"],
    },
    Saved {
        setting: "bearingClearance",
        field: "clearance",
        default: 0.2,
        min: 0.01,
        max: 0.32,
        step: 0.01,
        types: &["printedBearing"],
    },
    Saved {
        setting: "boreClearance",
        field: "boreClearance",
        default: 0.2,
        min: 0.0,
        max: 1.0,
        step: 0.05,
        types: &["gear", "beltPulley", "printedBearing"],
    },
];

impl Saved {
    /// Rounded too, since the row's steps add up to numbers like 0.15000000000000002.
    fn within(&self, v: f64) -> Option<f64> {
        v.is_finite().then(|| (v.clamp(self.min, self.max) * 1e4).round() / 1e4)
    }

    fn value(&self) -> f64 {
        host::settings_get(self.setting)
            .and_then(|s| serde_json::from_str::<f64>(&s).ok())
            .and_then(|v| self.within(v))
            .unwrap_or(self.default)
    }
}

const LOCALES: [(&str, &str); 5] = [
    ("de", include_str!("../../locales/de.json")),
    ("es", include_str!("../../locales/es.json")),
    ("fr", include_str!("../../locales/fr.json")),
    ("ja", include_str!("../../locales/ja.json")),
    ("zh-CN", include_str!("../../locales/zh-CN.json")),
];

/// The names a new step's bodies can take in `locale`, none in English, which the geometry falls back to.
fn body_names(locale: &str, ty: &str) -> Option<Value> {
    let keys: &[&str] = match ty {
        "gear" => &["gear", "ring", "mate"],
        "beltPulley" => &["pulley"],
        _ => &["outerRing", "innerRing", "rollers"],
    };
    let (_, texts) = LOCALES.iter().find(|(l, _)| *l == locale)?;
    let texts: Value = serde_json::from_str(texts).ok()?;
    Some(keys.iter().map(|k| (k.to_string(), texts[format!("body.{k}")].clone())).collect::<Map<_, _>>().into())
}

#[derive(Default)]
struct State {
    locale: String,
    running: Option<Values>,
    /// The person closed the running tool's panel: arming a pick starts its view again and would bring it back.
    closed: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn settings() -> Value {
    let mut rows: Vec<Value> = SAVED
        .iter()
        .map(|s| {
            let key = s.setting;
            json!({"type": "number", "id": key, "field": key, "label": format!("settings.{key}"), "kind": "length",
                   "min": s.min, "max": s.max, "step": s.step, "default": s.value()})
        })
        .collect();
    rows.push(json!({"type": "help", "id": "note", "text": "settings.note", "tone": "dim"}));
    json!({"type": "column", "id": "settings", "children": rows})
}

/// Writes the saved clearances and the bodies' names into a step the tool just made. The names are in the step so
/// that the same file reads the same in every language.
fn fill(ty: &str, values: &mut Values) {
    let mut changed = false;
    for s in SAVED.iter().filter(|s| s.types.contains(&ty)) {
        let v = s.value();
        if values.fields.get(s.field).and_then(Value::as_f64) != Some(v) {
            values.fields.insert(s.field.into(), json!(v));
            changed = true;
        }
    }
    if let Some(names) = STATE.with_borrow(|s| body_names(&s.locale, ty)) {
        values.fields.insert("bodyNames".into(), names);
        changed = true;
    }
    if changed {
        if let Err(e) = host::tool_edit(&Value::Object(values.fields.clone()).to_string()) {
            host::log(&format!("the new step was not filled in: {e:?}"));
        }
    }
}

fn tool_of(v: &Values) -> Option<(&'static str, &'static str, &'static str, &'static str)> {
    let ty = v.fields.get("type").and_then(Value::as_str);
    TOOLS.into_iter().find(|t| Some(t.2) == ty)
}

fn on_view(action: &str, value: &str) {
    let value: Value = serde_json::from_str(value).unwrap_or_default();
    if action == "end" {
        // The host keeps only the last panel call of an event, so the other tool's panel is not closed too.
        if let Some((.., surface)) = STATE.with_borrow_mut(|s| s.running.take()).and_then(|v| tool_of(&v)) {
            host::panel_close(surface);
        }
        return;
    }
    if !matches!(action, "start" | "values" | "issue") {
        return;
    }
    let Some(mut now) = Values::read(&value) else { return };
    let Some((_, _, ty, surface)) = tool_of(&now) else { return };
    if action == "start" {
        let first = value["first"] == true;
        if first && value["new"] == true {
            fill(ty, &mut now);
        }
        let shows = STATE.with_borrow_mut(|s| {
            s.closed &= !first;
            !s.closed
        });
        if shows {
            if let Err(e) = host::panel_open(surface) {
                host::log(&format!("the sizes are not shown: {e:?}"));
            }
        }
    }
    STATE.with_borrow_mut(|s| s.running = Some(now));
    host::invalidate(surface);
}

struct Gears;

impl Guest for Gears {
    fn activate(locale: String) -> Result<(), String> {
        STATE.with_borrow_mut(|s| s.locale = locale);
        for (command, label, ty, _) in TOOLS {
            host::command_register(command, label).map_err(|e| format!("{e:?}"))?;
            host::view_register(ty, false).map_err(|e| format!("{e:?}"))?;
        }
        Ok(())
    }

    fn render(surface: String) -> String {
        match surface.as_str() {
            "settings" => settings().to_string(),
            "gear" => STATE.with_borrow(|s| panel::gear(s.running.as_ref()).to_string()),
            "bearing" => STATE.with_borrow(|s| panel::bearing(s.running.as_ref()).to_string()),
            "pulley" => STATE.with_borrow(|s| panel::pulley(s.running.as_ref()).to_string()),
            _ => String::new(),
        }
    }

    fn on_event(e: Event) {
        match e {
            Event::Command(c) => {
                let Some((_, _, ty, _)) = TOOLS.iter().find(|t| t.0 == c) else { return };
                if let Err(e) = host::tool_start(ty) {
                    host::log(&format!("the {ty} tool did not start: {e:?}"));
                }
            }
            Event::Ui(u) if u.surface == "view" => on_view(&u.action, &u.value),
            Event::Ui(u) if u.surface == "settings" && u.action == "change" => {
                let Some(s) = SAVED.iter().find(|s| s.setting == u.node) else { return };
                let Some(v) = serde_json::from_str(&u.value).ok().and_then(|v| s.within(v)) else { return };
                if let Err(e) = host::settings_set(&u.node, &json!(v).to_string()) {
                    host::log(&format!("the setting was not kept: {e:?}"));
                }
            }
            Event::LocaleChanged(l) => STATE.with_borrow_mut(|s| s.locale = l),
            Event::Ui(u) if u.action == "close" => STATE.with_borrow_mut(|s| s.closed = true),
            _ => {}
        }
    }

    fn deactivate() {}
}

export!(Gears);
