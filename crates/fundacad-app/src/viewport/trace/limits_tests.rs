use super::feed;
use super::limits::{Side::*, *};
use super::prefs::Denoise;
use super::state;
use serde_json::json;

#[test]
fn the_defaults_are_the_limits_the_tracer_always_had() {
    assert_eq!(DEFAULT.sample_cap, state::CAP);
    let look = fundacad_tracer::Look::default();
    assert_eq!((DEFAULT.bounces, DEFAULT.firefly), (look.bounces, look.firefly));
    assert_eq!(DEFAULT.trace_scale, 0.0);
    assert_eq!(current(View), DEFAULT, "nothing stored reads as the defaults");
    assert_eq!(from_value(None, DEFAULT), DEFAULT);
    assert_eq!(from_value(Some(&json!("garbage")), DEFAULT), DEFAULT);
}

#[test]
fn stored_fields_are_narrowed_one_by_one() {
    let l = from_value(
        Some(&json!({
            "sampleCap": 1000.4,
            "bounces": 99,
            "firefly": "high",
            "traceScale": 0.6,
            "envWidth": 4096,
        })),
        DEFAULT,
    );
    assert_eq!(l, Limits { sample_cap: 1000, bounces: 64, firefly: 10.0, trace_scale: 0.6, ..DEFAULT });
    let l = from_value(Some(&json!({ "sampleCap": -5, "firefly": 0, "traceScale": 2 })), DEFAULT);
    assert_eq!((l.sample_cap, l.firefly, l.trace_scale), (1, 0.0, 1.0));
}

#[test]
fn only_changed_fields_are_stored_and_a_reset_clears_them() {
    assert_eq!(set(View, Limit::Bounces, 12.0), Some(12.0));
    assert_eq!(set(View, Limit::SampleCap, 1e9), Some(65536.0));
    assert_eq!(set(View, Limit::Firefly, f64::NAN), None);
    assert_eq!(
        crate::settings::read::<serde_json::Value>(View.key()),
        Some(json!({ "bounces": 12, "sampleCap": 65536 }))
    );
    assert_eq!(current(View), Limits { bounces: 12, sample_cap: 65536, ..DEFAULT });
    assert!(changed(View));
    reset(View);
    assert_eq!(current(View), DEFAULT);
    assert!(!changed(View));
    assert_eq!(crate::settings::read::<serde_json::Value>(View.key()), Some(json!({})));
}

#[test]
fn a_typed_value_reads_as_fundacad_1s_field() {
    assert_eq!(Limit::TraceScale.parse(""), Some(0.0), "empty is Auto");
    assert_eq!(Limit::TraceScale.parse("0,5"), Some(0.5));
    assert_eq!(Limit::Bounces.parse(" 7.6 "), Some(8.0));
    assert_eq!(Limit::Bounces.parse(""), Some(DEFAULT.bounces as f64), "an emptied field goes back to its default");
    assert_eq!(Limit::DiffuseBounces.parse(" "), Some(64.0));
    assert_eq!(Limit::Firefly.parse(""), Some(DEFAULT.firefly as f64), "not to 0, which turns the clamp off");
    assert_eq!(Limit::Firefly.parse("lots"), None);
    assert_eq!(Limit::TraceScale.text(&DEFAULT), "");
    assert_eq!(Limit::Firefly.text(&Limits { firefly: 2.5, ..DEFAULT }), "2.5");
    assert_eq!(Limit::SampleCap.text(&DEFAULT), "256");
    assert_eq!(Limit::Firefly.text(&Limits { firefly: 0.0004, ..DEFAULT }), "0.0004");
    assert_eq!(Limit::Firefly.parse("1,000"), None, "a thousands comma is not read as a decimal");
    assert_eq!(Limit::Firefly.parse("1,5,0"), None);
    assert_eq!(Limit::Firefly.parse("1.5,0"), None);
    assert_eq!(Limit::Firefly.parse("2,25"), Some(2.25));
}

