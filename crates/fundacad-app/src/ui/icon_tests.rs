use gpui::Hsla;

use super::{accent_ink, accent_path};
use crate::theme::Rgb;

const ACCENT: Rgb = Rgb::hex(0x4bf9bc);
const ON_ACCENT: Rgb = Rgb::hex(0x00140d);

#[test]
fn the_accent_layer_sits_beside_the_icon() {
    assert_eq!(accent_path("icons/forge/extrude.svg").as_deref(), Some("icons/forge/extrude.accent.svg"));
    assert_eq!(accent_path("icons/forge/extrude"), None);
}

#[test]
fn a_neutral_ink_takes_the_accent_at_its_own_alpha() {
    let ink = Hsla { a: 0.5, ..Hsla::from(Rgb::hex(0xf6f0e4)) };
    let got = accent_ink(ink, ACCENT, ON_ACCENT);
    assert_eq!(got, Hsla { a: 0.5, ..Hsla::from(ACCENT) });
    let dark = accent_ink(Hsla::from(Rgb::hex(0x1b1826)), ACCENT, ON_ACCENT);
    assert_eq!(dark, Hsla::from(ACCENT));
}

#[test]
fn coloured_inks_and_the_ink_on_an_accent_fill_stay_whole() {
    for ink in [Rgb::hex(0x7dffd4), Rgb::hex(0xff5c6c), Rgb::hex(0xd2a83b), ON_ACCENT] {
        let ink = Hsla::from(ink);
        assert_eq!(accent_ink(ink, ACCENT, ON_ACCENT), ink);
    }
}
