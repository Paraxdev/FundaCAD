//! The display unit, FundaCAD 1's ui/units.ts: lengths are millimetres inside and shown in the unit picked here. One
//! unit for the whole app, crate::prefs::units.

#[cfg(test)]
#[path = "units_tests.rs"]
mod tests;

pub use crate::prefs::units::{current as unit, display_round, Unit};

/// A length in millimetres as `40 mm`, `4 cm` or `1.57 in`.
pub fn fmt_length(mm: f64, u: Unit) -> String {
    u.fmt_length(mm)
}
