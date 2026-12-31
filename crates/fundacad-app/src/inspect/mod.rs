//! The Inspect family's sums, ported from FundaCAD 1's TypeScript: Measure, Properties, the print estimate, Overhang
//! and Bed Fit. They read the tessellation the view draws, so curved geometry is close, not exact.

pub mod bedfit;
pub mod clash;
pub mod draft;
pub mod explode;
pub mod filament;
pub mod isolate;
pub mod measure;
pub mod overhang;
pub mod printcheck;
pub mod props;
pub mod section;

#[cfg(test)]
#[path = "solid_helpers_tests.rs"]
pub(crate) mod tests;

/// One readout line, a name and its value.
pub type Row = (String, String);

/// A number as the readouts print it, three decimals at most and no trailing zeros, FundaCAD 1's spellRounded.
pub fn spell(v: f64) -> String {
    spell_to(v, 3)
}

/// As [`spell`] with up to `places` decimals.
pub fn spell_to(v: f64, places: usize) -> String {
    if !v.is_finite() {
        return "?".into();
    }
    let s = format!("{v:.places$}");
    let s = if places > 0 { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0" } else { s }.to_string()
}

pub fn spell_xyz(v: [f64; 3]) -> String {
    v.map(spell).join(", ")
}
