//! The display unit, FundaCAD 1's ui/units.ts: lengths are millimetres inside and shown in the unit picked here.

#[cfg(test)]
#[path = "units_tests.rs"]
mod tests;

use serde::{Deserialize, Serialize};

use crate::settings;

const KEY: &str = "unit";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    #[default]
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

    fn factor(self) -> f64 {
        match self {
            Unit::Mm => 1.,
            Unit::Cm => 10.,
            Unit::In => 25.4,
        }
    }
}

pub fn unit() -> Unit {
    settings::read(KEY).unwrap_or_default()
}

pub fn set_unit(u: Unit) {
    settings::write(KEY, &u);
}

pub use crate::prefs::units::display_round;

/// A length in millimetres as `40 mm`, `4 cm` or `1.57 in`.
pub fn fmt_length(mm: f64, u: Unit) -> String {
    format!("{} {}", display_round(mm / u.factor()), u.id())
}
