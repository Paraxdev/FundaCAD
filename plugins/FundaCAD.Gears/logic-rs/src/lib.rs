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
use serde_json::{json, Value};

use values::Values;

/// (command, its label, the feature type its tool makes, the panel beside its card). The commands keep the rail's
/// tool ids.
const TOOLS: [(&str, &str, &str, &str); 3] = [
    ("gear", "tool.gear", "gear", "gear"),
    ("belt-pulley", "tool.pulley", "beltPulley", "pulley"),
    ("printed-bearing", "tool.bearing", "printedBearing", "bearing"),
];

/// (setting, the field it fills, its default, the feature types that take it).
const SAVED: [(&str, &str, f64, &[&str]); 4] = [
    ("backlash", "backlash", 0.2, &["gear"]),
    ("beltClearance", "clearance", 0.1, &["beltPulley"]),
    ("bearingClearance", "clearance", 0.2, &["printedBearing"]),
    ("boreClearance", "boreClearance", 0.2, &["gear", "beltPulley", "printedBearing"]),
];

#[derive(Default)]
struct State {
    running: Option<Values>,
    /// The person closed the running tool's panel: arming a pick starts its view again and would bring it back.
    closed: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn saved(key: &str, default: f64) -> f64 {
    host::settings_get(key)
        .and_then(|s| serde_json::from_str::<f64>(&s).ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(default)
}

fn settings() -> Value {
    let mut rows: Vec<Value> = SAVED
        .iter()
        .map(|(key, _, default, _)| {
            json!({"type": "number", "id": key, "field": key, "label": format!("settings.{key}"), "kind": "length",
                   "min": 0, "default": saved(key, *default)})
        })
        .collect();
    rows.push(json!({"type": "help", "id": "note", "text": "settings.note", "tone": "dim"}));
    json!({"type": "column", "id": "settings", "children": rows})
}

/// Writes the saved clearances into a step the tool just made.
fn fill(ty: &str, values: &mut Values) {
    let mut changed = false;
    for (key, field, default, types) in SAVED {
        let v = saved(key, default);
        if types.contains(&ty) && values.fields.get(field).and_then(Value::as_f64) != Some(v) {
            values.fields.insert(field.into(), json!(v));
            changed = true;
        }
    }
    if changed {
        if let Err(e) = host::tool_edit(&Value::Object(values.fields.clone()).to_string()) {
            host::log(&format!("the saved clearances were not written: {e:?}"));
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
    fn activate(_locale: String) -> Result<(), String> {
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
                let v = serde_json::from_str::<f64>(&u.value).ok().filter(|v| v.is_finite() && *v >= 0.0);
                let (Some(v), true) = (v, SAVED.iter().any(|s| s.0 == u.node)) else { return };
                if let Err(e) = host::settings_set(&u.node, &json!(v).to_string()) {
                    host::log(&format!("the setting was not kept: {e:?}"));
                }
            }
            Event::Ui(u) if u.action == "close" => STATE.with_borrow_mut(|s| s.closed = true),
            _ => {}
        }
    }

    fn deactivate() {}
}

export!(Gears);
