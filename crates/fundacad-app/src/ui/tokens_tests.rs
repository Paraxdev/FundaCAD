use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::{palette, Settings, ThemeState};
use std::prelude::v1::test;

pub fn theme(id: &str) -> Theme {
    ThemeState::build(&Settings { choice: id.into(), ..Default::default() }, Default::default(), &[])
}

#[test]
fn scale_tokens_match_fc1() {
    assert_eq!([R_XS, R_SM, R_MD, R_LG, R_PILL], [6., 8., 12., 16., 999.]);
    assert_eq!([S_0, S_1, S_2, S_3, S_4, S_5, S_6, S_7], [2., 4., 8., 12., 16., 20., 28., 36.]);
    assert_eq!([FLOAT_RADIUS, FLOAT_TILE_RADIUS, FLOAT_CHIP_RADIUS], [28., 24., 14.]);
    assert_eq!([FLOAT_GAP, RAIL_TILE], [12., 40.]);
    assert_eq!([Z_FLOAT, Z_POPOVER, Z_MENU, Z_MODAL, Z_GUIDE, Z_TOAST], [20, 200, 3000, 4000, 4500, 5000]);
    assert_eq!(T_FAST.as_millis(), 110);
    assert_eq!(T_MED.as_millis(), 160);
    assert_eq!(FLOAT_BLUR.radius, 24.);
}

#[test]
fn class_sizes_match_fc1() {
    assert_eq!([FS_10_5, FS_11, FS_12, FS_12_5, FS_13, FS_14, FS_18], [10.5, 11., 12., 12.5, 13., 14., 18.]);
    assert_eq!([ICON_BTN, CARD_BTN, PREF_CONTROL], [40., 28., 30.]);
    assert_eq!([FT_SWITCH_W, FT_SWITCH_H, FT_KNOB], [36., 20., 14.]);
    assert_eq!([PARAM_SWITCH_W, PARAM_SWITCH_H, PARAM_KNOB], [30., 17., 13.]);
    assert_eq!([DISABLED, DISABLED_ICON, DISABLED_SELECT, DISABLED_SWITCH], [0.45, 0.38, 0.5, 0.55]);
    assert_eq!([FOCUS_GAP, FOCUS_RING, FIELD_RING], [2., 4., 3.]);
}

#[test]
fn derived_colours_follow_the_palette() {
    let t = theme(palette::NOIR_ID);
    assert_eq!(t.accent_glow(), t.accent.alpha(0.35));
    assert_eq!(t.float_line(), Rgb::WHITE.alpha(0.09));
    assert_eq!(t.edge_hover(), Rgb::hex(0x3d4452));
    let light = theme(palette::LIGHT_ID);
    assert_eq!(light.float_line(), light.text.alpha(0.09));
}

#[test]
fn css_shadow_halves_the_blur() {
    let s = css_shadow(0., 8., 22., -10., Rgb::BLACK);
    assert_eq!(s.blur_radius, gpui::px(11.));
    assert_eq!(s.spread_radius, gpui::px(-10.));
}
