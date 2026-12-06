use serde_json::json;

use super::{compile, LEN};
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
fn a_graph_too_big_for_the_program_is_left_out_whole() {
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
