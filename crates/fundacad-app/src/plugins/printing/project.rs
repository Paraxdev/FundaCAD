//! The filaments of the slicer project: each body's colour as the view shows it, its palette slot over its material's
//! colour, gathered into at most eight filaments with `bodyColors` pointing every body at its own.

use serde_json::{json, Map, Value};

use crate::viewport::material::{self, Doc};
use crate::viewport::paint;

#[cfg(test)]
#[path = "project_tests.rs"]
mod tests;

/// Orca's filament limit, the project writer's too.
pub const MAX_FILAMENTS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
struct Filament {
    name: String,
    color: u32,
    /// The filament type a palette slot names, PLA and the like. An appearance material names none.
    material: Option<String>,
}

fn hex(c: u32) -> String {
    format!("#{c:06X}")
}

fn distance(a: u32, b: u32) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xff) as i32;
    [16, 8, 0].iter().map(|s| (ch(a, *s) - ch(b, *s)).pow(2) as u32).sum()
}

fn wanted(doc: &Doc, body: &str) -> Option<Filament> {
    let text = |v: Option<&Value>, k: &str| {
        v.and_then(|e| e.get(k)).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
    };
    let slot = doc
        .get(paint::COLORS_KEY)
        .and_then(|m| m.get(body))
        .and_then(Value::as_f64)
        .filter(|n| *n >= 0.0 && n.fract() == 0.0)
        .map(|n| n as usize);
    if let (Some(i), Some(color)) = (slot, paint::slot_paint(Some(doc), body)) {
        let entry = doc.get(paint::PALETTE_KEY).and_then(Value::as_array).and_then(|p| p.get(i));
        let name = text(entry, "name").unwrap_or_else(|| format!("Filament {}", i + 1));
        return Some(Filament { name, color, material: text(entry, "material") });
    }
    let finish = material::finishes(doc).get(body).copied()?;
    let id = material::body_material(doc, body)?;
    let lib = material::library(Some(doc));
    let name = lib.iter().find(|m| material::id_of(m) == Some(id.as_str())).map(material::name_of).unwrap_or(&id);
    Some(Filament { name: name.to_owned(), color: finish.base_color, material: None })
}

/// The `palette` and `bodyColors` of the export request for `bodies`. A body with neither slot nor material prints
/// with the first filament, as before, and a document where no body has either sends its palette as it stands.
pub fn filaments(doc: Option<&Doc>, bodies: &[&str]) -> (Value, Value) {
    colors(doc, bodies, MAX_FILAMENTS)
}

/// [`filaments`] for a format that takes `max` colors.
pub fn colors(doc: Option<&Doc>, bodies: &[&str], max: usize) -> (Value, Value) {
    let Some(doc) = doc else { return (json!([]), json!({})) };
    let asked: Vec<Option<Filament>> = bodies.iter().map(|b| wanted(doc, b)).collect();
    if asked.iter().all(Option::is_none) {
        let palette = doc.get(paint::PALETTE_KEY).cloned().unwrap_or_else(|| json!([]));
        let colors = doc.get(paint::COLORS_KEY).cloned().unwrap_or_else(|| json!({}));
        return (palette, colors);
    }
    let mut list: Vec<Filament> = Vec::new();
    let plain = || {
        let first = doc.get(paint::PALETTE_KEY).and_then(Value::as_array).and_then(|p| p.first());
        let color = paint::palette(Some(doc)).first().copied().unwrap_or(0x808080);
        let field = |k: &str| first.and_then(|e| e.get(k)).and_then(Value::as_str).filter(|s| !s.is_empty());
        Filament {
            name: field("name").unwrap_or("Filament 1").to_owned(),
            color,
            material: field("material").map(str::to_owned),
        }
    };
    let mut assigned = Map::new();
    for (body, want) in bodies.iter().zip(asked) {
        let want = want.unwrap_or_else(plain);
        let same = |f: &Filament| f.color == want.color && f.material == want.material;
        let slot = match list.iter().position(same) {
            Some(i) => i,
            None if list.len() < max => {
                list.push(want);
                list.len() - 1
            }
            None => (0..list.len()).min_by_key(|i| distance(list[*i].color, want.color)).unwrap_or(0),
        };
        assigned.insert((*body).to_owned(), json!(slot));
    }
    let palette = list
        .iter()
        .map(|f| {
            let mut e = json!({"name": f.name, "color": hex(f.color)});
            if let Some(m) = &f.material {
                e["material"] = json!(m);
            }
            e
        })
        .collect();
    (Value::Array(palette), Value::Object(assigned))
}