#[test]
fn the_tracer_reads_the_stored_limits() {
    set(View, Limit::Bounces, 3.0);
    set(View, Limit::Firefly, 0.0);
    set(View, Limit::SampleCap, 32.0);
    set(View, Limit::TraceScale, 1.0);
    let l = current(View);
    let look = feed::traced_look(fundacad_tracer::Look::default(), &l);
    assert_eq!((look.bounces, look.firefly), (3, 0.0));
    assert_eq!(state::cap(l.sample_cap), 32);
    assert_eq!(state::render_scale(2.0, 700.0, l.trace_scale, false), 1.0);
    reset(View);
    assert_eq!(state::render_scale(2.0, 700.0, current(View).trace_scale, false), 0.5);
}

#[test]
fn fields_without_a_card_survive_a_set_and_a_reset() {
    crate::settings::write(View.key(), &json!({ "envWidth": 4096, "batterySampleCap": 32, "bounces": 9 }));
    set(View, Limit::SampleCap, 512.0);
    let kept = json!({ "envWidth": 4096, "batterySampleCap": 32, "bounces": 9, "sampleCap": 512 });
    assert_eq!(crate::settings::read::<serde_json::Value>(View.key()), Some(kept));
    set(View, Limit::Bounces, 6.0);
    let kept = json!({ "envWidth": 4096, "batterySampleCap": 32, "sampleCap": 512 });
    assert_eq!(
        crate::settings::read::<serde_json::Value>(View.key()),
        Some(kept),
        "back at its default, a field is dropped"
    );
    reset(View);
    assert_eq!(
        crate::settings::read::<serde_json::Value>(View.key()),
        Some(json!({ "envWidth": 4096, "batterySampleCap": 32 }))
    );
}

#[test]
fn a_commit_writes_only_a_value_that_differs() {
    assert_eq!(commit(View, Limit::Bounces, "6"), None, "the default again is no write");
    assert_eq!(crate::settings::read::<serde_json::Value>(View.key()), None);
    assert_eq!(commit(View, Limit::Bounces, "8"), Some(8.0));
    assert_eq!(commit(View, Limit::Bounces, "8.2"), None, "rounds to the value it has");
    assert_eq!(commit(View, Limit::Bounces, "many"), None);
    assert_eq!(current(View).bounces, 8);
}

#[test]
fn the_deeper_limits_reach_the_look_and_the_denoise() {
    use fundacad_tracer::{Engine, Guides, Look, Tuning};
    let look = Look::default();
    assert_eq!(
        (DEFAULT.diffuse_bounces, DEFAULT.glossy_bounces, DEFAULT.transmission_bounces),
        (look.diffuse_bounces, look.glossy_bounces, look.transmission_bounces)
    );
    assert_eq!((DEFAULT.firefly_direct, DEFAULT.roulette_start), (look.firefly_direct, look.roulette_start));
    assert_eq!(DEFAULT.tuning(), Tuning::default());
    let l = from_value(
        Some(&json!({
            "diffuseBounces": 2,
            "glossyBounces": 99,
            "transmissionBounces": 12.6,
            "fireflyDirect": 50,
            "rouletteStart": 0,
            "denoiseStrength": 0.5,
            "denoiser": "filter",
            "denoiseGuides": false,
        })),
        DEFAULT,
    );
    assert_eq!((l.diffuse_bounces, l.glossy_bounces, l.transmission_bounces, l.roulette_start), (2, 64, 13, 1));
    let traced = feed::traced_look(look, &l);
    assert_eq!(
        (traced.diffuse_bounces, traced.glossy_bounces, traced.transmission_bounces, traced.roulette_start),
        (2, 64, 13, 1)
    );
    assert_eq!(traced.firefly_direct, 50.0);
    assert_eq!(l.tuning(), Tuning { engine: Engine::Filter, guides: Guides::None, strength: 0.5 });
    assert_eq!(from_value(Some(&json!({ "denoiser": "magic" })), DEFAULT).denoiser, Engine::Auto);
}

