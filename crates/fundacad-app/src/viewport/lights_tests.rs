use super::*;
use fundacad_client::Doc;
use serde_json::json;

fn doc(v: serde_json::Value) -> Doc {
    v.as_object().cloned().expect("object")
}

#[test]
fn a_light_round_trips_through_the_document() {
    let mut d = doc(json!({"features": []}));
    let mut l = Light::placed(Kind::Spot, "light1", "Spot", [0.0, 0.0, 10.0], 50.0);
    l.color = 0xffcc88;
    l.spot_blend = 0.4;
    put(&mut d, &l);
    let back = lights(Some(&d));
    assert_eq!(back.len(), 1);
    let b = &back[0];
    assert_eq!((b.kind, b.color, b.spot_blend, &b.name), (Kind::Spot, 0xffcc88, 0.4, &l.name));
    for k in 0..3 {
        assert!((b.position[k] - l.position[k]).abs() < 1e-9 && (b.direction[k] - l.direction[k]).abs() < 1e-9);
    }
    l.power = 42.0;
    put(&mut d, &l);
    assert_eq!(lights(Some(&d))[0].power, 42.0);
    assert_eq!(fresh_id(Some(&d)), "light2");
    remove(&mut d, "light1");
    assert!(d.get(LIGHTS_KEY).is_none());
}

#[test]
fn a_damaged_light_entry_reads_with_defaults() {
    let d =
        doc(json!({LIGHTS_KEY: [{"id": "a", "kind": "area", "power": "x", "direction": [0, 0, 0]}, {"kind": "sun"}]}));
    let l = lights(Some(&d));
    assert_eq!(l.len(), 1);
    assert_eq!((l[0].kind, l[0].power, l[0].direction), (Kind::Area, 10.0, [0.0, 0.0, -1.0]));
}

#[test]
fn a_placed_light_aims_at_the_model_as_bright_as_the_key() {
    let l = Light::placed(Kind::Point, "p", "", [10.0, 0.0, 0.0], 100.0);
    let to = [10.0 - l.position[0], -l.position[1], -l.position[2]];
    let dist = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt();
    assert!((dist - 300.0).abs() < 1e-6);
    let lamp = l.lamp();
    let e = fundacad_tracer::lamps::point_intensity(lamp.power) / (dist * dist) as f32;
    assert!((e - 3.0).abs() < 0.01, "{e}");
}

#[test]
fn a_light_shows_in_reflections_unless_the_document_says_not() {
    let mut d = doc(json!({LIGHTS_KEY: [{"id": "a", "kind": "point"}]}));
    let mut l = lights(Some(&d)).remove(0);
    assert!(l.in_reflections && !l.lamp().no_reflection);
    l.in_reflections = false;
    put(&mut d, &l);
    assert!(lamps(Some(&d)).as_slice()[0].no_reflection);
}

#[test]
fn hidden_lights_are_not_traced() {
    let mut d = doc(json!({}));
    let mut l = Light::new(Kind::Sun, "s", "Sun");
    put(&mut d, &l);
    assert_eq!(lamps(Some(&d)).as_slice().len(), 1);
    l.visible = false;
    put(&mut d, &l);
    assert!(lamps(Some(&d)).as_slice().is_empty());
}

#[test]
fn render_flags_keep_only_what_differs_from_the_default() {
    let mut d = doc(json!({}));
    let bodies = vec!["b1".to_string(), "b2".to_string()];
    assert_eq!(flags_of(Some(&d), "b1"), Flags::default());
    set_flag(&mut d, &bodies, Flag::CastShadow, false);
    set_flag(&mut d, &bodies[..1], Flag::Holdout, true);
    let f = flags_of(Some(&d), "b1");
    assert!(!f.cast_shadow && f.holdout && f.camera && f.receive_shadow);
    assert!(!flags_of(Some(&d), "b2").holdout);
    set_flag(&mut d, &bodies, Flag::CastShadow, true);
    set_flag(&mut d, &bodies, Flag::Holdout, false);
    assert!(d.get(FLAGS_KEY).is_none());
}

#[test]
fn an_edit_keeps_keys_a_newer_build_wrote() {
    let mut d = doc(json!({ "renderLights": [{"id": "a", "kind": "point", "power": 5.0, "future": 7}] }));
    set_visible(&mut d, "a", false);
    let entry = &d[LIGHTS_KEY][0];
    assert_eq!(entry["future"], json!(7));
    assert_eq!(entry["visible"], json!(false));
    assert_eq!(entry["power"], json!(5.0));
}
