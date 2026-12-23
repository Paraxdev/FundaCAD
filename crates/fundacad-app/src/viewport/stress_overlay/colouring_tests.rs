use serde_json::json;

use super::{Colouring, Ramp, BANDS, BANDS_KEY, RAMP_KEY};
use crate::settings;

fn hex(c: [f32; 3]) -> String {
    c.map(|v| format!("{:02x}", (v * 255.).round() as u8)).concat()
}

fn plain(ramp: Ramp) -> Colouring {
    Colouring { ramp, bands: false }
}

#[test]
fn each_map_runs_between_its_own_ends() {
    let ends = |r| [0., 0.5, 1.].map(|t| hex(plain(r).at(t)));
    assert_eq!(ends(Ramp::Perceptual), ["440154", "21918c", "fde725"]);
    assert_eq!(ends(Ramp::Rainbow), ["0000ff", "00ff00", "ff0000"]);
    assert_eq!(ends(Ramp::Greyscale), ["262626", "8c8c8c", "f2f2f2"]);
    assert_eq!(hex(plain(Ramp::Rainbow).at(2.)), "ff0000");
    assert_eq!(hex(plain(Ramp::Rainbow).at(f64::NAN)), "0000ff");
}

#[test]
fn a_band_is_one_colour_up_to_its_edge() {
    let c = Colouring { ramp: Ramp::Rainbow, bands: true };
    assert_eq!(c.at(0.), c.at(0.1249));
    assert_ne!(c.at(0.1249), c.at(0.125));
    assert_eq!(c.at(0.875), c.at(1.));
    assert_eq!(c.colours(&[2., 7., 12.], 2., 12.), vec![c.at(0.), c.at(0.5), c.at(1.)]);
    assert_eq!(c.colours(&[3., 3.], 3., 3.), vec![c.at(0.); 2]);
}

#[test]
fn the_legend_shows_the_colours_the_model_takes() {
    for ramp in Ramp::ALL {
        for bands in [false, true] {
            let c = Colouring { ramp, bands };
            let pieces = c.legend();
            let n = pieces.len() as f64;
            for (i, [lo, hi]) in pieces.iter().enumerate() {
                let (a, b) = ((i as f64 + 0.001) / n, (i as f64 + 0.999) / n);
                for (got, t) in [(lo, a), (hi, b)] {
                    let want = c.at(t);
                    assert!((0..3).all(|k| (got[k] - want[k]).abs() < 0.01), "{ramp:?} {bands} {i} {got:?} {want:?}");
                }
            }
            assert_eq!(bands, pieces.len() == BANDS && pieces.iter().all(|[a, b]| a == b));
        }
    }
}

#[test]
fn the_look_is_remembered_and_a_bad_value_is_the_default() {
    assert_eq!(Colouring::saved(), plain(Ramp::Perceptual));
    Colouring { ramp: Ramp::Greyscale, bands: true }.save();
    assert_eq!(Colouring::saved(), Colouring { ramp: Ramp::Greyscale, bands: true });
    settings::write(RAMP_KEY, &"turbo");
    settings::write(BANDS_KEY, &json!("yes"));
    assert_eq!(Colouring::saved(), Colouring::default());
    settings::write(RAMP_KEY, &7);
    settings::write(BANDS_KEY, &true);
    assert_eq!(Colouring::saved(), Colouring { ramp: Ramp::Perceptual, bands: true });
}