#[test]
fn the_denoiser_choices_are_stored_and_reset() {
    use fundacad_tracer::{Engine, Guides};
    edit(View, |l| (l.denoiser, l.guides) = (Engine::Oidn, Guides::None));
    assert_eq!(
        crate::settings::read::<serde_json::Value>(View.key()),
        Some(json!({ "denoiser": "oidn", "denoiseGuides": "none" }))
    );
    assert!(changed(View));
    edit(View, |l| l.denoiser = Engine::Auto);
    assert_eq!(crate::settings::read::<serde_json::Value>(View.key()), Some(json!({ "denoiseGuides": "none" })));
    reset(View);
    assert_eq!(current(View), DEFAULT);
}

fn stored(key: &str) -> Option<serde_json::Value> {
    crate::settings::read(key)
}

#[test]
fn both_sides_start_with_what_an_older_version_stored() {
    let old = json!({ "bounces": 16, "sampleCap": 700, "denoiseGuides": false, "envWidth": 4096 });
    crate::settings::write("experimental", &old);
    crate::settings::write("denoise", &"high");
    let want = Limits {
        bounces: 16,
        sample_cap: 700,
        guides: fundacad_tracer::Guides::None,
        denoise: Denoise::High,
        noise_on: true,
        ..DEFAULT
    };
    assert_eq!((current(View), current(Picture)), (want, want));

    set(View, Limit::Bounces, 5.0);
    assert_eq!((current(View), current(Picture)), (Limits { bounces: 5, ..want }, want));
    reset(View);
    assert_eq!((current(View), current(Picture)), (DEFAULT, want), "a reset does not bring the old values back");
    assert_eq!(stored("experimental"), Some(old));
}

#[test]
fn a_stored_standard_leaves_the_picture_at_high_and_a_stored_off_turns_both_off() {
    crate::settings::write("denoise", &"standard");
    assert_eq!((current(View), current(Picture)), (DEFAULT, Picture.defaults()));
    assert_eq!((current(Picture).denoise, current(Picture).noise_on), (Denoise::High, true));
    crate::settings::write("denoise", &"off");
    assert_eq!((current(View).denoise, current(Picture).denoise), (Denoise::Off, Denoise::Off));
}

#[test]
fn the_view_and_the_picture_keep_their_own_values() {
    let view = Limits { sample_cap: 90, trace_scale: 0.5, denoise_start: 12, noise_limit: 0.25, ..DEFAULT };
    let picture = Limits { sample_cap: 2000, new_seed: true, seed: 77, time_limit: 45, ..Picture.defaults() };
    store(View, &view);
    store(Picture, &picture);
    assert_eq!((current(View), current(Picture)), (view, picture));
    copy_to(Picture);
    assert_eq!(current(Picture), Limits { trace_scale: 0.0, denoise_start: 0, new_seed: true, ..view });
    store(Picture, &picture);
    copy_to(View);
    assert_eq!(current(View), Limits { trace_scale: 0.5, denoise_start: 12, new_seed: false, ..picture });
    assert_eq!(current(Picture), picture);
}

#[test]
fn the_noise_limit_reaches_the_tracer_only_while_it_is_on() {
    use super::worker::{out_of_time, Denoising};
    let l = Limits { noise_limit: 0.03, fewest: 21, denoise_start: 9, ..DEFAULT };
    let off = Denoising::of(&l);
    assert_eq!((off.sampling.noise_limit, off.sampling.fewest, off.start), (0.0, 21, 9));
    assert_eq!(Denoising::of(&Limits { noise_on: true, ..l }).sampling.noise_limit, 0.03);
    let spent = std::time::Duration::from_millis(3500);
    assert_eq!([0, 3, 4].map(|s| out_of_time(spent, s)), [false, true, false]);
}

#[test]
fn only_what_changes_the_light_is_in_the_look() {
    let look = |l: &Limits| feed::traced_look(fundacad_tracer::Look::default(), l);
    let kept = Limits {
        sample_cap: 9,
        denoise: Denoise::Off,
        denoise_strength: 0.3,
        denoise_start: 4,
        noise_on: true,
        time_limit: 8,
        ..DEFAULT
    };
    assert_eq!(look(&kept), look(&DEFAULT), "the samples stay");
    let l = look(&Limits { seed: 31, random_pattern: true, ..DEFAULT });
    assert_eq!((l.seed, l.random_pattern), (31, true));
}
