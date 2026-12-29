use std::prelude::v1::test;

use glam::{vec3, Vec3};
use serde_json::{json, Value};

use super::*;
use crate::viewport::shader_graph::Edit;
use crate::viewport::shader_program::patterns::tests::{color_of, colors, At, HI, LO};

fn node(code: &str, params: Value, links: Value) -> Value {
    let mut p = params;
    p[CODE] = json!(code);
    json!({"id": "s", "type": SCRIPT, "params": p, "in": links})
}

fn graph(nodes: Vec<Value>, from: &str) -> Graph {
    let mut all = nodes;
    all.push(json!({"id": "bsdf", "type": "principled", "in": {"baseColor": from}}));
    all.push(json!({"id": "out", "type": "output", "in": {"surface": "bsdf"}}));
    Graph::of_json(&json!({"nodes": all, "output": "out"})).unwrap()
}

fn draws(body: &str) -> Program {
    let code = format!("shader S(output color c = 0) {{ {body} }}");
    color_of(json!([node(&code, json!({}), json!({}))]), "s:c")
}

/// Places on the body and where a script with units of 10 mm sees them.
fn places() -> (Vec<At>, Vec<Vec3>) {
    let mid = (LO + HI) * 0.5;
    let seen = [vec3(0.31, 0.22, 0.13), vec3(-0.7, 0.45, 0.9), vec3(1.6, -1.2, -0.35), vec3(-1.25, -0.6, 0.6)];
    (seen.iter().map(|p| (mid + *p * 10.0, vec3(0.0, 0.6, 0.8), 0.001)).collect(), seen.to_vec())
}

fn even(x: f32) -> Vec3 {
    Vec3::splat(x)
}

#[test]
fn every_step_draws_what_the_language_says() {
    type Want = fn(Vec3) -> Vec3;
    let all: [(&str, Want); 28] = [
        ("c = color(P) * 0.2 + 0.5;", |p| p * 0.2 + 0.5),
        ("c = color(N);", |_| vec3(0.0, 0.6, 0.8)),
        ("c = fabs(P[0]) / 2;", |p| even(p.x.abs() / 2.0)),
        ("c = sqrt(fabs(P[1]));", |p| even(p.y.abs().sqrt().min(1.0))),
        ("c = 0.5 + 0.5 * sin(P[0] * 3);", |p| even(0.5 + 0.5 * (p.x * 3.0).sin())),
        ("c = 0.5 + 0.5 * cos(P[1] * 3);", |p| even(0.5 + 0.5 * (p.y * 3.0).cos())),
        ("c = 0.5 + 0.2 * tan(P[2]);", |p| even(0.5 + 0.2 * p.z.tan())),
        ("c = floor(P[0] * 2) * 0.1 + 0.5;", |p| even((p.x * 2.0).floor() * 0.1 + 0.5)),
        ("c = ceil(P[0] * 2) * 0.1 + 0.5;", |p| even((p.x * 2.0).ceil() * 0.1 + 0.5)),
        ("c = (int)(P[0] * 2) * 0.1 + 0.5;", |p| even((p.x * 2.0).trunc() * 0.1 + 0.5)),
        ("c = sign(P[0]) * 0.3 + 0.5;", |p| even(p.x.signum() * 0.3 + 0.5)),
        ("c = pow(fabs(P[0]) / 2, 2.2);", |p| even((p.x.abs() / 2.0).powf(2.2))),
        ("c = 0.5 + 0.1 * log(fabs(P[0]));", |p| even(0.5 + 0.1 * p.x.abs().ln())),
        ("c = exp(P[0] - 2);", |p| even((p.x - 2.0).exp())),
        ("c = 0.3 / (1 + fabs(P[0]));", |p| even(0.3 / (1.0 + p.x.abs()))),
        ("c = mod(P[0], 0.4);", |p| even(p.x.rem_euclid(0.4))),
        ("c = 0.5 + atan2(P[1], P[0]) / 7;", |p| even(0.5 + p.y.atan2(p.x) / 7.0)),
        ("c = min(max(P[0], 0.1), 0.8);", |p| even(p.x.max(0.1).min(0.8))),
        ("c = color(normalize(P)) * 0.5 + 0.5;", |p| p.normalize() * 0.5 + 0.5),
        ("c = color(cross(P, vector(0.1, 0.2, 0.3))) + 0.5;", |p| p.cross(vec3(0.1, 0.2, 0.3)) + 0.5),
        ("c = length(P) / 3;", |p| even(p.length() / 3.0)),
        ("c = 0.5 + dot(P, vector(0.1, 0.2, 0.1));", |p| even(0.5 + p.dot(vec3(0.1, 0.2, 0.1)))),
        ("c = color(P[1] + 0.5, P[0], 0.25);", |p| vec3(p.y + 0.5, p.x, 0.25)),
        ("c = mix(color(1, 0, 0), color(0, 1, 0), fabs(P[0]) / 2);", |p| {
            vec3(1.0 - p.x.abs() / 2.0, p.x.abs() / 2.0, 0.0)
        }),
        ("if (P[0] > 0 && P[1] > 0) c = color(1, 0.5, 0); else c = 0.2;", |p| {
            if p.x > 0.0 && p.y > 0.0 {
                vec3(1.0, 0.5, 0.0)
            } else {
                even(0.2)
            }
        }),
        ("for (int i = 0; i < 4; i++) c += fabs(P[0] - i) * 0.05;", |p| {
            even((0..4).map(|i| (p.x - i as f32).abs() * 0.05).sum())
        }),
        ("float a = P[0]; for (int i = 0; i < 3 && a > 1; i++) a -= 1; c = a;", |p| {
            even(if p.x > 1.0 { p.x - 1.0 } else { p.x })
        }),
        ("c = smoothstep(-1, 1, P[0]);", |p| {
            let t = ((p.x + 1.0) / 2.0).clamp(0.0, 1.0);
            even(t * t * (3.0 - 2.0 * t))
        }),
    ];
    let (at, seen) = places();
    let programs: Vec<Program> = all.iter().map(|(body, _)| draws(body)).collect();
    let Some(got) = colors(&programs, &at) else { return };
    for ((body, want), got) in all.iter().zip(got) {
        for (p, got) in seen.iter().zip(got) {
            let want = want(*p).clamp(Vec3::ZERO, Vec3::ONE);
            assert!(got.distance(want) < 2e-3, "{body} at {p}: {got} and not {want}");
        }
    }
}

