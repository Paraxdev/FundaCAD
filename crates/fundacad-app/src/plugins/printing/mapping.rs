//! The filament mapping of Send to Printer, FilamentMappingDialog.vue and printFlow.ts usedSlots in FundaCAD 1: which
//! physical toolhead prints each logical slot the job uses, seeded by the auto match and changed per slot.

use serde_json::Value;

use super::client::{self, LogicalSlot, ToolheadFilament};
use crate::i18n::tr;

#[cfg(test)]
#[path = "mapping_tests.rs"]
mod tests;

/// The palette slots the document prints, by the document's `palette` and `bodyColors`. A body without a slot prints
/// with the first, and a document without a palette is exactly one slot, as a single material print is.
pub fn used_slots(doc: Option<&serde_json::Map<String, Value>>, bodies: &[&str]) -> Vec<LogicalSlot> {
    let palette: &[Value] = doc.and_then(|d| d.get("palette")).and_then(Value::as_array).map_or(&[], Vec::as_slice);
    let assigned = doc.and_then(|d| d.get("bodyColors")).and_then(Value::as_object);
    let slot_of = |v: &Value| v.as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| *n < palette.len());
    let mut used: Vec<usize> = Vec::new();
    if !palette.is_empty() {
        match (assigned, bodies.is_empty()) {
            (Some(map), true) => used.extend(map.values().filter_map(slot_of)),
            (map, false) => {
                used.extend(bodies.iter().map(|b| map.and_then(|m| m.get(*b)).and_then(slot_of).unwrap_or(0)))
            }
            (None, true) => {}
        }
    }
    if used.is_empty() {
        used.push(0);
    }
    used.sort_unstable();
    used.dedup();
    used.into_iter()
        .map(|i| {
            let entry = palette.get(i);
            let field = |k: &str| entry.and_then(|e| e.get(k)).and_then(Value::as_str).filter(|s| !s.is_empty());
            LogicalSlot {
                index: i,
                name: field("name").map_or_else(|| tr!("printing.send.slot", n = &(i + 1).to_string()), str::to_owned),
                color: field("color").unwrap_or("#808080").to_owned(),
                material: field("material").map(str::to_owned),
            }
        })
        .collect()
}

/// Each slot with the toolhead chosen for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mapping {
    pub rows: Vec<(LogicalSlot, usize)>,
}

impl Mapping {
    /// Seeded by the auto match. Without toolheads, as on a plain Moonraker printer, each slot keeps its own index.
    pub fn new(slots: Vec<LogicalSlot>, heads: &[ToolheadFilament]) -> Mapping {
        let rows = slots
            .into_iter()
            .map(|s| {
                let head = if heads.is_empty() { s.index } else { client::auto_match(&s, heads) };
                (s, head)
            })
            .collect();
        Mapping { rows }
    }

    /// Row `row` prints on toolhead `head`, when the printer has that toolhead.
    pub fn pick(&mut self, row: usize, head: usize, heads: &[ToolheadFilament]) -> bool {
        let known = heads.iter().any(|h| h.index == head);
        match self.rows.get_mut(row) {
            Some(r) if known => {
                r.1 = head;
                true
            }
            _ => false,
        }
    }

    /// (logical slot, physical toolhead) pairs in slot order, the wire format of start_local_print.
    pub fn map_table(&self) -> Vec<(usize, usize)> {
        self.rows.iter().map(|(s, h)| (s.index, *h)).collect()
    }
}
