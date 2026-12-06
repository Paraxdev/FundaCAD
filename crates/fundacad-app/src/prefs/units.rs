//! FundaCAD 1's display unit (ui/units.ts): geometry stays in millimetres, readouts convert on the way out.

use gpui::App;

use crate::inspect::spell;
use crate::settings;

#[cfg(test)]
#[path = "units_tests.rs"]
mod tests;

const KEY: &str = "unit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Mm,
    Cm,
    In,
}

impl Unit {
    pub const ALL: [Unit; 3] = [Unit::Mm, Unit::Cm, Unit::In];

    pub fn id(self) -> &'static str {
        match self {
            Unit::Mm => "mm",
            Unit::Cm => "cm",
            Unit::In => "in",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Unit::Mm => "Millimeter",
            Unit::Cm => "Centimeter",
            Unit::In => "Inch",
        }
    }

    pub fn parse(v: Option<&str>) -> Unit {
        Self::ALL.into_iter().find(|u| Some(u.id()) == v).unwrap_or(Unit::Mm)
    }

    fn factor(self) -> f64 {
        match self {
            Unit::Mm => 1.,
            Unit::Cm => 10.,
            Unit::In => 25.4,
        }
    }

    pub fn length(self, mm: f64) -> f64 {
        mm / self.factor()
    }

    pub fn to_mm(self, v: f64) -> f64 {
        v * self.factor()
    }

    pub fn area(self, mm2: f64) -> f64 {
        mm2 / self.factor().powi(2)
    }

    pub fn volume(self, mm3: f64) -> f64 {
        mm3 / self.factor().powi(3)
    }

    /// FundaCAD 1's fmtLength, as `40 mm` or `1.57 in`.
    pub fn fmt_length(self, mm: f64) -> String {
        format!("{} {}", display_round(self.length(mm)) + 0., self.id())
    }

    pub fn spell_length(self, mm: f64) -> String {
        format!("{} {}", spell(self.length(mm)), self.id())
    }

    pub fn spell_area(self, mm2: f64) -> String {
        format!("{} {}²", spell(self.area(mm2)), self.id())
    }

    pub fn spell_volume(self, mm3: f64) -> String {
        format!("{} {}³", spell(self.volume(mm3)), self.id())
    }

    pub fn spell_xyz(self, mm: [f64; 3]) -> String {
        crate::inspect::spell_xyz(mm.map(|v| self.length(v)))
    }
}

/// FundaCAD 1's roundForDisplay: a thousandth when that is exact, else two decimals, more below one.
pub fn display_round(v: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    let chosen = (v * 1e3).round() / 1e3;
    if (v - chosen).abs() <= 1e-9 * v.abs().max(1.) {
        return chosen;
    }
    let a = v.abs();
    if a >= 1. {
        return (v * 100.).round() / 100.;
    }
    let dp = (2. + (-a.log10()).ceil()).min(6.);
    let f = 10f64.powf(dp);
    (v * f).round() / f
}

/// A typed length in mm: a number in `unit`, or one with its own unit written after it, as "4 in". None when it is
/// not a finite number. A lone decimal comma reads as a point, as FundaCAD 1's canonicalTyping, except before exactly
/// three digits, where "1,000" is refused rather than guessed.
pub fn parse_length(text: &str, unit: Unit) -> Option<f64> {
    let t = decimal_comma(text.trim())?;
    let t = t.as_str();
    let written = [("mm", 1.), ("cm", 10.), ("in", 25.4), ("\"", 25.4), ("m", 1000.)];
    let (num, factor) =
        written.iter().find_map(|(u, f)| t.strip_suffix(u).map(|n| (n, *f))).unwrap_or((t, unit.factor()));
    num.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v * factor)
}

fn decimal_comma(t: &str) -> Option<String> {
    let Some(at) = t.find(',') else { return Some(t.to_owned()) };
    if t.contains('.') || t.rfind(',') != Some(at) {
        return None;
    }
    let (whole, rest) = (&t[..at], &t[at + 1..]);
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if !whole.ends_with(|c: char| c.is_ascii_digit()) || digits == 0 || digits == 3 {
        return None;
    }
    Some(format!("{whole}.{rest}"))
}

pub fn current() -> Unit {
    Unit::parse(settings::read::<String>(KEY).as_deref())
}

pub fn set(u: Unit, cx: &mut App) {
    settings::write(KEY, &u.id());
    cx.refresh_windows();
}
