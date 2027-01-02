use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use fundacad_spnav::evdev::*;

const SYN: [i32; 3] = [0, 0, 0];

/// The events as a 64 bit kernel writes them, with a time nothing here reads.
fn bytes(events: &[[i32; 3]]) -> Vec<u8> {
    let mut out = Vec::new();
    for [kind, code, value] in events {
        out.extend([0xa5; EVENT_BYTES - 8]);
        out.extend((*kind as u16).to_ne_bytes());
        out.extend((*code as u16).to_ne_bytes());
        out.extend(value.to_ne_bytes());
    }
    out
}

fn motion(axes: [i16; 6]) -> Vec<u8> {
    [vec![1], axes.iter().flat_map(|a| a.to_le_bytes()).collect()].concat()
}

fn all(p: &mut Puck) -> Vec<Vec<u8>> {
    std::iter::from_fn(|| p.report()).collect()
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
#[cfg(all(target_pointer_width = "64", target_endian = "little"))]
fn a_frame_of_a_64_bit_kernel_reads_byte_for_byte() {
    #[rustfmt::skip]
    let frame: [u8; 96] = [
        0x42, 0x1b, 0x05, 0x69, 0, 0, 0, 0, 0x10, 0xa4, 0x07, 0, 0, 0, 0, 0, 0x03, 0, 0x00, 0, 0x5e, 0x01, 0, 0,
        0x42, 0x1b, 0x05, 0x69, 0, 0, 0, 0, 0x10, 0xa4, 0x07, 0, 0, 0, 0, 0, 0x03, 0, 0x05, 0, 0xf4, 0xff, 0xff, 0xff,
        0x42, 0x1b, 0x05, 0x69, 0, 0, 0, 0, 0x10, 0xa4, 0x07, 0, 0, 0, 0, 0, 0x01, 0, 0x01, 0x01, 1, 0, 0, 0,
        0x42, 0x1b, 0x05, 0x69, 0, 0, 0, 0, 0x10, 0xa4, 0x07, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut p = Puck::new(false, [0; 6]);
    p.feed(&frame, Instant::now());
    assert_eq!(all(&mut p), [motion([350, 0, 0, 0, 0, -12]), vec![3, 0b10, 0, 0, 0]]);
}

#[test]
fn an_absolute_puck_keeps_the_axes_a_frame_leaves_out_and_is_told_again_while_held() {
    let (mut p, t) = (Puck::new(false, [0; 6]), Instant::now());
    p.feed(&bytes(&[[3, 0, 120], [3, 4, -7], SYN, [3, 0, 121]]), t);
    assert_eq!(all(&mut p), [motion([120, 0, 0, 0, -7, 0])], "a frame counts once it is whole");
    p.feed(&bytes(&[SYN]), t + ms(8));
    assert_eq!(all(&mut p), [motion([121, 0, 0, 0, -7, 0])]);
    p.quiet(t + ms(900));
    assert_eq!(all(&mut p), [motion([121, 0, 0, 0, -7, 0])]);
    p.feed(&bytes(&[[3, 0, 0], [3, 4, 0], SYN]), t + ms(910));
    assert_eq!(all(&mut p), [motion([0; 6])]);
    p.quiet(t + ms(2000));
    assert!(all(&mut p).is_empty() && !p.moving(), "at rest it says nothing");
}

#[test]
fn a_relative_puck_drops_to_zero_the_axes_it_stops_naming() {
    let (mut p, t) = (Puck::new(true, [0; 6]), Instant::now());
    p.feed(&bytes(&[[2, 0, 30], [2, 1, -40], SYN, [2, 5, 9], SYN]), t);
    assert_eq!(all(&mut p), [motion([30, -40, 0, 0, 0, 0]), motion([30, -40, 0, 0, 0, 9])]);
    p.feed(&bytes(&[[2, 1, -41], SYN]), t + ms(16));
    assert_eq!(all(&mut p), [motion([0, -41, 0, 0, 0, 9])], "turns come in reports of their own");
    p.feed(&bytes(&[[2, 1, -42], SYN]), t + REST);
    assert_eq!(all(&mut p), [motion([0, -42, 0, 0, 0, 0])], "the turn ended, the push goes on");
    p.quiet(t + REST + ms(30));
    assert!(all(&mut p).is_empty());
    p.quiet(t + REST * 2);
    assert_eq!(all(&mut p), [motion([0; 6])], "let go sends no event at all");
    p.quiet(t + REST * 3);
    assert!(all(&mut p).is_empty());
}

#[test]
fn buttons_press_release_and_ignore_repeats_and_keys_of_a_keyboard() {
    let (mut p, t) = (Puck::new(false, [0; 6]), Instant::now());
    p.feed(&bytes(&[[1, 0x100, 1], [1, 0x11f, 1], SYN, [1, 0x100, 2], SYN, [1, 30, 1], SYN, [1, 0x100, 0], SYN]), t);
    assert_eq!(all(&mut p), [vec![3, 1, 0, 0, 0x80], vec![3, 0, 0, 0, 0x80]]);
    p.feed(&bytes(&[[1, 0x121, 1], SYN]), t);
    assert_eq!(all(&mut p), [vec![3, 2, 0, 0, 0x80]]);
    let mut keys = [0u8; 96];
    (keys[3], keys[0x20], keys[0x23]) = (0xff, 0b101, 0x80);
    assert_eq!(held(&keys), 0b101 | 1 << 31);
}

#[test]
fn after_lost_events_the_state_is_read_anew() {
    let (mut p, t) = (Puck::new(false, [0; 6]), Instant::now());
    p.feed(&bytes(&[[3, 2, 50], [1, 0x101, 1], SYN]), t);
    all(&mut p);
    p.feed(&bytes(&[[3, 2, 60], [0, 3, 0], [3, 2, 70], [1, 0x101, 0], SYN]), t);
    assert!(p.stale() && all(&mut p).is_empty());
    p.set([0, 0, 4, 0, 0, 0], 0);
    assert_eq!(all(&mut p), [motion([0, 0, 4, 0, 0, 0]), vec![3, 0, 0, 0, 0]]);
    assert!(!p.stale());

    p.feed(&bytes(&[[3, 2, 0], [1, 0x100, 1], [0, 3, 0], SYN, [3, 2, 8], SYN]), t);
    assert!(p.stale() && all(&mut p).is_empty());
    p.set([0; 6], 1);
    assert_eq!(all(&mut p), [motion([0; 6]), vec![3, 1, 0, 0, 0]]);
}

#[test]
fn axes_count_from_their_middle_and_stay_inside_a_report() {
    let mut p = Puck::new(false, [512, 512, 0, 0, 0, 0]);
    p.set([512, 500, 0, 0, 0, 0], 0);
    assert_eq!(all(&mut p), [motion([0, -12, 0, 0, 0, 0])]);
    p.feed(&bytes(&[[3, 0, i32::MAX], [3, 1, i32::MIN], [3, 40, 5], [2, 2, 5], SYN]), Instant::now());
    assert_eq!(all(&mut p), [motion([32767, -32767, 0, 0, 0, 0])]);
}

fn device(sys: &Path, event: u32, id: [&str; 2], name: &str, caps: [&str; 3]) {
    let dir = sys.join(format!("event{event}/device"));
    std::fs::create_dir_all(dir.join("id")).unwrap();
    std::fs::create_dir_all(dir.join("capabilities")).unwrap();
    let files = [("id/vendor", id[0]), ("id/product", id[1]), ("name", name)];
    let caps = ["rel", "abs", "key"].iter().zip(caps).map(|(k, v)| (format!("capabilities/{k}"), v));
    for (file, text) in files.map(|(k, v)| (k.to_string(), v)).into_iter().chain(caps) {
        std::fs::write(dir.join(file), format!("{text}\n")).unwrap();
    }
}

#[test]
#[cfg(target_pointer_width = "64")]
fn only_six_axes_of_the_right_maker_make_a_3d_mouse() {
    let sys = std::env::temp_dir().join(format!("fundacad-evdev-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&sys);
    device(&sys, 12, ["256f", "c635"], "3Dconnexion SpaceMouse Compact", ["0", "3f", "3 0 0 0 0"]);
    device(&sys, 3, ["046d", "c626"], "3Dconnexion SpaceNavigator", ["3f", "0", "3 0 0 0 0"]);
    device(&sys, 4, ["046d", "c52b"], "Logitech USB Receiver Mouse", ["1943", "0", "ffff0000 0 0 0 0"]);
    device(&sys, 5, ["046d", "c21d"], "Logitech Gamepad F310", ["0", "3003f", "7cdb000000000000 0 0 0 0"]);
    device(&sys, 6, ["256f", "c651"], "3Dconnexion CadMouse", ["103", "0", "1f0000 0 0 0 0"]);
    device(&sys, 7, ["045e", "028e"], "Another pad", ["0", "3f", "0"]);
    std::fs::create_dir_all(sys.join("mouse0")).unwrap();
    let found = find(&sys);
    std::fs::remove_dir_all(&sys).unwrap();
    let node = |n: u32, name: &str, id, relative| Node {
        path: PathBuf::from(format!("/dev/input/event{n}")),
        name: name.into(),
        id,
        relative,
    };
    assert_eq!(
        found,
        [
            node(3, "3Dconnexion SpaceNavigator", (0x046d, 0xc626), true),
            node(12, "3Dconnexion SpaceMouse Compact", (0x256f, 0xc635), false),
        ]
    );
    assert!(find(&sys).is_empty(), "no such folder is no device");
}
