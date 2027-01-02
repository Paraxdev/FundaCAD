//! The `motionRange` op on assemblies whose contacts are known by hand.

use fundacad_geom::builder::NoWatch;
use fundacad_geom::motion::motion_range_result;
use fundacad_isolated_test::isolated_test as test;
use fundacad_protocol::JobResult;
use serde_json::{json, Map, Value};

fn ask(features: &[Value], field: &str, more: Value) -> Value {
    let mut req = Map::new();
    req.insert("document".into(), json!({"parameters": {}, "features": features}));
    req.insert("feature".into(), json!("m"));
    req.insert("field".into(), json!(field));
    req.extend(more.as_object().unwrap().clone());
    let JobResult::Json(m) = motion_range_result(&req, &NoWatch) else { panic!("expected a JSON result") };
    Value::Object(m)
}

fn part(id: &str, size: [f64; 3], at: [f64; 3], body: &str) -> [Value; 2] {
    [
        json!({"id": id, "type": "box", "length": size[0], "width": size[1], "height": size[2], "name": id}),
        json!({"id": format!("{id}m"), "type": "move", "bodies": [body], "dx": at[0], "dy": at[1], "dz": at[2]}),
    ]
}

fn mechanism(mode: &str, axis: [f64; 3], more: Value) -> Value {
    let side = |body: &str| json!({"body": body, "origin": [0, 0, 0], "zdir": axis});
    let mut m = json!({"id": "m", "type": "mechanism", "ground": "body1", "drive": "j",
        "joints": [{"id": "j", "mode": mode, "a": side("body2"), "b": side("body1")}]});
    m.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    m
}

fn side(r: &Value, which: &str, end: &str, at: f64) {
    let s = &r[which];
    assert!(s["end"] == end && (s["at"].as_f64().unwrap() - at).abs() < 0.011, "{which} {end} {at}: {r}");
}

/// A block on a rail, both faces touching, between a sheet far thinner than the way to it and a stop.
fn slide() -> Vec<Value> {
    let mut f = Vec::new();
    f.extend(part("rail", [300.0, 20.0, 10.0], [0.0, 0.0, -5.0], "body1"));
    f.extend(part("block", [20.0, 20.0, 10.0], [0.0, 0.0, 5.0], "body2"));
    f.extend(part("sheet", [0.5, 20.0, 10.0], [100.25, 0.0, 5.0], "body3"));
    f.extend(part("stop", [20.0, 20.0, 10.0], [-60.0, 0.0, 5.0], "body4"));
    f.push(mechanism("slider", [1.0, 0.0, 0.0], json!({})));
    f
}

#[test]
fn a_slide_ends_at_the_first_part_each_way_and_not_at_the_rail_it_rests_on() {
    let r = ask(&slide(), "offset", json!({}));
    side(&r, "high", "contact", 90.0);
    side(&r, "low", "contact", -40.0);
    assert_eq!((&r["high"]["aName"], &r["high"]["bName"]), (&json!("block"), &json!("sheet")), "{r}");
    assert_eq!(r["low"]["bName"], "stop");
    assert_eq!(r["done"], true);

    // In pieces of no time at all it comes to the same, and limits the step has do not hide what is past them.
    let mut limited = slide();
    limited.last_mut().unwrap()["max"] = json!(5);
    let mut so_far = ask(&limited, "offset", json!({"budget": 0}));
    let mut calls = 1;
    while so_far["done"] != true {
        so_far = ask(&limited, "offset", json!({"budget": 0, "value": 0, "so_far": so_far}));
        calls += 1;
        assert!(calls < 200, "{so_far}");
    }
    assert_eq!((&so_far["low"]["at"], &so_far["high"]["at"]), (&r["low"]["at"], &r["high"]["at"]));

    // Up against the sheet it still runs back.
    let r = ask(&slide(), "offset", json!({"value": 90}));
    side(&r, "high", "contact", 90.0);
    side(&r, "low", "contact", -40.0);

    // Rested on a thousandth, the stop is no hundredth behind the start.
    let mut f = slide();
    f[5]["dx"] = json!(100.255);
    let r = ask(&f, "offset", json!({"value": 90.005}));
    assert_eq!((&r["high"]["at"], &r["high"]["end"]), (&json!(90.005), &json!("contact")), "{r}");
}

