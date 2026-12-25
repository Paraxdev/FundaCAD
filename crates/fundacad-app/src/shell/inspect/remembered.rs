//! The print estimate's inputs and the bed, FundaCAD 1's ui/printPrefs.ts: each field is checked on its own.

#[cfg(test)]
#[path = "remembered_tests.rs"]
mod tests;

use serde_json::{json, Value};

use super::Prefs;
use crate::inspect::{bedfit, filament};
use crate::settings;

const KEY: &str = "inspect.print";
pub(super) const MAX_DENSITY: f64 = 30.;
pub(super) const MAX_WALL: f64 = 20.;
pub(super) const MAX_BED: f64 = 10_000.;

pub(super) fn read() -> Prefs {
    let mut p = Prefs::default();
    let saved: Value = settings::read(KEY).unwrap_or_default();
    let number = |v: &Value, max: f64| v.as_f64().filter(|n| (0.0..=max).contains(n));
    let materials = filament::MATERIALS.iter().map(|m| m.id).chain([filament::CUSTOM]);
    if let Some(id) = materials.into_iter().find(|id| saved["material"] == *id) {
        p.filament.material = id.into();
    }
    if let Some(n) = number(&saved["customDensity"], MAX_DENSITY) {
        p.filament.custom_density = n;
    }
    if let Some(n) = number(&saved["infillPct"], 100.) {
        p.filament.infill_pct = n;
    }
    if let Some(n) = number(&saved["wallMm"], MAX_WALL) {
        p.filament.wall_mm = n;
    }
    let beds = bedfit::PRESETS.iter().map(|b| b.id).chain(["custom"]);
    if let Some(id) = beds.into_iter().find(|id| saved["bed"] == *id) {
        p.bed = id;
    }
    for (i, side) in p.custom_bed.iter_mut().enumerate() {
        if let Some(n) = number(&saved["customBed"][i], MAX_BED).filter(|n| *n >= 10.) {
            *side = n;
        }
    }
    p
}

pub(super) fn write(p: &Prefs) {
    let f = &p.filament;
    settings::write(
        KEY,
        &json!({
            "material": f.material, "customDensity": f.custom_density, "infillPct": f.infill_pct,
            "wallMm": f.wall_mm, "bed": p.bed, "customBed": p.custom_bed,
        }),
    );
}
