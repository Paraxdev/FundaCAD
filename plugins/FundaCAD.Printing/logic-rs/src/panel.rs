//! The panel as the tree the host draws.

use serde_json::{json, Value};

use crate::State;

pub const MESHES: [&str; 3] = ["low", "medium", "high"];

fn help(id: &str, tone: &str) -> Value {
    json!({"type": "help", "id": id, "text": format!("slicer.{id}"), "tone": tone})
}

pub fn panel(s: &State, hidden: usize) -> Value {
    let mut rows = Vec::new();
    let Some(c) = &s.choices else {
        return json!({"type": "column", "id": "root", "label": "slicer.title", "children": rows});
    };
    if !s.listed {
        rows.push(help("looking", "dim"));
    } else if s.programs.is_empty() {
        rows.push(help("none", "warn"));
    } else {
        let options: Vec<Value> = s.programs.iter().map(|p| json!({"value": p.id, "label": p.label})).collect();
        rows.push(json!({"type": "choice", "id": "program", "field": "program", "label": "slicer.program",
                         "options": options, "value": c.program, "style": "dropdown"}));
    }
    rows.push(json!({"type": "button", "id": "other", "label": "slicer.other", "style": "secondary"}));
    rows.push(json!({"type": "text", "id": "name", "field": "name", "label": "slicer.name", "value": c.name}));
    let meshes: Vec<Value> = MESHES.iter().map(|m| json!({"value": m, "label": format!("mesh.{m}")})).collect();
    rows.push(json!({"type": "choice", "id": "mesh", "field": "mesh", "label": "slicer.mesh", "options": meshes,
                     "value": c.mesh, "style": "segmented"}));
    rows.push(
        json!({"type": "toggle", "id": "hidden", "field": "hidden", "label": "slicer.hidden", "value": c.hidden}),
    );
    if hidden > 0 {
        let mut count = help("hiddenCount", "dim");
        count["labelArgs"] = json!({"n": hidden.to_string()});
        rows.push(count);
    }
    rows.push(json!({"type": "button", "id": "send", "label": "slicer.send", "style": "primary",
                     "enabled": !c.program.is_empty() && !s.sending()}));
    json!({"type": "column", "id": "root", "label": "slicer.title", "children": rows})
}