/// An arm about a pin modelled into it, and a post its long side meets at 81.83 degrees.
fn swing(post: bool) -> Vec<Value> {
    let mut f = Vec::new();
    f.extend(part("base", [10.0, 10.0, 4.0], [0.0, 0.0, -3.0], "body1"));
    f.extend(part("arm", [40.0, 4.0, 2.0], [20.0, 0.0, 0.0], "body2"));
    f.push(json!({"id": "pin", "type": "cylinder", "radius": 1.5, "height": 2}));
    if post {
        f.extend(part("post", [4.0, 4.0, 2.0], [0.0, 30.0, 0.0], "body4"));
    }
    f
}

#[test]
fn a_turn_ends_at_the_post_and_not_at_the_pin_it_turns_on() {
    let mut f = swing(true);
    f.push(mechanism("revolute", [0.0, 0.0, 1.0], json!({"angle": 10})));
    let r = ask(&f, "angle", json!({}));
    side(&r, "high", "contact", 81.83);
    side(&r, "low", "contact", -261.83);
    assert_eq!((&r["high"]["a"], &r["high"]["b"]), (&json!("body2"), &json!("body4")));

    let mut f = swing(false);
    f.push(mechanism("revolute", [0.0, 0.0, 1.0], json!({})));
    let r = ask(&f, "angle", json!({}));
    assert_eq!((&r["low"]["end"], &r["high"]["end"]), (&json!("free"), &json!("free")), "{r}");
}

#[test]
fn a_joint_ends_at_the_first_part_and_three_hundred_others_cost_nothing() {
    let mut f = swing(true);
    let looks = |f: &[Value]| {
        let r = ask(f, "angle", json!({}));
        side(&r, "high", "contact", 81.83);
        r["checks"].as_u64().unwrap()
    };
    let joint = json!({"id": "m", "type": "joint", "moving": "body2", "mode": "revolute", "angle": 0,
        "mate": {"origin": [0, 0, 0]}, "to": {"origin": [0, 0, 0]}});
    f.push(joint.clone());
    let few = looks(&f);
    f.pop();
    f.push(json!({"id": "far", "type": "box", "length": 1, "width": 1, "height": 1}));
    f.push(json!({"id": "farm", "type": "move", "bodies": ["body5"], "dx": 60, "dy": -10}));
    f.push(json!({"id": "all", "type": "patternRect", "countX": 15, "countY": 20, "spacingX": 2, "spacingY": 2,
        "bodies": ["body5"]}));
    f.push(json!({"id": "apart", "type": "separate", "bodies": ["body5"]}));
    f.push(joint);
    let many = looks(&f);
    assert!(few < 150 && many < few * 2, "{few} looks, {many} among 300 more parts");
}

#[test]
fn a_linkage_that_locks_ends_there_and_a_step_that_is_no_motion_is_refused() {
    let mut f = Vec::new();
    // A crank of 30 whose rod of 30 and rocker of 20 cannot follow all the way round to a pivot 50 off.
    f.extend(part("base", [2.0, 2.0, 1.0], [0.0, 0.0, -20.0], "body1"));
    f.extend(part("crank", [30.0, 1.0, 1.0], [15.0, 0.0, 0.0], "body2"));
    f.extend(part("rod", [30.0, 1.0, 1.0], [41.0, 10.0, 5.0], "body3"));
    f.extend(part("rocker", [20.0, 1.0, 1.0], [51.0, 10.0, 10.0], "body4"));
    let pin = |id: &str, a: &str, b: &str, at: [f64; 3]| json!({"id": id, "mode": "revolute", "a": {"body": a, "origin": at}, "b": {"body": b, "origin": at}});
    f.push(json!({"id": "m", "type": "mechanism", "ground": "body1", "drive": "j", "joints": [
        pin("j", "body2", "body1", [0.0; 3]), pin("k", "body3", "body2", [30.0, 0.0, 0.0]),
        pin("l", "body4", "body3", [52.5, 393.75f64.sqrt(), 0.0]), pin("n", "body4", "body1", [50.0, 0.0, 0.0])]}));
    let r = ask(&f, "angle", json!({}));
    // With rod and rocker in line a triangle of 30, 50 and 50 is left.
    let locks = 0.3f64.acos().to_degrees();
    side(&r, "high", "stuck", locks);
    side(&r, "low", "stuck", -locks);
    let r = ask(&f[..2], "angle", json!({}));
    assert!(r["error"]["message"].as_str().unwrap().contains("not a joint"), "{r}");
}

