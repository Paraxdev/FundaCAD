//! The read out beside the card, worked out with the geometry's own maths.

use serde_json::{json, Value};

use crate::bearing_maths::Bearing;
use crate::maths::{self, Wheel};
use crate::pulley_maths;
use crate::values::Values;

fn number(v: f64, mark: &str) -> String {
    let v = if v.abs() < 0.005 { 0.0 } else { v };
    format!("{v:.2}").replace('.', mark)
}

fn mm(v: f64, mark: &str) -> String {
    format!("{} mm", number(v, mark))
}

/// The part's sizes, none while they or the engine refuse it.
fn built<T>(values: Option<&Values>, read: impl Fn(&Values) -> Result<T, String>) -> Option<T> {
    read(values.filter(|v| !v.refused)?).ok()
}

/// `rim` is the material outside a ring's teeth, none for an outer gear.
fn wheel(w: &Wheel, rim: Option<f64>, mark: &str) -> Vec<Value> {
    let mut rows = vec![json!({"label": "panel.pitch", "value": mm(2.0 * w.pitch_radius, mark)})];
    // A ring's teeth point inwards, so its cut's root is where their tips are.
    match rim {
        Some(rim) => {
            rows.push(json!({"label": "panel.inside", "value": mm(2.0 * w.root, mark)}));
            rows.push(json!({"label": "panel.outside", "value": mm(2.0 * (w.tip + rim), mark)}));
        }
        None => rows.push(json!({"label": "panel.outside", "value": mm(2.0 * w.tip, mark)})),
    }
    rows.push(json!({"label": "panel.shift", "value": number(w.shift, mark)}));
    rows
}

pub fn gear(values: Option<&Values>) -> Value {
    let sizes = built(values, maths::read);
    let mark = values.map_or(".", |v| v.mark.as_str());
    let mut rows = Vec::new();
    match sizes {
        None => rows.push(json!({"type": "help", "id": "unbuilt", "text": "panel.unbuilt", "tone": "dim"})),
        Some((o, pair, _)) => {
            let summary = |id: &str, rows: Vec<Value>| json!({"type": "summary", "id": id, "rows": rows});
            let main = summary("gear", wheel(&pair.gear, o.ring.then_some(o.rim), mark));
            match pair.mate {
                None => rows.push(main),
                Some(m) => {
                    let distance = json!({"label": "panel.distance", "value": mm(m.distance, mark)});
                    let title = if o.ring { "panel.ring" } else { "panel.gear" };
                    let mate = summary("mate", wheel(&m.wheel, None, mark));
                    rows.push(summary("pair", vec![distance]));
                    rows.push(json!({"type": "section", "id": "gear-part", "title": title, "children": [main]}));
                    rows.push(json!({"type": "section", "id": "mate-part", "title": "panel.mate", "children": [mate]}));
                }
            }
        }
    }
    json!({"type": "column", "id": "root", "label": "panel.title", "children": rows})
}

pub fn pulley(values: Option<&Values>) -> Value {
    let mark = values.map_or(".", |v| v.mark.as_str());
    let row = |label: &str, v: f64| json!({"label": label, "value": mm(v, mark)});
    let shown = match built(values, pulley_maths::read) {
        None => json!({"type": "help", "id": "unbuilt", "text": "panel.unbuiltPulley", "tone": "dim"}),
        Some((p, _)) => {
            let mut rows = vec![row("panel.pitch", 2.0 * p.pitch_radius), row("panel.outside", 2.0 * p.outer)];
            if p.flange > 0.0 {
                rows.push(row("panel.flange", 2.0 * (p.outer + p.flange)));
            }
            rows.push(row("panel.height", p.height()));
            json!({"type": "summary", "id": "pulley", "rows": rows})
        }
    };
    json!({"type": "column", "id": "root", "label": "panel.titlePulley", "children": [shown]})
}

pub fn bearing(values: Option<&Values>) -> Value {
    let mark = values.map_or(".", |v| v.mark.as_str());
    let row = |label: &str, v: f64| json!({"label": label, "value": mm(v, mark)});
    let shown = match built(values, Bearing::read) {
        None => json!({"type": "help", "id": "unbuilt", "text": "panel.unbuiltBearing", "tone": "dim"}),
        Some(b) => {
            let rows = vec![
                json!({"label": "panel.rollers", "value": b.count.to_string()}),
                row("panel.roller", 2.0 * b.roller),
                row("panel.hole", 2.0 * b.hole),
            ];
            json!({"type": "summary", "id": "bearing", "rows": rows})
        }
    };
    json!({"type": "column", "id": "root", "label": "panel.titleBearing", "children": [shown]})
}
