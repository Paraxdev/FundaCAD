use super::reader::*;

// Real ids, read off this developer's machine with a hidapi enumeration probe.
const SPACENAV: u16 = 0x046d; // 046d:c626 "SpaceNavigator", enumerates usage 1/8
const LOGI: u16 = 0x046d; // ...the SAME vendor id as every Logitech mouse
const CONNEXION: u16 = 0x256f;
const UNKNOWN: u16 = 0x3367;

#[test]
fn multi_axis_is_preferred_over_everything() {
    let spacenav = rank(SPACENAV, 0x01, 0x08).unwrap();
    assert!(spacenav > rank(LOGI, 0x00, 0x00).unwrap());
    assert!(spacenav > UNPROVEN, "a declared 6DOF device needs no further proof");
}

// Vendor 0x046d is Logitech's, so a plain vendor match could feed a mouse's reports through as 6DOF.
#[test]
fn logitech_mouse_and_keyboard_are_never_opened() {
    assert_eq!(rank(LOGI, 0x01, 0x02), None, "a Logitech mouse");
    assert_eq!(rank(LOGI, 0x01, 0x06), None, "a Logitech keyboard");
}

// A collection that says it is not 6DOF has nothing to fall back for, so it must not be opened.
#[test]
fn a_known_non_multi_axis_usage_is_rejected_even_from_our_vendors() {
    assert_eq!(rank(LOGI, 0xff00, 0x01), None, "Logitech HID++ collection");
    assert_eq!(rank(CONNEXION, 0xff00, 0x01), None, "3Dconnexion vendor collection");
    assert_eq!(rank(LOGI, 0x0c, 0x01), None, "consumer control collection");
}

// Ranking, not filtering: a model whose product id we never listed must still
// work, or we'd regress testers with a SpaceMouse Pro/Enterprise/Wireless.
#[test]
fn an_unknown_vendors_3d_mouse_is_still_accepted() {
    assert!(rank(UNKNOWN, 0x01, 0x08).is_some());
}

// Without usage info the vendor fallback stays, but only as UNPROVEN, for stream() to check against the descriptor.
#[test]
fn vendor_match_survives_when_usage_is_unpopulated() {
    assert_eq!(rank(CONNEXION, 0x00, 0x00), Some(UNPROVEN));
    assert_eq!(rank(UNKNOWN, 0x00, 0x00), None);
}

#[test]
fn unrelated_hardware_is_ignored() {
    assert_eq!(rank(0x1b1c, 0x0c, 0x01), None, "Corsair consumer control");
    assert_eq!(rank(0x3434, 0x01, 0x06), None, "Keychron keyboard");
}

// When enumeration gives no usage, the device's own report descriptor decides.

// Generic Desktop / Multi-axis Controller, the opening of every 3D mouse's
// descriptor.
const SPACEMOUSE_DESC: &[u8] = &[
    0x05, 0x01, // Usage Page (Generic Desktop)
    0x09, 0x08, // Usage (Multi-axis Controller)
    0xa1, 0x01, // Collection (Application)
    0xa1, 0x00, //   Collection (Physical)
    0x85, 0x01, //     Report ID (1)
    0x09, 0x30, //     Usage (X)
    0x09, 0x31, //     Usage (Y)
    0xc0, 0xc0,
];

// A bog-standard boot mouse, what an MX Anywhere 3s presents.
const MOUSE_DESC: &[u8] = &[
    0x05, 0x01, // Usage Page (Generic Desktop)
    0x09, 0x02, // Usage (Mouse)
    0xa1, 0x01, // Collection (Application)
    0x09, 0x01, //   Usage (Pointer)
    0xa1, 0x00, //   Collection (Physical)
    0x05, 0x09, //     Usage Page (Button)
    0x19, 0x01, //     Usage Minimum (1)
    0x29, 0x03, //     Usage Maximum (3)
    0x05, 0x01, //     Usage Page (Generic Desktop)
    0x09, 0x30, //     Usage (X)
    0x09, 0x31, //     Usage (Y)
    0x09, 0x38, //     Usage (Wheel)
    0xc0, 0xc0,
];