#[test]
fn a_part_a_later_step_takes_further_still_ends_when_asked_in_pieces() {
    let f = [
        json!({"id": "block", "type": "box", "length": 20, "width": 20, "height": 10}),
        json!({"id": "m", "type": "joint", "moving": "body1", "mode": "slider", "offset": 0,
            "mate": {"origin": [0, 0, 0]}, "to": {"origin": [0, 0, 0]}}),
        json!({"id": "big", "type": "scale", "factor": 3, "about": [0, 0, 0], "bodies": ["body1"]}),
    ];
    let mut so_far = ask(&f, "offset", json!({"budget": 0}));
    let mut calls = 1;
    while so_far["done"] != true {
        so_far = ask(&f, "offset", json!({"budget": 0, "value": 0, "so_far": so_far}));
        calls += 1;
        assert!(calls < 200, "{so_far}");
    }
    assert_eq!((&so_far["low"]["end"], &so_far["high"]["end"]), (&json!("free"), &json!("free")), "{so_far}");
}

#[test]
fn a_thin_block_on_a_long_rail_does_not_jump_over_a_thin_stop() {
    let mut f = Vec::new();
    f.extend(part("rail", [10000.0, 20.0, 10.0], [0.0, 0.0, -5.0], "body1"));
    f.extend(part("block", [1.0, 20.0, 10.0], [0.0, 0.0, 5.0], "body2"));
    f.extend(part("stop", [1.0, 20.0, 10.0], [10.0, 0.0, 5.0], "body3"));
    f.extend(part("far", [1.0, 20.0, 10.0], [-3000.0, 0.0, 5.0], "body4"));
    f.push(mechanism("slider", [1.0, 0.0, 0.0], json!({})));
    let r = ask(&f, "offset", json!({}));
    side(&r, "high", "contact", 9.0);
    side(&r, "low", "contact", -2999.0);
    assert!(r["checks"].as_u64().unwrap() < 200, "{r}");

    // A stop spanning the rail is still only 1 mm thick along the travel.
    f[4]["width"] = json!(10000);
    let r = ask(&f, "offset", json!({}));
    side(&r, "high", "contact", 9.0);
    side(&r, "low", "contact", -2999.0);
}

#[test]
fn a_bad_retry_multiplier_cannot_stall_the_search() {
    let f = slide();
    let mut so_far = ask(&f, "offset", json!({"budget": 0}));
    let at = so_far["high"]["at"].as_f64().unwrap();
    so_far["high"]["slow"] = json!(0);
    let r = ask(&f, "offset", json!({"budget": 0, "so_far": so_far}));
    assert!(r["high"]["at"].as_f64().unwrap() > at, "{r}");
}

#[test]
fn a_scaled_slider_does_not_skip_the_stop_on_its_smallest_retry() {
    let mut f = Vec::new();
    f.extend(part("block", [0.01, 0.1, 0.1], [0.0; 3], "body1"));
    f.extend(part("stop", [1.0, 10.0, 10.0], [10.0, 0.0, 0.0], "body2"));
    f.push(json!({"id": "m", "type": "joint", "moving": "body1", "mode": "slider", "offset": 0,
        "mate": {"origin": [0, 0, 0], "zdir": [1, 0, 0]}, "to": {"origin": [0, 0, 0], "zdir": [1, 0, 0]}}));
    f.push(json!({"id": "big", "type": "scale", "factor": 100, "about": [0, 0, 0], "bodies": ["body1"]}));
    let mut r = ask(&f, "offset", json!({"budget": 0}));
    for _ in 0..30 {
        if r["high"]["done"] == true {
            break;
        }
        r = ask(&f, "offset", json!({"budget": 0, "so_far": r}));
    }
    assert_eq!(r["high"]["done"], true, "{r}");
    side(&r, "high", "contact", 0.09);
}