#[test]
fn noise_and_cells_stay_in_their_range_and_differ_over_the_part() {
    let all = [
        "c = noise(\"uperlin\", P * 3);",
        "c = 0.5 + 0.5 * noise(\"perlin\", P * 3);",
        "c = noise(\"uperlin\", P * 3, 0.7);",
        "c = cellnoise(P * 3);",
        "c = color(noise(\"cell\", P * 3));",
    ];
    let (at, _) = places();
    let Some(got) = colors(&all.map(draws), &at) else { return };
    for (body, got) in all.iter().zip(got) {
        assert!(got.iter().all(|c| c.min_element() >= 0.0 && c.max_element() <= 1.0), "{body}: {got:?}");
        assert!(got[1..].iter().any(|c| c.distance(got[0]) > 0.02), "{body}: {got:?}");
    }
}

#[test]
fn the_unit_sets_how_many_mm_the_script_counts_in_and_a_place_comes_back_in_mm() {
    let code = "shader S(point a = point(0), output color c = 0, output point q = 0) { c = a[0] * 0.1; q = P * 2; }";
    let whole = |unit: f32| {
        let place = json!({"id": "g", "type": "position"});
        color_of(json!([place, node(code, json!({UNIT: unit}), json!({"a": "g:body"}))]), "s:c")
    };
    let twice = |unit: f32| {
        let mut first = node(code, json!({UNIT: unit}), json!({}));
        first["id"] = json!("f");
        color_of(json!([first, node(code, json!({UNIT: 1.0}), json!({"a": "f:q"}))]), "s:c")
    };
    let (at, seen) = places();
    let Some(got) = colors(&[whole(1.0), whole(10.0), twice(1.0), twice(10.0)], &at) else { return };
    for (got, by) in got.iter().zip([1.0, 0.1, 2.0, 2.0]) {
        for (p, got) in seen.iter().zip(got) {
            let want = (p.x * by).clamp(0.0, 1.0);
            assert!((got.x - want).abs() < 2e-3, "{by}: {got} at {p}");
        }
    }
}

