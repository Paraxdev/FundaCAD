use super::*;

// Expected values are FC1's pickColor(accent, [DEFAULT_BODY, ground], "select", "edge") run under node.
#[test]
fn an_accent_that_already_clears_the_floor_is_kept() {
    assert_eq!(edge_select(0x1a3aa0, 0xf4f1ea), 0x1a3aa0);
    assert!(contrast_ratio(0x1a3aa0, DEFAULT_BODY) >= SELECT_FLOOR);
}

#[test]
fn an_accent_near_the_body_moves_its_lightness_until_it_clears() {
    assert_eq!(edge_select(0x5b8def, 0xf4f1ea), 0x234fac);
}

#[test]
fn an_accent_no_lightness_clears_on_both_unders_takes_the_best_seen() {
    let got: Vec<u32> = [(0x9a9ff0, 0x0b0912), (0xff7a3c, 0x17191f), (0x2a2f9a, 0x0b0912)]
        .iter()
        .map(|&(a, g)| edge_select(a, g))
        .collect();
    assert_eq!(got, vec![0x50509c, 0xa23e00, 0x414ebb]);
}

#[test]
fn a_grey_accent_stays_grey() {
    assert_eq!(edge_select(0x808080, 0x0b0912), 0x585858);
}
