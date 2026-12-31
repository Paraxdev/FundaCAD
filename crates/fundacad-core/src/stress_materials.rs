//! The materials a stress study can pick, for the engine, the app and the MCP tool alike. Typical room temperature
//! figures from public data sheets and handbooks, `source` naming where each row's came from.

/// How a part is made, which decides the materials to pick from and how the part gives way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Made {
    /// Printed in layers of melted plastic.
    Printed,
    /// Printed in resin that light cures.
    Resin,
    /// Molded or machined from solid plastic.
    Molded,
    Metal,
}

impl Made {
    pub const ALL: [Made; 4] = [Made::Printed, Made::Resin, Made::Molded, Made::Metal];

    /// How a request and a saved study spell it.
    pub fn word(self) -> &'static str {
        match self {
            Made::Printed => "printed",
            Made::Resin => "resin",
            Made::Molded => "molded",
            Made::Metal => "metal",
        }
    }

    pub fn of(word: &str) -> Option<Made> {
        Made::ALL.into_iter().find(|m| m.word() == word)
    }
}

/// How a printed part does across its layers, as shares of what it does along them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layers {
    pub strength: f64,
    pub stiffness: f64,
}

/// For a plastic nobody measured across its layers, about the middle of the ones below that were.
pub const TYPICAL_LAYERS: Layers = Layers { strength: 0.5, stiffness: 0.9 };

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StressMaterial {
    pub name: &'static str,
    pub also: &'static [&'static str],
    pub made: &'static [Made],
    /// Young's modulus, MPa.
    pub e: f64,
    /// Poisson's ratio.
    pub nu: f64,
    /// The stress it holds, MPa, its yield strength or for a brittle one its tensile strength. None for a rubbery
    /// one, which bends out of the way long before it breaks.
    pub strength: Option<f64>,
    /// g/cm3.
    pub density: f64,
    /// Elongation at break, %.
    pub elongation: f64,
    pub layers: Layers,
    pub source: &'static str,
}

/// Below this elongation at break, in %, a part snaps with no bend to warn of it.
pub const BRITTLE: f64 = 10.0;

const BOTH: &[Made] = &[Made::Printed, Made::Molded];

