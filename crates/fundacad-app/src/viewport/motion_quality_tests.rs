use super::*;

/// Orbits for `frames` on a machine whose full frame costs `fixed` plus `pixels` ms, and returns the shares drawn.
fn orbit(p: &mut Pace, c: &mut Camera, now: &mut Instant, frames: usize, fixed: f32, pixels: f32) -> Vec<f32> {
    (0..frames)
        .map(|_| {
            c.yaw += 0.01;
            let (share, moved) = p.frame(c, true, RenderMode::Normal, *now);
            assert!(moved);
            let ms = fixed + pixels * share * share;
            *now += Duration::from_secs_f32(ms / 1000.0);
            p.took(ms, true, *now);
            share
        })
        .collect()
}

fn fresh() -> (Pace, Camera, Instant) {
    let (mut p, c, now) = (Pace::default(), Camera::default(), Instant::now());
    p.frame(&c, true, RenderMode::Normal, now);
    (p, c, now)
}

fn changes(shares: &[f32]) -> usize {
    shares.windows(2).filter(|w| w[0] != w[1]).count()
}

#[test]
fn a_quick_machine_and_one_held_to_thirty_frames_draw_every_frame_full() {
    for ms in [8.0, 34.0] {
        let (mut p, mut c, mut now) = fresh();
        assert!(orbit(&mut p, &mut c, &mut now, 400, 0.0, ms).iter().all(|s| *s == 1.0));
    }
}

#[test]
fn a_slow_orbit_steps_once_to_the_size_that_fits_and_stays() {
    let (mut p, mut c, mut now) = fresh();
    let shares = orbit(&mut p, &mut c, &mut now, 300, 2.0, 100.0);
    assert_eq!(shares[0], 1.0);
    assert_eq!(shares.last(), Some(&0.5));
    assert_eq!(changes(&shares), 1, "straight to the size, then no flicker");
}

#[test]
fn a_frame_that_waits_for_something_else_than_pixels_goes_back_to_full_for_good() {
    let (mut p, mut c, mut now) = fresh();
    let shares = orbit(&mut p, &mut c, &mut now, 400, 80.0, 2.0);
    assert_eq!(changes(&shares), 2);
    assert_eq!(shares.last(), Some(&1.0));
}

#[test]
fn a_view_at_rest_gets_its_full_size_back_and_the_next_orbit_starts_lowered() {
    let (mut p, mut c, mut now) = fresh();
    orbit(&mut p, &mut c, &mut now, 40, 2.0, 100.0);
    assert!(p.reduced());
    now += REST / 2;
    assert_eq!(p.frame(&c, true, RenderMode::Normal, now), (0.5, false), "a short stop does not switch");
    now += REST;
    assert_eq!(p.frame(&c, true, RenderMode::Normal, now), (1.0, false));
    assert!(!p.reduced());

    let again = orbit(&mut p, &mut c, &mut now, 40, 2.0, 100.0);
    assert_eq!((again[0], changes(&again)), (1.0, 1), "a nudge stays sharp, then the known size at once");
}

#[test]
fn a_view_no_pixel_makes_slow_is_never_lowered_and_another_mode_starts_over() {
    let (mut p, mut c, mut now) = fresh();
    orbit(&mut p, &mut c, &mut now, 40, 2.0, 100.0);
    c.yaw += 0.01;
    assert_eq!(p.frame(&c, false, RenderMode::Normal, now).0, 1.0, "a traced picture is on top");
    c.yaw += 0.01;
    assert_eq!(p.frame(&c, true, RenderMode::Performance, now).0, 1.0);
}

#[test]
fn a_load_that_ends_gives_the_full_size_back_while_orbiting_without_bouncing() {
    let (mut p, mut c, mut now) = fresh();
    orbit(&mut p, &mut c, &mut now, 40, 2.0, 100.0);
    let shares = orbit(&mut p, &mut c, &mut now, 10_000, 1.0, 9.0);
    assert_eq!((shares.last(), changes(&shares)), (Some(&1.0), 2));
}

#[test]
fn a_nudge_long_after_another_stays_sharp_too() {
    let (mut p, mut c, mut now) = fresh();
    orbit(&mut p, &mut c, &mut now, 40, 2.0, 100.0);
    now += REST;
    p.frame(&c, true, RenderMode::Normal, now);
    for _ in 0..3 {
        now += Duration::from_secs(60);
        assert_eq!(orbit(&mut p, &mut c, &mut now, 1, 2.0, 100.0), [1.0]);
    }
}

#[test]
fn frames_longer_than_the_rest_are_still_one_move() {
    let (mut p, mut c, mut now) = fresh();
    let shares = orbit(&mut p, &mut c, &mut now, 40, 10.0, 600.0);
    assert_eq!((shares.last(), changes(&shares)), (Some(&0.5), 1));
}
