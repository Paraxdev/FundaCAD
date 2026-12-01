use super::table::*;

const NONE: Mods = Mods { shift: false, ctrl: false, alt: false };
const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false };
const CTRL: Mods = Mods { shift: false, ctrl: true, alt: false };
const ALT: Mods = Mods { shift: false, ctrl: false, alt: true };

fn does(p: Preset, b: Button, m: Mods) -> Option<Does> {
    lookup(&table(p), b, m)
}

#[test]
fn the_default_preset_orbits_on_right_and_pans_on_shift_right_or_middle() {
    assert_eq!(does(Preset::Right, Button::Right, NONE), Some(Does::Orbit));
    assert_eq!(does(Preset::Right, Button::Right, SHIFT), Some(Does::Pan));
    assert_eq!(does(Preset::Right, Button::Middle, NONE), Some(Does::Pan));
    assert_eq!(does(Preset::Right, Button::Left, ALT), None);
}

#[test]
fn the_middle_presets_swap_which_modifier_pans_and_zooms() {
    assert_eq!(does(Preset::MiddleShift, Button::Middle, NONE), Some(Does::Orbit));
    assert_eq!(does(Preset::MiddleShift, Button::Middle, SHIFT), Some(Does::Pan));
    assert_eq!(does(Preset::MiddleShift, Button::Middle, CTRL), Some(Does::Zoom));
    assert_eq!(does(Preset::MiddleCtrl, Button::Middle, CTRL), Some(Does::Pan));
    assert_eq!(does(Preset::MiddleCtrl, Button::Middle, SHIFT), Some(Does::Zoom));
    assert_eq!(does(Preset::MiddleCtrl, Button::Right, NONE), None, "the right button keeps only its menu");
}

#[test]
fn alt_left_navigates_and_the_left_alone_still_selects() {
    assert_eq!(does(Preset::AltLeft, Button::Left, ALT), Some(Does::Orbit));
    assert_eq!(does(Preset::AltLeft, Button::Left, Mods { shift: true, alt: true, ctrl: false }), Some(Does::Pan));
    assert_eq!(does(Preset::AltLeft, Button::Left, Mods { ctrl: true, alt: true, shift: false }), Some(Does::Zoom));
    assert_eq!(does(Preset::AltLeft, Button::Left, NONE), None);
    assert_eq!(does(Preset::AltLeft, Button::Right, NONE), Some(Does::Orbit));
}

#[test]
fn every_preset_leaves_the_plain_left_button_to_select() {
    for p in Preset::ALL {
        assert_eq!(does(p, Button::Left, NONE), None, "{p:?}");
        assert_eq!(does(p, Button::Left, SHIFT), None, "{p:?}");
    }
}

#[test]
fn a_stored_preset_that_is_not_known_is_the_default() {
    assert_eq!(Preset::parse(Some("middle-ctrl")), Preset::MiddleCtrl);
    assert_eq!(Preset::parse(Some("left")), Preset::Right);
    assert_eq!(Preset::parse(None), Preset::Right);
}

#[test]
fn the_alt_right_trigger_goes_before_the_orbit() {
    let (t, taken) = table_for(Preset::Right, true, RadialDrag::AltRight);
    assert_eq!(taken, None);
    assert_eq!(lookup(&t, Button::Right, ALT), Some(Does::Gesture));
    assert_eq!(lookup(&t, Button::Right, NONE), Some(Does::Orbit));
}

#[test]
fn the_trigger_stays_out_while_the_radial_menu_is_off_or_on_its_key_only() {
    for d in RadialDrag::ALL {
        let (t, taken) = table_for(Preset::Right, false, d);
        assert_eq!((t, taken), (table(Preset::Right), None));
    }
    assert_eq!(table_for(Preset::AltLeft, true, RadialDrag::None), (table(Preset::AltLeft), None));
}

#[test]
fn a_trigger_on_a_drag_the_preset_uses_is_refused_with_why() {
    let (t, taken) = table_for(Preset::Right, true, RadialDrag::Right);
    assert_eq!(taken, Some(Taken { button: "right", action: "orbit" }));
    assert_eq!(lookup(&t, Button::Right, NONE), Some(Does::Orbit));
    let (_, taken) = table_for(Preset::Right, true, RadialDrag::Middle);
    assert_eq!(taken, Some(Taken { button: "middle", action: "pan" }));
    let (_, taken) = table_for(Preset::MiddleShift, true, RadialDrag::Middle);
    assert_eq!(taken, Some(Taken { button: "middle", action: "orbit" }));
}

#[test]
fn a_middle_preset_frees_the_right_drag_for_the_ring_and_keeps_its_menu_click() {
    let (t, taken) = table_for(Preset::MiddleShift, true, RadialDrag::Right);
    assert_eq!(taken, None);
    assert_eq!(lookup(&t, Button::Right, NONE), Some(Does::Gesture));
    assert_eq!(lookup(&t, Button::Middle, NONE), Some(Does::Orbit));
}
