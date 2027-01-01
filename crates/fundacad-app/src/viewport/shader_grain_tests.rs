use glam::{vec3, Vec3};
use serde_json::{json, Map, Value};

use super::*;
use crate::viewport::shader_program::patterns::tests::{color_of, colors, one, At, HI, LO};

/// Points over a slanted face through the body's middle.
fn over(count: usize, side: f32, foot: f32) -> Vec<At> {
    let n = vec3(0.35, -0.3, 0.88).normalize();
    let (a, b) = n.any_orthonormal_pair();
    let at = |i: usize, k: f32| side * ((i as f32 * k).fract() - 0.5);
    (0..count).map(|i| ((LO + HI) * 0.5 + a * at(i, 0.754_877_7) + b * at(i, 0.569_840_3), n, foot)).collect()
}

fn output(s: &Spec, key: &str) -> String {
    if key == s.outputs[0].0 {
        String::new()
    } else {
        format!(":{key}")
    }
}

#[test]
fn every_output_of_the_grain_nodes_is_drawn() {
    for s in &SPECS {
        for (key, _) in s.outputs {
            let p = one(s.kind, json!({}), &output(s, key));
            assert!(p.used()[1..].chunks_exact(2).any(|r| CODES.contains(&r[0][0])), "{} {key}", s.kind);
        }
        assert!(crate::viewport::shader_graph::addable().any(|k| k == s.kind), "{}", s.kind);
    }
    for code in CODES {
        assert!(fundacad_tracer::GRAPH_WGSL.contains(&format!("case {code}u: {{ return")), "op {code}");
    }
}

#[test]
fn wood_seen_from_far_off_is_the_mean_of_what_it_is_up_close() {
    let cases = [
        ("solidwood", json!({}), ""),
        ("solidwood", json!({"pores": 0.9, "poreSpread": 0}), ":pores"),
        ("solidwood", json!({"pores": 0.9, "poreSpread": 1}), ":pores"),
        ("solidwood", json!({"rays": 1}), ":rays"),
        ("solidwood", json!({"late": 0.5}), ":value"),
        ("solidwood", json!({}), ":height"),
        ("solidwood", json!({}), ":fiber"),
        ("strands", json!({"length": 9, "width": 3}), ""),
        ("strands", json!({"length": 9, "width": 3}), ":height"),
        ("strands", json!({"length": 9, "width": 3}), ":fiber"),
    ];
    let all: Vec<_> = cases.iter().map(|(k, p, o)| one(k, p.clone(), o)).collect();
    let Some(near) = colors(&all, &over(1500, 300.0, 0.001)) else { return };
    let Some(far) = colors(&all, &over(40, 300.0, 1000.0)) else { return };
    for ((near, far), case) in near.iter().zip(&far).zip(&cases) {
        let mean = near.iter().sum::<Vec3>() / near.len() as f32;
        assert!(near.iter().any(|c| c.distance(near[0]) > 0.05), "{case:?} is flat up close");
        for f in far {
            assert!(mean.distance(*f) < 0.12, "{case:?}: {mean} up close, {f} far off");
        }
    }
}

/// How much the wood changes over 3 mm each way.
fn change(grain: &str) -> Option<Vec3> {
    let p = one("solidwood", json!({"grain": grain, "wander": 0, "fiber": 0, "ring": 2.5}), ":value");
    let (n, foot) = (vec3(0.5, 0.5, 0.7).normalize(), 0.05);
    let ways = [Vec3::X, Vec3::Y, Vec3::Z];
    let mut places = vec![];
    for (p, ..) in over(150, 24.0, foot) {
        places.push((p, n, foot));
        places.extend(ways.map(|w| (p + 3.0 * w, n, foot)));
    }
    let got = colors(&[p], &places)?;
    let by = |k: usize| got[0].chunks_exact(4).map(|c| (c[k].x - c[0].x).abs()).sum::<f32>() / 150.0;
    Some(vec3(by(1), by(2), by(3)))
}

#[test]
fn the_grain_runs_along_the_side_that_was_picked() {
    // The body is longest along X and thinnest along Z.
    for (grain, along) in [("longestSide", 0), ("nextSide", 1), ("alongX", 0), ("alongY", 1), ("alongZ", 2)] {
        let Some(by) = change(grain) else { return };
        let most = by.max_element();
        assert!(by[along] < 0.3 * most && most > 0.1, "{grain}: {by}");
    }
}

#[test]
fn a_highlight_lies_across_fibers_that_run_in_the_surface() {
    // A color ends at 1, so the turn is read as a share of half a turn.
    let all = ["k:along", "share"].map(|from| {
        let wood = json!({"id": "k", "type": "solidwood", "params": {"grain": "alongX", "figure": 0}});
        let by = json!({"op": "multiply", "b": 1.0 / 180.0});
        color_of(json!([wood, {"id": "share", "type": "math", "in": {"a": "k:turn"}, "params": by}]), from)
    });
    let places = [(vec3(105.0, 4.0, 43.0), Vec3::Z, 0.1), (vec3(130.0, 4.0, 30.0), Vec3::X, 0.1)];
    let Some(got) = colors(&all, &places) else { return };
    assert!(got[0][0].x > 0.95 && got[0][1].x < 0.05, "long grain and end grain: {:?}", got[0]);
    let turn = 180.0 * got[1][0].x;
    assert!((turn - 90.0).abs() < 12.0, "{turn}");
}

#[test]
fn knots_come_only_where_they_are_asked_for() {
    let knots = |k: f32| one("solidwood", json!({"knots": k}), ":knot");
    let Some(got) = colors(&[knots(0.0), knots(1.0)], &over(3000, 60.0, 0.1)) else { return };
    let share = |v: &[Vec3]| v.iter().filter(|c| c.x > 0.5).count() as f32 / v.len() as f32;
    assert_eq!(share(&got[0]), 0.0);
    assert!((0.002..0.25).contains(&share(&got[1])), "{}", share(&got[1]));
}

#[test]
fn every_setting_of_the_grain_nodes_to_its_ends_gives_a_number() {
    let mut all = vec![];
    for s in &SPECS {
        for end in [false, true] {
            let mut params = Map::new();
            for (key, p) in s.params {
                let v = match p {
                    Param::Float { lo, hi, .. } => json!(if end { *hi } else { *lo }),
                    Param::Choice(o) => json!(o[if end { o.len() - 1 } else { 0 }]),
                    _ => continue,
                };
                params.insert((*key).into(), v);
            }
            for (key, _) in s.outputs {
                all.push((*key, one(s.kind, Value::Object(params.clone()), &output(s, key))));
            }
        }
    }
    let mut places = over(40, 80.0, 0.0);
    places.extend(over(10, 1e6, 3.0));
    places.push((Vec3::ZERO, Vec3::X, 0.0));
    let programs: Vec<_> = all.iter().map(|a| a.1.clone()).collect();
    let Some(got) = colors(&programs, &places) else { return };
    for ((key, _), c) in all.iter().zip(&got) {
        let most = if *key == "turn" { 180.0 } else { 1.0 };
        assert!(c.iter().all(|c| c.is_finite() && c.min_element() >= 0.0 && c.max_element() <= most), "{key}: {c:?}");
    }
}
