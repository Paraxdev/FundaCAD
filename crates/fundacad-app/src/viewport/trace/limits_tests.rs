use super::feed;
use super::limits::*;
use super::state;
use serde_json::json;

#[test]
fn the_defaults_are_the_limits_the_tracer_always_had() {
    assert_eq!(DEFAULT.sample_cap, state::CAP);
    let look = fundacad_tracer::Look::default();
    assert_eq!((DEFAULT.bounces, DEFAULT.firefly), (look.bounces, look.firefly));
    assert_eq!(DEFAULT.trace_scale, 0.0);
    assert_eq!(current(), DEFAULT, "nothing stored reads as the defaults");
    assert_eq!(from_value(None), DEFAULT);
    assert_eq!(from_value(Some(&json!("garbage"))), DEFAULT);
}

#[test]
fn stored_fields_are_narrowed_one_by_one() {
    let l = from_value(Some(&json!({
        "sampleCap": 1000.4,
        "bounces": 99,
        "firefly": "high",
        "traceScale": 0.6,
        "envWidth": 4096,
    })));
    assert_eq!(l, Limits { sample_cap: 1000, bounces: 64, firefly: 10.0, trace_scale: 0.6, ..DEFAULT });
    let l = from_value(Some(&json!({ "sampleCap": -5, "firefly": 0, "traceScale": 2 })));
    assert_eq!((l.sample_cap, l.firefly, l.trace_scale), (1, 0.0, 1.0));
}

#[test]
fn only_changed_fields_are_stored_and_a_reset_clears_them() {
    assert_eq!(set(Limit::Bounces, 12.0), Some(12.0));
    assert_eq!(set(Limit::SampleCap, 1e9), Some(65536.0));
    assert_eq!(set(Limit::Firefly, f64::NAN), None);
    assert_eq!(crate::settings::read::<serde_json::Value>(KEY), Some(json!({ "bounces": 12, "sampleCap": 65536 })));
    assert_eq!(current(), Limits { bounces: 12, sample_cap: 65536, ..DEFAULT });
    assert!(changed());
    reset();
    assert_eq!(current(), DEFAULT);
    assert!(!changed());
    assert_eq!(crate::settings::read::<serde_json::Value>(KEY), Some(json!({})));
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
    set(Limit::Bounces, 3.0);
    set(Limit::Firefly, 0.0);
    set(Limit::SampleCap, 32.0);
    set(Limit::TraceScale, 1.0);
    let l = current();
    let look = feed::traced_look(fundacad_tracer::Look::default(), &l);
    assert_eq!((look.bounces, look.firefly), (3, 0.0));
    assert_eq!(state::cap(l.sample_cap), 32);
    assert_eq!(state::render_scale(2.0, 700.0, l.trace_scale), 1.0);
    reset();
    assert_eq!(state::render_scale(2.0, 700.0, current().trace_scale), 0.5);
}

#[test]
fn fields_without_a_card_survive_a_set_and_a_reset() {
    crate::settings::write(KEY, &json!({ "envWidth": 4096, "batterySampleCap": 32, "bounces": 9 }));
    set(Limit::SampleCap, 512.0);
    let kept = json!({ "envWidth": 4096, "batterySampleCap": 32, "bounces": 9, "sampleCap": 512 });
    assert_eq!(crate::settings::read::<serde_json::Value>(KEY), Some(kept));
    set(Limit::Bounces, 6.0);
    let kept = json!({ "envWidth": 4096, "batterySampleCap": 32, "sampleCap": 512 });
    assert_eq!(crate::settings::read::<serde_json::Value>(KEY), Some(kept), "back at its default, a field is dropped");
    reset();
    assert_eq!(
        crate::settings::read::<serde_json::Value>(KEY),
        Some(json!({ "envWidth": 4096, "batterySampleCap": 32 }))
    );
}

#[test]
fn a_commit_writes_only_a_value_that_differs() {
    assert_eq!(commit(Limit::Bounces, "6"), None, "the default again is no write");
    assert_eq!(crate::settings::read::<serde_json::Value>(KEY), None);
    assert_eq!(commit(Limit::Bounces, "8"), Some(8.0));
    assert_eq!(commit(Limit::Bounces, "8.2"), None, "rounds to the value it has");
    assert_eq!(commit(Limit::Bounces, "many"), None);
    assert_eq!(current().bounces, 8);
}

#[test]
fn the_deeper_limits_reach_the_look_and_the_denoise() {
    use fundacad_tracer::{Engine, Look, Tuning};
    let look = Look::default();
    assert_eq!(
        (DEFAULT.diffuse_bounces, DEFAULT.glossy_bounces, DEFAULT.transmission_bounces),
        (look.diffuse_bounces, look.glossy_bounces, look.transmission_bounces)
    );
    assert_eq!((DEFAULT.firefly_direct, DEFAULT.roulette_start), (look.firefly_direct, look.roulette_start));
    assert_eq!(DEFAULT.tuning(), Tuning::default());
    let l = from_value(Some(&json!({
        "diffuseBounces": 2,
        "glossyBounces": 99,
        "transmissionBounces": 12.6,
        "fireflyDirect": 50,
        "rouletteStart": 0,
        "denoiseStrength": 0.5,
        "denoiser": "filter",
        "denoiseGuides": false,
    })));
    assert_eq!((l.diffuse_bounces, l.glossy_bounces, l.transmission_bounces, l.roulette_start), (2, 64, 13, 1));
    let traced = feed::traced_look(look, &l);
    assert_eq!(
        (traced.diffuse_bounces, traced.glossy_bounces, traced.transmission_bounces, traced.roulette_start),
        (2, 64, 13, 1)
    );
    assert_eq!(traced.firefly_direct, 50.0);
    assert_eq!(l.tuning(), Tuning { engine: Engine::Filter, guides: false, strength: 0.5 });
    assert_eq!(from_value(Some(&json!({ "denoiser": "magic" }))).denoiser, Engine::Auto);
}

#[test]
fn the_denoiser_choices_are_stored_and_reset() {
    use fundacad_tracer::Engine;
    set_denoiser(Engine::Oidn);
    set_guides(false);
    assert_eq!(
        crate::settings::read::<serde_json::Value>(KEY),
        Some(json!({ "denoiser": "oidn", "denoiseGuides": false }))
    );
    assert!(changed());
    set_denoiser(Engine::Auto);
    assert_eq!(crate::settings::read::<serde_json::Value>(KEY), Some(json!({ "denoiseGuides": false })));
    reset();
    assert_eq!(current(), DEFAULT);
}