#[test]
fn the_sockets_are_the_scripts_own() {
    let r = read(
        "shader S(float width = 5 [[ string label = \"Ring width\", float min = 1, float max = 9 ]], int count = 3,
            int on = 1 [[ string widget = \"checkBox\" ]], color tint = color(1, 0, 0), vector way = 0,
            float unit = 1, output color c = 0, output float h = 0, output vector v = 0) { c = tint; }",
    );
    assert!(r.script.is_ok(), "{:?}", r.script.as_ref().err());
    let got: Vec<_> = r.inputs.iter().map(|i| (i.key, i.socket)).collect();
    let want = [
        ("width", Socket::Float),
        ("count", Socket::Whole),
        ("on", Socket::Switch),
        ("tint", Socket::Color),
        ("way", Socket::Vector),
        ("unit_", Socket::Float),
    ];
    assert_eq!(got, want, "an input may not take the name of the node's own settings");
    assert_eq!((r.inputs[0].lo, r.inputs[0].hi, r.inputs[0].default), (1.0, 9.0, 5.0));
    assert_eq!(r.outputs, [("c", Socket::Color), ("h", Socket::Float), ("v", Socket::Vector)]);
    let g = graph(vec![node(&r.source, json!({}), json!({}))], "s:c");
    let n = g.node("s").unwrap();
    assert_eq!(label(n, "width", false).as_deref(), Some("Ring width"));
    assert_eq!(label(n, "code", false), None);
    assert_eq!(default_colour(n, "tint"), 0xff0000);
    let r = read("shader S(float tintColor = 0, color tint = 0, output color c = 0) { c = tint * tintColor; }");
    let keys: Vec<_> = r.inputs.iter().map(|i| i.key).collect();
    assert_eq!(keys, ["tintColor", "tint_"], "a color is kept under a name of its own");
}

#[test]
fn the_starter_reads_and_gives_what_the_spec_names() {
    let r = read(STARTER);
    let spec: Vec<_> = SPECS[0].outputs.to_vec();
    assert_eq!(r.outputs, spec);
    let bare = json!([{"id": "s", "type": SCRIPT}]);
    let p = color_of(bare.clone(), "s");
    assert!(p.ops() > 5 && p.ops() < 60, "{} steps", p.ops());
    let (at, _) = places();
    let Some(got) = colors(&[p, color_of(bare, "s:value")], &at) else { return };
    assert!(got[0].iter().chain(&got[1]).all(|c| c.is_finite()));
    assert!(got[1][0].distance(got[1][1]) > 0.01, "{:?}", got[1]);
}

#[test]
fn what_a_node_holds_reaches_the_script_as_known_values() {
    let code =
        "shader S(int n = 2, float k = 0.1, color t = color(1, 1, 1), int on = 0 [[ string widget = \"boolean\" ]],
        output color c = 0) { for (int i = 0; i < n; i++) c += k * t; if (on) c = 1 - c; }";
    let one = |params: Value| color_of(json!([node(code, params, json!({}))]), "s:c");
    let all = [one(json!({})), one(json!({"n": 5})), one(json!({"n": 3, "k": 0.2, "tColor": "#ff0000", "on": 1}))];
    let (at, _) = places();
    let Some(got) = colors(&all, &at[..1]) else { return };
    assert!(got[0][0].distance(even(0.2)) < 1e-3, "{:?}", got[0]);
    assert!(got[1][0].distance(even(0.5)) < 1e-3, "{:?}", got[1]);
    assert!(got[2][0].distance(vec3(0.4, 1.0, 1.0)) < 1e-3, "{:?}", got[2]);
}

#[test]
fn a_wire_with_a_known_number_drives_a_loop_and_one_that_varies_is_told() {
    let code = "shader S(int n = 2, output color c = 0) { for (int i = 0; i < n; i++) c += 0.1; }";
    let value = json!({"id": "v", "type": "value", "params": {"value": 4}});
    let g = graph(vec![value.clone(), node(code, json!({}), json!({"n": "v"}))], "s:c");
    assert_eq!(trouble(&g, g.node("s").unwrap()), None);
    let noise = json!({"id": "v", "type": "noise"});
    let g = graph(vec![noise, node(code, json!({}), json!({"n": "v:value"}))], "s:c");
    let r = report(&g);
    let e = trouble(&g, g.node("s").unwrap());
    assert_eq!(e.is_some(), !r.undrawn.is_empty() || !r.too_big.is_empty(), "{e:?} {:?} {:?}", r.undrawn, r.too_big);
    let p = color_of(json!([value, node(code, json!({}), json!({"n": "v"}))]), "s:c");
    let Some(got) = colors(&[p], &places().0[..1]) else { return };
    assert!(got[0][0].distance(even(0.4)) < 1e-3, "{:?}", got[0]);
}

#[test]
fn a_script_that_does_not_read_is_left_undrawn_and_says_where() {
    let g = graph(vec![node("shader S(output color c = 0)\n{\n    c = nothing;\n}", json!({}), json!({}))], "s:c");
    let e = trouble(&g, g.node("s").unwrap()).unwrap();
    assert_eq!((e.line, e.why.parts().0), (3, "unknown"));
    assert!(compile(&g).ops() == 0 || !report(&g).undrawn.is_empty());
}

#[test]
fn a_new_script_keeps_the_wires_it_still_has_sockets_for() {
    let first = "shader S(float a = 0, float b = 0, output color c = 0, output float h = 0) { c = a; h = b; }";
    let then = "shader S(float b = 0, output color c = 0) { c = b; }";
    let noise = json!({"id": "v", "type": "noise"});
    let mut g = graph(vec![noise, node(first, json!({}), json!({"a": "v:value", "b": "v:value"}))], "s:c");
    g.apply(&Edit::Link { from: "s:h".into(), to: "bsdf".into(), input: "roughness".into() }).unwrap();
    g.apply(&Edit::Params { id: "s".into(), values: vec![(CODE.into(), json!(then))] }).unwrap();
    let links: Vec<_> = g.node("s").unwrap().links.keys().cloned().collect();
    assert_eq!(links, ["b"]);
    let material = &g.node("bsdf").unwrap().links;
    assert!(material.contains_key("baseColor") && !material.contains_key("roughness"), "{material:?}");
}

