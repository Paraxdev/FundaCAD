//! FundaCAD 1's bodyPaint, the colour a body shows: its filament slot (`bodyColors` into `palette`, the MultiColor
//! capability's paint) over its material's colour (store.ts materialPaint), else none and it draws in the bodies' grey.
//! The Model look, the studio look, the path tracer and the section and stress caps all read it from here.

#[cfg(test)]
#[path = "paint_tests.rs"]
mod tests;

use std::collections::HashMap;

use serde_json::Value;

use super::material::{self, as_hex, Doc, Finish};

pub const COLORS_KEY: &str = "bodyColors";
pub const PALETTE_KEY: &str = "palette";

/// store.ts DEFAULT_PALETTE.
const DEFAULT_PALETTE: [u32; 4] = [0xe8e8e8, 0x202020, 0xd23b30, 0x3050c8];
/// readPalette's colour for a slot past the defaults that has none of its own.
const SLOT_FALLBACK: u32 = 0x9a9a9a;

/// store.ts readPalette's colours: the defaults for a palette that is missing or empty, and a slot that cannot be read
/// keeps its place, since bodies point at slots by index.
pub fn palette(doc: Option<&Doc>) -> Vec<u32> {
    let held = doc.and_then(|d| d.get(PALETTE_KEY)).and_then(Value::as_array).filter(|l| !l.is_empty());
    let Some(held) = held else { return DEFAULT_PALETTE.to_vec() };
    held.iter()
        .enumerate()
        .map(|(i, s)| {
            let own = s.get("color").and_then(as_hex);
            own.unwrap_or_else(|| DEFAULT_PALETTE.get(i).copied().unwrap_or(SLOT_FALLBACK))
        })
        .collect()
}

/// The body's slot colour, None without a slot or with one past the palette's end.
pub fn slot_paint(doc: Option<&Doc>, body: &str) -> Option<u32> {
    let slot = doc?.get(COLORS_KEY)?.get(body)?.as_f64().filter(|n| *n >= 0.0 && n.fract() == 0.0)?;
    palette(doc).get(slot as usize).copied()
}

/// rebuildBridge.ts paint: contributed paint wins over the document's materials.
pub fn body_paint(doc: Option<&Doc>, body: &str) -> Option<u32> {
    slot_paint(doc, body).or_else(|| {
        let d = doc?;
        material::finishes(d).get(body).map(|f| f.base_color)
    })
}

/// What a body draws with: its material's finish in its paint, or the plain finish in a slot colour.
pub fn shown(doc: Option<&Doc>, worn: &HashMap<String, Finish>, body: &str) -> Option<Finish> {
    let finish = worn.get(body).copied();
    match slot_paint(doc, body) {
        Some(color) => Some(Finish { base_color: color, ..finish.unwrap_or_else(|| Finish::plain(color)) }),
        None => finish,
    }
}

/// The paint as the shaders take it, linear, or None for the bodies' grey.
pub fn linear(color: Option<u32>) -> Option<[f32; 3]> {
    color.map(|c| {
        let [r, g, b, _] = super::look::linear(c, 1.0);
        [r, g, b]
    })
}
