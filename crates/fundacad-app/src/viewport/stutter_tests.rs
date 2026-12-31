use super::*;

/// Moves for `seconds` at `ms` a frame, true once it was called slow.
fn moving(s: &mut Stutter, now: &mut Instant, seconds: f32, ms: f32) -> bool {
    (0..(seconds * 1000.0 / ms) as usize).any(|_| {
        s.drawn(false, *now);
        *now += Duration::from_secs_f32(ms / 1000.0);
        s.sample(ms, *now)
    })
}

/// A watch some seconds after the document opened.
fn watch() -> (Stutter, Instant) {
    let (mut s, mut now) = (Stutter::default(), Instant::now());
    s.drawn(true, now);
    now += CALM;
    (s, now)
}

#[test]
fn seconds_of_slow_moving_are_slow_and_thirty_frames_a_second_are_not() {
    let (mut s, mut now) = watch();
    assert!(!moving(&mut s, &mut now, 20.0, 34.0));
    assert!(!moving(&mut s, &mut now, 2.0, 80.0), "a short hitch");
    assert!(moving(&mut s, &mut now, 4.0, 80.0));
}

#[test]
fn a_single_stall_is_not_slow() {
    let (mut s, mut now) = watch();
    for _ in 0..20 {
        assert!(!moving(&mut s, &mut now, 0.5, 10.0));
        assert!(!moving(&mut s, &mut now, 0.9, 900.0));
    }
}

#[test]
fn frames_after_a_load_a_resize_or_a_sleep_do_not_count() {
    let (mut s, mut now) = watch();
    assert!(!moving(&mut s, &mut now, 2.9, 100.0));
    s.drawn(true, now);
    assert!(!moving(&mut s, &mut now, 5.5, 100.0), "the three seconds after, and a window of its own");

    let (mut s, mut now) = watch();
    s.drawn(false, now);
    now += ASLEEP;
    assert!(!moving(&mut s, &mut now, 5.5, 100.0));
    assert!(moving(&mut s, &mut now, 1.5, 100.0));
}