pub const MATERIALS: [StressMaterial; 17] = [
    StressMaterial {
        name: "PLA",
        also: &[],
        made: &[Made::Printed],
        e: 3500.0,
        nu: 0.36,
        strength: Some(50.0),
        density: 1.24,
        elongation: 6.0,
        layers: Layers { strength: 0.63, stiffness: 0.94 },
        source: "NatureWorks Ingeo 4043D data sheet (elongation, density), UltiMaker PLA TDS v5.00 (across the layers)",
    },
    StressMaterial {
        name: "PETG",
        also: &[],
        made: BOTH,
        e: 2100.0,
        nu: 0.38,
        strength: Some(50.0),
        density: 1.27,
        elongation: 130.0,
        layers: Layers { strength: 0.41, stiffness: 0.88 },
        source: "Eastman Eastar 6763 data sheet, UltiMaker PETG TDS v1.00 (across the layers)",
    },
    StressMaterial {
        name: "ABS",
        also: &[],
        made: BOTH,
        e: 2200.0,
        nu: 0.35,
        strength: Some(40.0),
        density: 1.04,
        elongation: 49.0,
        layers: Layers { strength: 0.5, stiffness: 0.87 },
        source: "Ensinger TECARAN ABS data sheet (elongation), UltiMaker ABS TDS v5.00 (across the layers)",
    },
    StressMaterial {
        name: "ASA",
        also: &[],
        made: BOTH,
        e: 2200.0,
        nu: 0.35,
        strength: Some(45.0),
        density: 1.07,
        elongation: 25.0,
        layers: TYPICAL_LAYERS,
        source: "3D4Makers ASA data sheet (elongation), across the layers as typical",
    },
    StressMaterial {
        name: "PA12 nylon",
        also: &["PA12", "nylon", "PA"],
        made: BOTH,
        e: 1700.0,
        nu: 0.40,
        strength: Some(45.0),
        density: 1.01,
        elongation: 200.0,
        layers: Layers { strength: 0.36, stiffness: 0.99 },
        source: "Ensinger TECAMID 12 data sheet (elongation), UltiMaker Nylon TDS v5.00 (across the layers)",
    },
    StressMaterial {
        name: "PC",
        also: &["polycarbonate"],
        made: BOTH,
        e: 2400.0,
        nu: 0.37,
        strength: Some(60.0),
        density: 1.20,
        elongation: 90.0,
        layers: Layers { strength: 0.47, stiffness: 0.94 },
        source: "Ensinger TECANAT data sheet (elongation), UltiMaker PC TDS v5.00 (across the layers)",
    },
    StressMaterial {
        name: "PP",
        also: &["polypropylene"],
        made: BOTH,
        e: 1400.0,
        nu: 0.42,
        strength: Some(32.0),
        density: 0.90,
        elongation: 90.0,
        layers: TYPICAL_LAYERS,
        source: "Ensinger TECAFINE PP data sheet, MIT 3.91 properties table (Poisson's ratio, elongation)",
    },
    StressMaterial {
        name: "POM",
        also: &["acetal", "polyoxymethylene"],
        made: &[Made::Molded],
        e: 2800.0,
        nu: 0.35,
        strength: Some(67.0),
        density: 1.41,
        elongation: 32.0,
        layers: TYPICAL_LAYERS,
        source: "Ensinger TECAFORM AH data sheet, DuPont Delrin Design Guide Module III (Poisson's ratio)",
    },
    StressMaterial {
        name: "TPU 95A",
        also: &["TPU"],
        made: BOTH,
        e: 67.0,
        nu: 0.48,
        strength: None,
        density: 1.22,
        elongation: 580.0,
        layers: Layers { strength: 0.5, stiffness: 0.84 },
        source: "UltiMaker TPU 95A TDS v5.00, Engineering ToolBox (Poisson's ratio of rubber)",
    },
    StressMaterial {
        name: "standard resin",
        also: &["resin"],
        made: &[Made::Resin],
        e: 2800.0,
        nu: 0.41,
        strength: Some(65.0),
        density: 1.15,
        elongation: 6.2,
        layers: TYPICAL_LAYERS,
        source: "Formlabs Clear FLGPCL03 data sheet, post cured, Somos WaterShed data sheet (Poisson's ratio)",
    },
    StressMaterial {
        name: "tough resin",
        also: &[],
        made: &[Made::Resin],
        e: 2200.0,
        nu: 0.41,
        strength: Some(46.0),
        density: 1.20,
        elongation: 48.0,
        layers: TYPICAL_LAYERS,
        source: "Formlabs Tough 2000 data sheet, post cured, Somos WaterShed data sheet (Poisson's ratio)",
    },
    StressMaterial {
        name: "ABS-like resin",
        also: &[],
        made: &[Made::Resin],
        e: 1020.0,
        nu: 0.41,
        strength: Some(34.0),
        density: 1.19,
        elongation: 20.0,
        layers: TYPICAL_LAYERS,
        source: "SUNLU ABS-Like resin data sheet, Somos WaterShed data sheet (Poisson's ratio)",
    },
    StressMaterial {
        name: "flexible resin",
        also: &[],
        made: &[Made::Resin],
        e: 5.8,
        nu: 0.48,
        strength: None,
        density: 1.09,
        elongation: 230.0,
        layers: TYPICAL_LAYERS,
        source:
            "Formlabs Flexible 80A data sheet, stress at 50 % stretch, Engineering ToolBox (Poisson's ratio of rubber)",
    },
    StressMaterial {
        name: "steel S235",
        also: &["steel", "S235"],
        made: &[Made::Metal],
        e: 210000.0,
        nu: 0.30,
        strength: Some(235.0),
        density: 7.85,
        elongation: 26.0,
        layers: TYPICAL_LAYERS,
        source: "EN 10025-2",
    },
    StressMaterial {
        name: "stainless steel 304",
        also: &["stainless steel", "stainless", "304", "1.4301"],
        made: &[Made::Metal],
        e: 193000.0,
        nu: 0.305,
        strength: Some(210.0),
        density: 8.00,
        elongation: 45.0,
        layers: TYPICAL_LAYERS,
        source: "Aalco 1.4301 data sheet (EN 10088-2 plate), Engineering ToolBox (Poisson's ratio)",
    },
    StressMaterial {
        name: "aluminum 6061-T6",
        also: &["aluminum", "aluminium", "aluminium 6061-T6", "6061", "6061-T6"],
        made: &[Made::Metal],
        e: 69000.0,
        nu: 0.33,
        strength: Some(275.0),
        density: 2.70,
        elongation: 12.0,
        layers: TYPICAL_LAYERS,
        source: "Smith Metal 6061 data sheet",
    },
    StressMaterial {
        name: "brass CW614N",
        also: &["brass", "CW614N"],
        made: &[Made::Metal],
        e: 97000.0,
        nu: 0.33,
        strength: Some(230.0),
        density: 8.47,
        elongation: 20.0,
        layers: TYPICAL_LAYERS,
        source: "Aalco CW614N data sheet, MIT 3.91 properties table (Poisson's ratio)",
    },
];

/// The material called `name`, ignoring case and taking its other spellings.
pub fn find(name: &str) -> Option<&'static StressMaterial> {
    let same = |n: &str| n.eq_ignore_ascii_case(name.trim());
    MATERIALS.iter().find(|m| same(m.name) || m.also.iter().any(|a| same(a)))
}

pub fn made_as(made: Made) -> impl Iterator<Item = &'static StressMaterial> {
    MATERIALS.iter().filter(move |m| m.made.contains(&made))
}

#[cfg(test)]
#[path = "stress_materials_tests.rs"]
mod tests;
