//! The window side of Gears. The host draws the form from ui/gear.json and the engine builds the feature with
//! geometry.wasm; this starts the tool, reads the pair's sizes out in a panel and keeps the saved clearances.

wit_bindgen::generate!({ world: "app", path: "../../../crates/fundacad-app/wit" });

#[allow(dead_code)]
#[path = "../../shared/gear.rs"]
mod maths;
mod panel;
mod values;

use std::cell::RefCell;
use std::collections::HashSet;

use fundacad::app::host;
use serde_json::{json, Value};

use values::Values;

/// (command, its label, the feature type its tool makes, the panel beside its card). The commands keep the rail's
/// tool ids.
const TOOLS: [(&str, &str, &str, &str); 1] = [("gear", "tool.gear", "gear", "gear")];

/// (setting, its default, the feature types that take it, under the same name).
const SAVED: [(&str, f64, &[&str]); 2] = [("backlash", 0.2, &["gear"]), ("boreClearance", 0.2, &["gear"])];

#[derive(Default)]
struct State {
    locale: String,
    /// The steps the document held when a command of ours ran, until its tool starts: a step not among them is new.
    before: Option<HashSet<String>>,
    running: Option<Values>,
    step: String,
    /// The step whose panel the person closed: arming a pick starts its view again and would bring it back.
    closed: Option<String>,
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

fn step_ids() -> HashSet<String> {
    let doc: Value = host::doc_read().ok().and_then(|d| serde_json::from_str(&d).ok()).unwrap_or_default();
    let steps = doc["features"].as_array().into_iter().flatten();
    steps.filter_map(|f| f["id"].as_str().map(str::to_owned)).collect()
}

fn settings() -> Value {
    let mut rows: Vec<Value> = SAVED
        .iter()
        .map(|(key, default, _)| {
            json!({"type": "number", "id": key, "field": key, "label": format!("settings.{key}"), "kind": "length",
                   "min": 0, "default": saved(key, *default)})
        })
        .collect();
    rows.push(json!({"type": "help", "id": "note", "text": "settings.note", "tone": "dim"}));
    json!({"type": "column", "id": "settings", "children": rows})
}

/// Writes the saved clearances into a step our command just made.
fn fill(ty: &str, values: &mut Values) {
    let mut changed = false;
    for (key, default, types) in SAVED {
        let v = saved(key, default);
        if types.contains(&ty) && values.fields.get(key).and_then(Value::as_f64) != Some(v) {
            values.fields.insert(key.into(), json!(v));
            changed = true;
        }
    }
    if changed {
        if let Err(e) = host::tool_edit(&Value::Object(values.fields.clone()).to_string()) {
            host::log(&format!("the saved clearances were not written: {e:?}"));
        }
    }
}

fn on_view(action: &str, value: &str) {
    let value: Value = serde_json::from_str(value).unwrap_or_default();
    if action == "end" {
        STATE.with_borrow_mut(|s| s.running = None);
        for (.., surface) in TOOLS {
            host::panel_close(surface);
        }
        return;
    }
    if !matches!(action, "start" | "values" | "issue") {
        return;
    }
    let Some(mut now) = Values::read(&value) else { return };
    let Some((_, _, ty, surface)) = TOOLS.iter().find(|t| Some(t.2) == now.fields.get("type").and_then(Value::as_str))
    else {
        return;
    };
    if action == "start" {
        let before = STATE.with_borrow_mut(|s| s.before.take());
        let id = value["feature"]["id"].as_str().unwrap_or_default();
        if before.is_some_and(|b| !b.contains(id)) {
            fill(ty, &mut now);
        }
        STATE.with_borrow_mut(|s| s.step = id.to_owned());
        if STATE.with_borrow(|s| s.closed.as_deref() != Some(id)) {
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
            "gear" => STATE.with_borrow(|s| panel::gear(s.running.as_ref(), &s.locale).to_string()),
            _ => String::new(),
        }
    }

    fn on_event(e: Event) {
        match e {
            Event::Command(c) => {
                let Some((_, _, ty, _)) = TOOLS.iter().find(|t| t.0 == c) else { return };
                let before = step_ids();
                STATE.with_borrow_mut(|s| {
                    s.before = Some(before);
                    s.closed = None;
                });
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
            Event::Ui(u) if u.action == "close" => STATE.with_borrow_mut(|s| s.closed = Some(s.step.clone())),
            Event::LocaleChanged(l) => STATE.with_borrow_mut(|s| s.locale = l),
            _ => {}
        }
    }

    fn deactivate() {}
}

export!(Gears);
