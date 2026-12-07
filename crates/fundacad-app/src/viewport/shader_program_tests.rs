use serde_json::json;

use super::{compile, compile_report, drawn, LEN};
use crate::viewport::material::finish_of;
use crate::viewport::shader_graph::Graph;

fn ops(p: &super::Program) -> Vec<u32> {
    (0..p.ops()).map(|i| p.0[1 + 2 * i][0] as u32).collect()
}

#[test]
fn a_material_without_a_graph_has_no_program() {
    assert!(compile(&Graph::implicit()).is_empty());
    let f = finish_of(&json!({"id": "m", "color": "#808080"})).unwrap();
    assert!(f.graph.is_empty() && f.graph.used().is_empty());
}

#[test]
fn noise_into_roughness_and_a_wave_through_a_ramp_into_base_colour_and_bump() {
    let g = Graph::of_json(&json!({"nodes": [
        {"id": "n", "type": "noise", "params": {"scale": 3}},
        {"id": "w", "type": "wave", "params": {"scale": 4, "angle": 0.5}},
        {"id": "r", "type": "ramp", "in": {"t": "w"}, "params": {"colorA": "#000000", "colorB": "#ffffff"}},
        {"id": "b", "type": "bump", "in": {"height": "w"}, "params": {"strength": 0.4, "distance": 2}},
        {"id": "bsdf", "type": "principled", "in": {"roughness": "n", "baseColor": "r", "normal": "b"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"}))
    .unwrap();
    let p = compile(&g);
    let got = ops(&p);
    assert!(got.contains(&2) && got.contains(&4) && got.contains(&8), "{got:?}");
    assert!(got.contains(&20) && got.contains(&21) && got.contains(&23), "{got:?}");
    assert_eq!(got.iter().filter(|o| **o == 4).count(), 1, "the wave feeding two inputs runs once");
    let noise = (0..p.ops()).find(|i| p.0[1 + 2 * i][0] == 2.0).unwrap();
    assert_eq!(p.0[2 + 2 * noise][0], 3.0, "the noise keeps its scale");
    let bump = (0..p.ops()).find(|i| p.0[1 + 2 * i][0] == 23.0).unwrap();
    assert_eq!(&p.0[2 + 2 * bump][..2], &[0.4, 2.0]);
}

#[test]
fn a_muted_source_leaves_the_material_value() {
    let g = Graph::of_json(&json!({"nodes": [
        {"id": "n", "type": "noise", "muted": true},
        {"id": "bsdf", "type": "principled", "in": {"roughness": "n"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"}))
    .unwrap();
    assert!(compile(&g).is_empty());
}

#[test]
fn an_input_whose_chain_is_too_long_is_left_out() {
    let mut nodes = vec![json!({"id": "v0", "type": "value"})];
    for i in 1..40 {
        nodes.push(json!({"id": format!("v{i}"), "type": "math", "in": {"a": format!("v{}", i - 1)}}));
    }
    nodes.push(json!({"id": "bsdf", "type": "principled", "in": {"roughness": "v39"}}));
    nodes.push(json!({"id": "out", "type": "output", "in": {"surface": "bsdf"}}));
    let p = compile(&Graph::of_json(&json!({"nodes": nodes, "output": "out"})).unwrap());
    assert!(p.is_empty());
    assert_eq!(p.0.len(), LEN);
}

fn principled(nodes: Vec<serde_json::Value>, links: serde_json::Value) -> Graph {
    let mut nodes = nodes;
    nodes.push(json!({"id": "bsdf", "type": "principled", "in": links}));
    nodes.push(json!({"id": "out", "type": "output", "in": {"surface": "bsdf"}}));
    Graph::of_json(&json!({"nodes": nodes, "output": "out"})).unwrap()
}

#[test]
fn a_stored_loop_compiles_without_overflowing() {
    let g = principled(
        vec![
            json!({"id": "a", "type": "math", "in": {"a": "b"}}),
            json!({"id": "b", "type": "math", "in": {"a": "a"}}),
            json!({"id": "s", "type": "math", "in": {"a": "s"}}),
            json!({"id": "n", "type": "noise"}),
        ],
        json!({"roughness": "a", "metallic": "s", "baseColor": "n"}),
    );
    let (p, skipped) = compile_report(&g);
    assert_eq!(ops(&p), vec![2, 20]);
    assert_eq!(skipped, vec!["roughness", "metallic"]);
}

#[test]
fn registers_are_reused_so_many_default_inputs_fit() {
    let mut nodes = vec![json!({"id": "m0", "type": "math", "params": {"b": 0.0}})];
    for i in 1..10 {
        nodes.push(json!({"id": format!("m{i}"), "type": "math", "in": {"a": format!("m{}", i - 1)}, "params": {"b": i as f64 * 0.01}}));
    }
    let (p, skipped) = compile_report(&principled(nodes, json!({"roughness": "m9"})));
    assert!(skipped.is_empty(), "{skipped:?}");
    assert!(!p.is_empty());
    for i in 0..p.ops() {
        let h = p.0[1 + 2 * i];
        assert!(h[1] < 11.0 || h[0] >= 20.0, "op {i} writes register {}", h[1]);
    }
}

#[test]
fn an_unknown_node_drops_only_its_input_and_linked_inputs_not_drawn_are_named() {
    let g = principled(
        vec![
            json!({"id": "x", "type": "someday"}),
            json!({"id": "w", "type": "wave"}),
            json!({"id": "v", "type": "value"}),
        ],
        json!({"roughness": "x", "baseColor": "w", "ior": "v"}),
    );
    let (p, skipped) = compile_report(&g);
    assert_eq!(ops(&p), vec![4, 20]);
    assert_eq!(skipped, vec!["ior", "roughness"]);
}

#[test]
fn a_colour_ramp_keeps_its_own_start_colour_when_another_node_shares_the_value() {
    let g = principled(
        vec![
            json!({"id": "n", "type": "noise"}),
            json!({"id": "c", "type": "colorramp", "in": {"t": "n"}, "params": {"stops": "0:#000000;1:#ffffff"}}),
            json!({"id": "k", "type": "rgb", "params": {"color": "#000000"}}),
        ],
        json!({"baseColor": "c", "roughness": "k"}),
    );
    let p = compile(&g);
    let consts = (0..p.ops()).filter(|i| p.0[1 + 2 * i][0] == 1.0).count();
    assert_eq!(consts, 2);
}

#[test]
fn a_colour_into_a_value_input_is_read_as_its_luminance() {
    let g = principled(
        vec![json!({"id": "c", "type": "rgb", "params": {"color": "#ff0000"}}), json!({"id": "w", "type": "wave"})],
        json!({"roughness": "c", "baseColor": "w"}),
    );
    let p = compile(&g);
    let got = ops(&p);
    assert_eq!(got.iter().filter(|o| **o == 11).count(), 1, "{got:?}");
    let luma = got.iter().position(|o| *o == 11).unwrap();
    let rough = got.iter().position(|o| *o == 21).unwrap();
    assert!(luma < rough);
    assert_eq!(p.0[1 + 2 * rough][2], p.0[1 + 2 * luma][1], "roughness reads the luminance");
    assert!(!got.contains(&12), "a value into a colour needs no op, it is grey already");
    assert_eq!(compile_report(&g).1, Vec::<&str>::new());
}

#[test]
fn a_pattern_into_the_normal_bumps_as_a_default_bump_node() {
    let g = principled(vec![json!({"id": "n", "type": "noise"})], json!({"normal": "n"}));
    let (p, skipped) = compile_report(&g);
    assert!(skipped.is_empty(), "{skipped:?}");
    let got = ops(&p);
    assert_eq!(got, vec![2, 23]);
    assert_eq!(&p.0[2 + 2 * 1][..2], &[1.0, 1.0], "the Bump node's default strength and distance");

    let g = principled(
        vec![json!({"id": "c", "type": "ramp", "in": {"t": "n"}}), json!({"id": "n", "type": "noise"})],
        json!({"normal": "c"}),
    );
    let got = ops(&compile(&g));
    assert_eq!(got.last(), Some(&23));
    assert_eq!(got[got.len() - 2], 11, "a colour height is its luminance: {got:?}");

    let g = principled(
        vec![
            json!({"id": "c", "type": "rgb"}),
            json!({"id": "b", "type": "bump", "in": {"height": "c"}, "params": {"strength": 0.3}}),
        ],
        json!({"normal": "b"}),
    );
    let got = ops(&compile(&g));
    assert_eq!(got, vec![1, 11, 23], "a colour into the Bump node's height");
}

#[test]
fn every_op_the_compiler_emits_is_one_the_interpreter_runs() {
    let wgsl = fundacad_tracer::GRAPH_WGSL;
    for code in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 20, 21, 22, 23] {
        assert!(wgsl.contains(&format!("case {code}u:")), "op {code}");
    }
}

#[test]
fn the_glass_and_scatter_detail_inputs_are_named_when_linked_and_cannot_be_plugged() {
    let keys = ["dispersion", "tint", "tintDepth", "subsurfaceRadiusR", "subsurfaceRadiusG", "subsurfaceRadiusB"];
    for key in keys {
        let nodes = vec![json!({"id": "v", "type": "value"}), json!({"id": "c", "type": "rgb"})];
        let src = if key == "tint" { "c" } else { "v" };
        let (_, skipped) = compile_report(&principled(nodes, json!({ key: src })));
        assert_eq!(skipped, vec![key]);
        assert!(!drawn(key), "{key}");
    }
    for key in ["baseColor", "roughness", "metallic", "normal"] {
        assert!(drawn(key), "{key}");
    }
}

#[test]
fn every_material_input_is_either_drawn_or_named_when_left_undrawn() {
    let spec = crate::viewport::shader_graph::spec(crate::viewport::shader_graph::PRINCIPLED).unwrap();
    for input in spec.inputs {
        let nodes = vec![json!({"id": "v", "type": "value"}), json!({"id": "c", "type": "rgb"})];
        let src = if input.key == "baseColor" || input.key == "tint" { "c" } else { "v" };
        let (_, skipped) = compile_report(&principled(nodes, json!({ input.key: src })));
        assert_eq!(skipped.contains(&input.key), !drawn(input.key), "{}", input.key);
    }
}
