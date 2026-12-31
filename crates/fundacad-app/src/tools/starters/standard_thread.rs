//! The Fasteners command edits a native thread, keeping its face reference, axis and measured length.

#[path = "../../../../../plugins/FundaCAD.Screws/logic-rs/src/standard.rs"]
mod sizes;
#[cfg(test)]
#[path = "standard_thread_tests.rs"]
mod tests;

use super::{round_to, short_num, Doc, Round, Selection, Start};
use crate::i18n::{self, tr};
use crate::inspector::{options::Patch, Choice, ChoiceRow, Row};
use serde_json::{json, Map, Value};
use sizes::{choices, nearest, Size, SYSTEMS};

pub const COMMAND: &str = "standard-thread";
pub static TOOL: crate::tools::Tool = crate::tools::Tool { id: "thread", label: "screws.tool.standardThread", start };

fn start(doc: &Doc, sel: &Selection) -> Result<Start, String> {
    let mut draft = super::start(doc, sel)?;
    draft.feature["spec"] = json!({"tool":"standardThread"});
    Ok(draft)
}

fn current(spec: &Value) -> Option<&'static Size> {
    let system = spec.get("system")?.as_str()?;
    let name = spec.get("designation")?.as_str()?;
    choices().iter().find(|s| s.system == system && s.designation == name)
}

pub fn standard(f: &Map<String, Value>) -> bool {
    f.get("spec").is_some_and(|s| {
        s["tool"] == "standardThread" || (s.get("tool").is_none() && s["external"].is_boolean() && current(s).is_some())
    })
}

fn dimensions(mut spec: Value, size: &Size, tap: bool) -> Patch {
    let external = spec["external"] == true;
    let (profile, operation) = size.profile(external, tap);
    spec["system"] = json!(size.system);
    spec["designation"] = json!(size.designation);
    spec["size"] = json!(size.size);
    spec["faceIs"] = json!(if tap { "tap" } else { "nominal" });
    vec![
        ("spec".into(), Some(spec)),
        ("operation".into(), Some(json!(operation))),
        ("profile".into(), Some(json!(profile))),
        ("pitch".into(), Some(json!(size.pitch))),
    ]
}

pub fn seat(f: &mut Map<String, Value>, round: &Round) -> Result<(), String> {
    let (size, tap) =
        nearest(2. * round.radius, round.external, None).ok_or_else(|| i18n::t("screws.thread.noneNear"))?;
    let spec = json!({"tool":"standardThread","radius":round_to(round.radius,5),
        "external":round.external,"faceLength":round_to(round.length,4)});
    for (field, value) in dimensions(spec, size, tap) {
        if let Some(value) = value {
            f.insert(field, value);
        }
    }
    f.insert("axis".into(), json!(round.axis.map(|v| round_to(v, 6))));
    Ok(())
}

pub fn short(f: &Map<String, Value>) -> Option<String> {
    let spec = f.get("spec")?;
    let size = current(spec)?;
    let external = spec["external"] == true;
    let radius = spec["radius"].as_f64()?;
    let clearance = f.get("clearance").and_then(Value::as_f64).unwrap_or_default();
    let (profile, _) = size.profile(external, spec["faceIs"] == "tap");
    let depth = profile[1][0];
    if (external && depth + clearance >= radius) || (!external && radius + depth + clearance <= 0.) {
        return Some(i18n::t("tool.thread.tooCoarse"));
    }
    let remaining = spec["faceLength"].as_f64()? - f.get("offset").and_then(Value::as_f64).unwrap_or_default();
    let length = f.get("length").and_then(Value::as_f64).unwrap_or(remaining).min(remaining);
    (length < size.pitch - 1e-9).then(|| tr!("tool.thread.oneTurn", pitch = short_num(size.pitch)))
}

pub fn patch(f: &Map<String, Value>, field: &str, value: &Value) -> Option<Patch> {
    let spec = f.get("spec")?;
    let size = current(spec)?;
    let external = spec["external"] == true;
    let tap = !external && spec["faceIs"] == "tap";
    let (choice, tap) = match field {
        "threadSystem" => {
            let diameter = spec["radius"].as_f64().map(|r| r * 2.).unwrap_or(if tap { size.tap } else { size.d });
            nearest(diameter, external, Some(value.as_str()?))?
        }
        "threadSize" => (
            choices()
                .iter()
                .find(|s| s.system == size.system && s.designation == value.as_str().unwrap_or_default())?,
            tap,
        ),
        "boreAt" if !external && matches!(value.as_str(), Some("tap" | "nominal")) => (size, value == "tap"),
        "printFit" => return Some(vec![("clearance".into(), value.as_bool()?.then(|| json!(0.2)))]),
        _ => return None,
    };
    Some(dimensions(spec.clone(), choice, tap))
}

fn choice(value: &str, label: String) -> Choice {
    Choice { value: value.to_owned(), label }
}

fn row(field: &'static str, label: &'static str, current: &str, options: Vec<Choice>) -> Row {
    Row::Choice(ChoiceRow { field, label, current: current.to_owned(), options })
}

pub fn rows(f: &Map<String, Value>, out: &mut Vec<Row>, pitch_fixed: bool, clearance_fixed: bool) {
    let Some(spec) = f.get("spec") else { return };
    let Some(size) = current(spec) else { return };
    let external = spec["external"] == true;
    let tap = !external && spec["faceIs"] == "tap";
    if !pitch_fixed {
        let options = SYSTEMS
            .iter()
            .map(|system| {
                choice(
                    system,
                    match *system {
                        "iso" => i18n::t("screws.thread.systemIso"),
                        "tr" => i18n::t("screws.thread.systemTr"),
                        _ => system.to_ascii_uppercase(),
                    },
                )
            })
            .collect();
        out.push(row("threadSystem", "field.standard", size.system, options));
        let options = choices()
            .iter()
            .filter(|s| s.system == size.system)
            .map(|s| choice(&s.designation, s.designation.clone()))
            .collect();
        out.push(row("threadSize", "field.size", &size.designation, options));
    }
    if !external && !pitch_fixed {
        out.push(row(
            "boreAt",
            "screws.field.boreDrawnAt",
            if tap { "tap" } else { "nominal" },
            vec![
                choice("tap", tr!("screws.thread.faceTapMm", mm = short_num(size.tap))),
                choice("nominal", tr!("screws.thread.faceNominalMm", mm = short_num(size.d))),
            ],
        ));
    }
    if let Some(radius) = spec["radius"].as_f64() {
        let delta = 2. * radius - if tap { size.tap } else { size.d };
        let how = if tap { "tap" } else { "nominal" };
        let text = if delta.abs() < 0.0005 {
            tr!("screws.thread.offOn", designation = &size.designation, how = how)
        } else {
            tr!(
                "screws.thread.offBy",
                designation = &size.designation,
                amount = short_num(delta.abs()),
                direction = if delta < 0. { "under" } else { "over" },
                how = how
            )
        };
        out.push(Row::Readout(text));
    }
    if let Some(starts) = f.get("starts").and_then(Value::as_f64) {
        let text = tr!("screws.thread.pitchLead", pitch = short_num(size.pitch), lead = short_num(size.pitch * starts));
        out.push(Row::Readout(text));
    }
    if !clearance_fixed {
        out.push(Row::Toggle {
            field: "printFit",
            label: "screws.field.printFit",
            on: f.get("clearance").and_then(Value::as_f64).is_some_and(|v| v > 0.),
        });
    }
}
