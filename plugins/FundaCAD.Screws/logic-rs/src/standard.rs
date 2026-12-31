//! Standard thread dimensions and meridian profiles shared with the host's native thread editor.
//! The document keeps the resolved outline and pitch so a build never needs a running plugin.

use serde_json::Value;
use std::sync::OnceLock;

const INCH: f64 = 25.4;
const H60: f64 = 0.866_025_403_784_438_6;
const DATA: &str = include_str!("../../assets/catalogue/threads.json");

pub struct Size {
    pub system: &'static str,
    pub size: String,
    pub designation: String,
    pub d: f64,
    pub pitch: f64,
    pub tap: f64,
    fine: bool,
    allowance: f64,
}

pub const SYSTEMS: [&str; 5] = ["iso", "unc", "unf", "tr", "acme"];

pub fn choices() -> &'static [Size] {
    static ALL: OnceLock<Vec<Size>> = OnceLock::new();
    ALL.get_or_init(|| {
        let table: Value = serde_json::from_str(DATA).expect("Fasteners thread catalog");
        let mut out = Vec::new();
        for system in SYSTEMS {
            let (key, main, other, inch) = match system {
                "iso" => ("metric", "coarse", "fine", false),
                "unc" | "unf" => ("inch", system, "", true),
                "tr" => ("trapezoidal", "pitch", "other", false),
                _ => ("acme", "tpi", "", true),
            };
            for (size, row) in table[key]["sizes"].as_object().expect("standard sizes") {
                let d = row["d"].as_f64().unwrap() * if inch { INCH } else { 1. };
                let pitches = row[main]
                    .as_f64()
                    .into_iter()
                    .chain(row[other].as_array().into_iter().flatten().filter_map(Value::as_f64));
                for (i, n) in pitches.enumerate() {
                    let pitch = if inch { INCH / n } else { n };
                    let fine = i > 0 || system == "unf";
                    let designation = match system {
                        "iso" if !fine => size.clone(),
                        "iso" | "tr" => format!("{size}x{n}"),
                        _ => format!("{size}-{n} {}", system.to_ascii_uppercase()),
                    };
                    let tap = match system {
                        "iso" if !fine => table["holes"][size]["tap"].as_f64().unwrap_or(d - pitch),
                        "unc" | "unf" => d - 1.25 * H60 * pitch,
                        _ => d - pitch,
                    };
                    let allowance = match system {
                        "tr" => table[key]["ac"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|pair| pitch <= pair[0].as_f64().unwrap() + 1e-9)
                            .and_then(|pair| pair[1].as_f64())
                            .expect("trapezoidal crest clearance"),
                        "acme" => 0.254,
                        _ => 0.,
                    };
                    out.push(Size {
                        system,
                        size: size.clone(),
                        designation,
                        d,
                        pitch,
                        fine,
                        allowance,
                        tap: (tap * 1000.).round() / 1000.,
                    });
                }
            }
        }
        out.sort_by(|a, b| a.d.total_cmp(&b.d).then(b.pitch.total_cmp(&a.pitch)));
        out
    })
}

/// Break ties in favor of a tap drill over nominal, coarse over fine, then ISO before inch.
pub fn nearest(diameter: f64, external: bool, system: Option<&str>) -> Option<(&'static Size, bool)> {
    let order = |s: &Size| SYSTEMS.iter().position(|k| *k == s.system).unwrap();
    choices()
        .iter()
        .filter(|s| system.map_or(order(s) < 3, |key| key == s.system))
        .flat_map(|s| [(s, false), (s, true)])
        .filter(|(_, tap)| !external || !tap)
        .min_by_key(|(s, tap)| {
            let off = diameter - if *tap { s.tap } else { s.d };
            ((off.abs() * 1e6).round() as u64, !tap, s.fine, order(s))
        })
}

impl Size {
    /// Each point is [depth into the material, distance along the axis]. Overlap the face
    /// just enough for the boolean while keeping the open ends narrower than one pitch.
    pub fn profile(&self, external: bool, tap: bool) -> ([[f64; 2]; 4], &'static str) {
        let p = self.pitch;
        let (h, width, degrees): (f64, f64, f64) = match self.system {
            "tr" => (0.5 * p + self.allowance, 0.634 * p, 15.),
            "acme" => (0.5 * p + self.allowance, 0.6293 * p, 14.5),
            _ if external => (17. / 24. * H60 * p, 0.875 * p, 30.),
            _ => (5. / 8. * H60 * p, 0.75 * p, 30.),
        };
        let slope = degrees.to_radians().tan();
        let floor = width / 2. - h * slope;
        let (sign, base, tip, cap, operation) = if external || tap {
            (1., width / 2., floor, 0.48 * p, "cut")
        } else {
            // A nominal bore needs the tooth between two grooves added back.
            (-1., p / 2. - floor, (p - width) / 2., 0.49 * p, "join")
        };
        let overlap = (0.15 * h).min((cap - base) / slope).max(0.);
        let out = base + overlap * slope;
        let profile = [[-sign * overlap, -out], [sign * h, -tip], [sign * h, tip], [-sign * overlap, out]];
        (profile.map(|pt| pt.map(|v| (v * 1e5).round() / 1e5 + 0.)), operation)
    }
}
