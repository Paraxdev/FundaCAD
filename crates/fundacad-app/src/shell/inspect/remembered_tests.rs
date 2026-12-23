use serde_json::json;

use super::{read, write, KEY};
use crate::settings;
use crate::shell::inspect::Prefs;

fn all(p: &Prefs) -> (String, f64, f64, f64, &'static str, [f64; 3]) {
    let f = &p.filament;
    (f.material.clone(), f.custom_density, f.infill_pct, f.wall_mm, p.bed, p.custom_bed)
}

#[test]
fn a_written_estimate_is_read_back_whole() {
    let mut p = Prefs::default();
    p.filament.material = "custom".into();
    p.filament.custom_density = 2.71;
    p.filament.infill_pct = 35.;
    p.filament.wall_mm = 1.6;
    p.bed = "custom";
    p.custom_bed = [310., 290., 405.];
    write(&p);
    assert_eq!(all(&read()), ("custom".into(), 2.71, 35., 1.6, "custom", [310., 290., 405.]));
}

#[test]
fn a_bad_field_falls_back_alone() {
    settings::write(
        KEY,
        &json!({"material": "petg", "customDensity": -1.0, "infillPct": 101, "wallMm": "2",
                "bed": "999", "customBed": [300, 9, 400]}),
    );
    assert_eq!(all(&read()), ("petg".into(), 1.24, 20., 0.8, "256", [300., 220., 400.]));
    settings::write(KEY, &json!({"material": "wood", "infillPct": 100, "wallMm": 0, "bed": "300", "customBed": 7}));
    assert_eq!(all(&read()), ("pla".into(), 1.24, 100., 0., "300", [220., 220., 250.]));
    settings::write(KEY, &"not an object");
    assert_eq!(all(&read()), all(&Prefs::default()));
}
