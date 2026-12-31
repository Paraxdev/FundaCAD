use serde_json::json;

use super::*;

/// The steps of the weave codes a program keeps, as their code, `k` and the constants at `a`.
fn steps(kind: &str, params: serde_json::Value, wires: &[(&str, &str)]) -> Vec<(f32, [f32; 4])> {
    let mut p = json!({"id": "p", "type": "principled", "in": {}});
    for (key, output) in wires {
        p["in"][key] = json!(format!("w:{output}"));
    }
    let v = json!({"nodes": [
        {"id": "w", "type": kind, "params": params}, p, {"id": "o", "type": "output", "in": {"surface": "p"}},
    ], "output": "o"});
    let program = compile(&Graph::of_json(&v).unwrap());
    (0..program.ops())
        .map(|i| (program.0[1 + 2 * i][0], program.0[2 + 2 * i]))
        .filter(|(code, _)| CODES.contains(code))
        .collect()
}

#[test]
fn a_cloth_is_worked_out_once_for_everything_a_channel_gives() {
    let wires = [("baseColor", "color"), ("roughness", "random"), ("metallic", "warp")];
    let got = steps("weave", json!({"weave": "satin", "width": 3, "gap": 0.1, "turn": 0.5}), &wires);
    assert_eq!(got, [(WEAVE, [3.0, 0.1, 2.0, 0.5])]);
}

#[test]
fn the_normal_and_the_turn_of_a_cloth_are_steps_of_their_own() {
    let wires =
        [("baseColor", "color"), ("normal", "normal"), ("anisotropyRotation", "turn"), ("anisotropy", "unseen")];
    let mut what: Vec<f32> = steps("weave", json!({}), &wires).iter().map(|s| (s.1[2] / 4.0).floor()).collect();
    what.sort_by(f32::total_cmp);
    assert_eq!(what, [0.0, 1.0, 2.0]);
    let mut what: Vec<f32> = steps("chips", json!({}), &wires).iter().map(|s| s.1[3]).collect();
    what.sort_by(f32::total_cmp);
    assert_eq!(what, [0.0, 1.0, 2.0]);
}

#[test]
fn a_new_cloth_is_a_twill() {
    assert_eq!(steps("weave", json!({}), &[("baseColor", "color")])[0].1[2], 0.0);
    assert_eq!(steps("weave", json!({"weave": "plain"}), &[("baseColor", "color")])[0].1[2], 1.0);
}
