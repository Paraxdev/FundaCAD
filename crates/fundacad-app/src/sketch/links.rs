//! FundaCAD 1's Break Link, sketch/modify.ts breakLink: projected geometry becomes native geometry under the same id,
//! so its constraints stay valid and the projection refresh leaves it alone.

use serde_json::{json, Map, Value};

use super::Editor;
use crate::i18n::tr;

/// The native shape a projected entity stands for, None for anything else. A closed poly keeps its repeated closing
/// point, so a constraint on its point 0 still finds it.
pub fn native(e: &Value) -> Option<Value> {
    if e.get("type").and_then(Value::as_str) != Some("projected") {
        return None;
    }
    let c = e.get("curve")?;
    let n = |k: &str| c.get(k).cloned().unwrap_or(json!(0));
    let mut out = match c.get("kind")?.as_str()? {
        "line" => json!({"type": "line", "x1": n("x1"), "y1": n("y1"), "x2": n("x2"), "y2": n("y2")}),
        "circle" => json!({"type": "circle", "x": n("x"), "y": n("y"), "radius": n("r")}),
        "arc" => json!({"type": "arc", "x1": n("x1"), "y1": n("y1"), "x2": n("x2"), "y2": n("y2"), "mx": n("mx"), "my": n("my")}),
        "poly" => {
            let pts = c.get("pts")?.as_array()?;
            let points: Vec<Value> = pts.iter().filter_map(|p| Some(json!({"x": p.get(0)?, "y": p.get(1)?}))).collect();
            json!({"type": "spline", "points": points})
        }
        _ => return None,
    };
    let o: &mut Map<String, Value> = out.as_object_mut()?;
    if let Some(id) = e.get("id") {
        o.insert("id".into(), id.clone());
    }
    if let Some(c) = e.get("construction") {
        o.insert("construction".into(), c.clone());
    }
    Some(out)
}

/// Breaks the link of every projected entity in `ids`, the number broken.
pub fn break_links(entities: &mut [Value], ids: &[&str]) -> usize {
    let mut n = 0;
    for e in entities.iter_mut() {
        if !e.get("id").and_then(Value::as_str).is_some_and(|id| ids.contains(&id)) {
            continue;
        }
        if let Some(v) = native(e) {
            *e = v;
            n += 1;
        }
    }
    n
}

impl Editor {
    /// The projected shapes Break Link would free, the selected one when it is projected.
    pub fn linked_selection(&self) -> Vec<String> {
        let Some(sel) = self.selected.as_deref() else { return Vec::new() };
        let base = sel.split('~').next().unwrap_or(sel);
        let projected = self.entities.iter().any(|e| {
            e.get("id").and_then(Value::as_str) == Some(base) && e.get("type").and_then(Value::as_str) == Some("projected")
        });
        if projected { vec![base.to_string()] } else { Vec::new() }
    }

    /// Break Link on the selection, the undo label when it freed anything. The selection stays, the shape still
    /// exists, now native.
    pub fn break_link(&mut self) -> Option<String> {
        let ids = self.linked_selection();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let n = break_links(&mut self.entities, &ids);
        if n == 0 {
            return None;
        }
        self.resolve(false);
        Some(tr!("sketch.menu.breakLink", n = n))
    }
}

#[cfg(test)]
mod tests;
