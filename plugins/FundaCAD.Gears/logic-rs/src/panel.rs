//! The read out beside the card, worked out with the geometry's own maths.

use serde_json::{json, Value};

use crate::maths::{self, Options, Wheel};
use crate::values::Values;

fn number(v: f64, locale: &str) -> String {
    let v = if v.abs() < 0.005 { 0.0 } else { v };
    let text = format!("{v:.2}");
    match locale.split(['-', '_']).next() {
        Some("de" | "es" | "fr") => text.replace('.', ","),
        _ => text,
    }
}

fn mm(v: f64, locale: &str) -> String {
    format!("{} mm", number(v, locale))
}

/// `rim` is the material outside a ring's teeth, none for an outer gear.
fn wheel(w: &Wheel, rim: Option<f64>, locale: &str) -> Vec<Value> {
    let mut rows = vec![json!({"label": "panel.pitch", "value": mm(2.0 * w.pitch_radius, locale)})];
    // A ring's teeth point inwards, so its cut's root is where their tips are.
    match rim {
        Some(rim) => {
            rows.push(json!({"label": "panel.inside", "value": mm(2.0 * w.root, locale)}));
            rows.push(json!({"label": "panel.outside", "value": mm(2.0 * (w.tip + rim), locale)}));
        }
        None => rows.push(json!({"label": "panel.outside", "value": mm(2.0 * w.tip, locale)})),
    }
    rows.push(json!({"label": "panel.shift", "value": number(w.shift, locale)}));
    rows
}

pub fn gear(values: Option<&Values>, locale: &str) -> Value {
    let sizes = values.and_then(|v| Options::read(v).and_then(|o| Ok((maths::pair(&o)?, o))).ok());
    let mut rows = Vec::new();
    match sizes {
        None => rows.push(json!({"type": "help", "id": "unbuilt", "text": "panel.unbuilt", "tone": "dim"})),
        Some((pair, o)) => {
            let summary = |id: &str, rows: Vec<Value>| json!({"type": "summary", "id": id, "rows": rows});
            let main = summary("gear", wheel(&pair.gear, o.ring.then_some(o.rim), locale));
            match pair.mate {
                None => rows.push(main),
                Some(m) => {
                    let distance = json!({"label": "panel.distance", "value": mm(m.distance, locale)});
                    let title = if o.ring { "panel.ring" } else { "panel.gear" };
                    let mate = summary("mate", wheel(&m.wheel, None, locale));
                    rows.push(summary("pair", vec![distance]));
                    rows.push(json!({"type": "section", "id": "gear-part", "title": title, "children": [main]}));
                    rows.push(json!({"type": "section", "id": "mate-part", "title": "panel.mate", "children": [mate]}));
                }
            }
        }
    }
    json!({"type": "column", "id": "root", "label": "panel.title", "children": rows})
}