#[test]
fn a_3d_mouse_descriptor_is_recognised() {
    assert!(declares_multi_axis(SPACEMOUSE_DESC));
}

#[test]
fn a_mouse_descriptor_is_not() {
    assert!(!declares_multi_axis(MOUSE_DESC));
}

// Usage 0x08 is Multi-axis only under Generic Desktop; under the Button page it is button 8.
#[test]
fn usage_8_on_another_page_is_not_multi_axis() {
    assert!(!declares_multi_axis(&[0x05, 0x09, 0x09, 0x08]));
}

// A 4-byte usage carries its own page in the high half and ignores the
// current one.
#[test]
fn an_extended_usage_carries_its_own_page() {
    assert!(declares_multi_axis(&[0x0b, 0x08, 0x00, 0x01, 0x00]));
    assert!(!declares_multi_axis(&[0x0b, 0x08, 0x00, 0x09, 0x00]));
}

// Never guess from a descriptor we could not read to the end.
#[test]
fn a_truncated_descriptor_proves_nothing() {
    assert!(!declares_multi_axis(&[0x05]));
    assert!(!declares_multi_axis(&[0x05, 0x01, 0x09]));
    assert!(!declares_multi_axis(&[]));
    assert!(!declares_multi_axis(&[0xfe])); // long item with no length byte
}

// The size field encodes 4 bytes as 3; reading it literally would desync the
// walk and miss everything after the first long value.
#[test]
fn a_four_byte_item_does_not_desync_the_walk() {
    let desc = &[
        0x27, 0xff, 0xff, 0x00, 0x00, // Logical Maximum, 4 bytes
        0x05, 0x01, 0x09, 0x08, // ...then the usage that matters
    ];
    assert!(declares_multi_axis(desc));
}

#[test]
fn the_flatpak_hint_wins_over_the_daemon_hint() {
    assert_eq!(blocked_hint(true, Some(Hint::Absent)), Some(Hint::Flatpak));
    assert_eq!(blocked_hint(true, None), Some(Hint::Flatpak));
}

#[test]
fn outside_the_flatpak_the_daemon_hint_stays() {
    assert_eq!(blocked_hint(false, Some(Hint::Refused)), Some(Hint::Refused));
    assert_eq!(blocked_hint(false, None), None);
}

#[test]
fn a_report_1_carries_translation_and_rotation_when_long_enough() {
    let (mut t, mut r) = ([0f32; 3], [0f32; 3]);
    let report = [1u8, 10, 0, 0xf6, 0xff, 0, 1, 5, 0, 6, 0, 7, 0];
    assert_eq!(decode(&report, &mut t, &mut r), Some(Ok(())));
    assert_eq!(t, [10.0, -10.0, 256.0]);
    assert_eq!(r, [5.0, 6.0, 7.0]);
}

#[test]
fn older_devices_send_rotation_in_report_2_and_keep_the_translation() {
    let (mut t, mut r) = ([1.0, 2.0, 3.0], [0f32; 3]);
    assert_eq!(decode(&[2, 4, 0, 5, 0, 6, 0], &mut t, &mut r), Some(Ok(())));
    assert_eq!((t, r), ([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]));
}

#[test]
fn report_3_is_the_button_mask() {
    let (mut t, mut r) = ([0f32; 3], [0f32; 3]);
    assert_eq!(decode(&[3, 0b10, 1], &mut t, &mut r), Some(Err(0b1_0000_0010)));
    assert_eq!(decode(&[9, 1, 2], &mut t, &mut r), None);
}

#[test]
fn a_button_tapped_between_frames_stays_latched_until_taken() {
    let h: Handle = Default::default();
    set_buttons(&h, 1);
    set_buttons(&h, 0);
    set_buttons(&h, 2);
    let s = lock(&h);
    assert_eq!((s.mask, s.pressed), (2, 3));
}
