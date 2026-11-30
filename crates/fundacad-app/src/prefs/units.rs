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

    pub fn area(self, mm2: f64) -> f64 {
        mm2 / self.factor().powi(2)
    }

    pub fn volume(self, mm3: f64) -> f64 {
        mm3 / self.factor().powi(3)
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

/// A typed length in mm: a number in `unit`, or one with its own unit written after it, as "4 in". None when it is
/// not a finite number.
pub fn parse_length(text: &str, unit: Unit) -> Option<f64> {
    let t = text.trim();
    let written = [("mm", 1.), ("cm", 10.), ("in", 25.4), ("\"", 25.4), ("m", 1000.)];
    let (num, factor) =
        written.iter().find_map(|(u, f)| t.strip_suffix(u).map(|n| (n, *f))).unwrap_or((t, unit.factor()));
    num.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v * factor)
}

pub fn current() -> Unit {
    Unit::parse(settings::read::<String>(KEY).as_deref())
}

pub fn set(u: Unit, cx: &mut App) {
    settings::write(KEY, &u.id());
    cx.refresh_windows();
}
