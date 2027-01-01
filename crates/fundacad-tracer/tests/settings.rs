//! The values of the view and of a picture, each its own. Without an adapter each test says so and passes.

mod common;

use fundacad_tracer::{Engine, Guides, Look, Quality, Sampling, Tracer, TracerOptions, Tuning};
use std::time::Duration;

const SIZE: (u32, u32) = (96, 64);
const SPREAD: Sampling = Sampling { noise_limit: 0.005, fewest: 8 };

fn tracer() -> Option<Tracer> {
    common::tracer(TracerOptions { software: true, ..Default::default() })
        .inspect_err(|e| eprintln!("skipped, no GPU adapter: {e}"))
        .ok()
}

fn golden() -> Option<Tracer> {
    let mut t = tracer()?;
    t.set_cap(4);
    common::build(&mut t, "golden", Some(SIZE));
    Some(t)
}

fn look() -> Look {
    Look { env_intensity: 0.7, ..Default::default() }
}

fn traced(t: &mut Tracer, l: Look) -> Vec<[f32; 3]> {
    t.set_look(l);
    t.render_samples(4);
    t.read_hdr()
}

#[test]
fn a_seed_and_the_pattern_change_the_noise_and_the_same_seed_repeats_it() {
    let Some(mut t) = golden() else { return };
    let plain = traced(&mut t, look());
    let seeded = traced(&mut t, Look { seed: 999_999, ..look() });
    let random = traced(&mut t, Look { random_pattern: true, ..look() });
    let again = traced(&mut t, Look { seed: 999_999, ..look() });
    assert!(plain != seeded && seeded != random);
    assert_eq!(plain == random, t.on_cpu(), "a software adapter samples with plain random numbers anyway");
    assert_eq!(seeded, again);
    let mean = |v: &[[f32; 3]]| v.iter().flatten().sum::<f32>() / v.len() as f32;
    for other in [&seeded, &random] {
        assert!((mean(other) / mean(&plain) - 1.0).abs() < 0.05, "{} against {}", mean(other), mean(&plain));
    }
}

#[test]
fn with_the_guides_kept_the_denoise_turns_on_without_new_samples() {
    let Some(mut t) = golden() else { return };
    t.set_denoise(Quality::Off);
    t.set_keep_guides(true);
    t.render_samples(4);
    t.set_denoise(Quality::High);
    t.set_denoise_tuning(Tuning { engine: Engine::Filter, guides: Guides::Color, strength: 0.4 });
    t.set_sampling(SPREAD);
    assert_eq!(t.samples(), 4);
    t.set_cap(9);
    assert_eq!(t.samples(), 4);

    t.set_keep_guides(false);
    t.set_sampling(Sampling { noise_limit: 0.0, ..SPREAD });
    t.set_denoise(Quality::Off);
    t.set_denoise(Quality::Standard);
    assert_eq!(t.samples(), 0, "no guides were kept, so they start with the first sample");
}

#[test]
fn an_early_denoise_shows_before_the_cap_and_gives_way_to_the_last_one() {
    let Some(mut t) = golden() else { return };
    t.set_cap(100_000);
    t.set_denoise_tuning(Tuning { engine: Engine::Filter, ..Default::default() });
    t.set_early_denoise(2);
    let mut shown = false;
    for _ in 0..2000 {
        let Some(px) = t.advance(SIZE.0, SIZE.1, Duration::from_millis(1)) else { continue };
        if t.samples() > 2 && !t.done() && px != t.resolve() {
            shown = true;
            break;
        }
    }
    assert!(shown);
    assert!(!t.denoised());
    t.set_cap(t.samples());
    for _ in 0..2000 {
        t.advance(SIZE.0, SIZE.1, Duration::from_millis(1));
        if t.denoised() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(t.denoised());
}

#[test]
fn a_picture_takes_its_own_look_and_the_view_keeps_its_own() {
    let Some(mut t) = golden() else { return };
    let mut picture = |l: Option<Look>| {
        let mut p = t.begin_picture(SIZE.0, SIZE.1, 4, Quality::Off).unwrap();
        if let Some(l) = l {
            p.configure(l, Tuning::default(), Sampling { noise_limit: 0.0, fewest: 8 });
        }
        while !t.trace_picture(&mut p, Duration::from_millis(50)) {}
        t.finish_picture(p)
    };
    let view = picture(None);
    let own = picture(Some(Look { bounces: 1, seed: 7, ..look() }));
    assert_ne!(view, own);
    assert_eq!(picture(None), view);
}

#[test]
fn a_stopped_picture_ends_with_the_samples_it_has_and_is_still_denoised() {
    let Some(mut t) = golden() else { return };
    let mut p = t.begin_picture(SIZE.0, SIZE.1, 1_000_000, Quality::High).unwrap();
    assert!(!p.stop());
    while p.samples() == 0 {
        assert!(!t.trace_picture(&mut p, Duration::from_millis(1)));
    }
    assert!(p.stop());
    let samples = p.samples();
    assert!(t.trace_picture(&mut p, Duration::from_millis(1)));
    assert_eq!((p.samples(), p.total()), (samples, samples));
    p.denoise();
    assert!(p.denoised_by().is_some());
    assert_eq!(t.finish_picture(p).len(), (SIZE.0 * SIZE.1 * 4) as usize);
}