fn linked(g: &Graph, id: &str) -> Vec<(String, String)> {
    g.node(id).unwrap().links.iter().map(|(k, f)| (k.clone(), f.clone())).collect()
}

#[test]
fn a_wire_stays_with_the_output_it_was_drawn_from() {
    let code = |outs: &str| format!("shader S({outs}) {{ }}");
    let wire = |links: Value| {
        let mut g = graph(vec![node(&code("output color c = 0, output float h = 0"), json!({}), json!({}))], "s:c");
        for (input, from) in links.as_object().unwrap() {
            g.apply(&Edit::Link { from: from.as_str().unwrap().into(), to: "bsdf".into(), input: input.into() })
                .unwrap();
        }
        g
    };
    let rewrite = |g: &mut Graph, outs: &str| {
        g.apply(&Edit::Param { id: "s".into(), key: CODE.into(), value: json!(code(outs)) }).unwrap();
        linked(g, "bsdf")
    };
    let is = |k: &str, f: &str| (k.to_string(), f.to_string());
    let mut g = wire(json!({"roughness": "s:h"}));
    g.node_mut("bsdf").unwrap().links.insert("baseColor".into(), "s".into());
    // The other way round, the first output is another one.
    let turned = rewrite(&mut g, "output float h = 0, output color c = 0");
    assert_eq!(turned, [is("baseColor", "s:c"), is("roughness", "s")]);
    assert_eq!(rewrite(&mut g, "output float h = 0"), [is("roughness", "s")]);
    assert_eq!(rewrite(&mut g, "output float other = 0"), []);
    // Text that does not read leaves the wires for the next that does.
    let mut g = wire(json!({"roughness": "s:h"}));
    let before = linked(&g, "bsdf");
    assert_eq!(rewrite(&mut g, "output"), before);
}

#[test]
fn a_wire_goes_when_its_input_becomes_a_check_box() {
    let of = |a: &str| format!("shader S({a}, output color c = 0) {{ c = a; }}");
    let noise = json!({"id": "v", "type": "noise"});
    let mut g = graph(vec![noise, node(&of("float a = 0"), json!({}), json!({"a": "v:value"}))], "s:c");
    let mut set = |a: &str| {
        g.apply(&Edit::Param { id: "s".into(), key: CODE.into(), value: json!(of(a)) }).unwrap();
        linked(&g, "s").len()
    };
    assert_eq!(set("color a = 0"), 1);
    assert_eq!(set("int a = 0 [[ string widget = \"checkBox\" ]]"), 0);
}

#[test]
fn a_script_fed_by_itself_ends() {
    let code = "shader S(float a = 0, output color c = 0) { c = a + P[0]; }";
    let g = graph(
        vec![
            node(code, json!({}), json!({"a": "m"})),
            json!({"id": "m", "type": "math", "in": {"a": "s:c"}, "params": {"op": "add"}}),
        ],
        "s:c",
    );
    assert!(!report(&g).undrawn.is_empty());
}

#[test]
fn a_script_past_what_fits_is_told_as_too_big() {
    let sum: String = (0..200).map(|i| format!("c += sin(P[0] * {}.5 + {i});\n", i + 1)).collect();
    let g = graph(vec![node(&format!("shader S(output color c = 0) {{ {sum} }}"), json!({}), json!({}))], "s:c");
    let r = report(&g);
    assert!(!r.too_big.is_empty(), "{:?}", r.undrawn);
}

#[test]
fn many_values_held_at_once_draw_as_they_would_one_by_one() {
    let mut body: String = (0..14).map(|i| format!("float v{i} = sin(P[0] * {i}.3 + P[1]);\n")).collect();
    body += "c = 0.5 + 0.02 * (0";
    for i in 0..14 {
        body += &format!(" + v{i} * v{}", 13 - i);
    }
    body += ");";
    let (at, seen) = places();
    let Some(got) = colors(&[draws(&body)], &at) else { return };
    for (p, got) in seen.iter().zip(&got[0]) {
        let v = |i: i32| (p.x * (i as f32 + 0.3) + p.y).sin();
        let want = 0.5 + 0.02 * (0..14).map(|i| v(i) * v(13 - i)).sum::<f32>();
        assert!((got.x - want).abs() < 2e-3, "{got} {want}");
    }
}
