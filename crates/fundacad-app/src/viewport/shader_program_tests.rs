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
    let keys = ["dispersion", "tint", "tintDepth", "subsurfaceRadius"];
    for key in keys {
        let nodes = vec![json!({"id": "v", "type": "value"}), json!({"id": "c", "type": "rgb"})];
        let src = if matches!(key, "tint" | "subsurfaceRadius") { "c" } else { "v" };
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

fn roughness_from(node: serde_json::Value) -> super::Program {
    compile(
        &Graph::of_json(&json!({"nodes": [
            node,
            {"id": "bsdf", "type": "principled", "in": {"roughness": "n"}},
            {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
        ], "output": "out"}))
        .unwrap(),
    )
}

#[test]
fn a_stored_noise_without_a_type_compiles_as_before() {
    let old = roughness_from(json!({"id": "n", "type": "noise", "params": {"scale": 3, "detail": 4}}));
    assert_eq!(ops(&old), vec![2, 21]);
    let explicit = roughness_from(json!({"id": "n", "type": "noise",
        "params": {"scale": 3, "detail": 4, "dims": "3d", "kind": "fractal", "lacunarity": 2}}));
    assert_eq!(old, explicit);
    let cells = roughness_from(json!({"id": "n", "type": "voronoi", "params": {"scale": 3, "angle": 1}}));
    assert_eq!(ops(&cells), vec![3, 21]);
}

#[test]
fn noise_kinds_carry_their_settings_and_the_fourth_coordinate() {
    let p = roughness_from(json!({"id": "n", "type": "noise",
        "params": {"dims": "4d", "kind": "ridged", "lacunarity": 3, "offset": 0.8, "gain": 1.5, "w": 0.25}}));
    assert_eq!(ops(&p), vec![1, 1, 12, 21]);
    let h = p.0[1 + 2 * 2];
    assert_eq!((h[2], h[3]), (p.0[1][1], p.0[3][1]), "reads the settings and the fourth coordinate");
    assert_eq!(p.0[2], [3.0, 0.8, 1.5, 2.0 + 8.0 * 2.0], "lacunarity, offset, gain, kind and dims");
    assert_eq!(p.0[4], [0.25; 4]);
    let flat = roughness_from(json!({"id": "n", "type": "noise", "params": {"dims": "2d", "kind": "hetero"}}));
    assert_eq!(ops(&flat), vec![1, 12, 21]);
    assert_eq!(flat.0[2][3], 4.0 + 8.0);
}

#[test]
fn cell_modes_compile_to_the_cell_op() {
    let p = roughness_from(json!({"id": "n", "type": "voronoi", "params": {"metric": "block", "feature": "edge"}}));
    assert_eq!(ops(&p), vec![13, 21]);
    assert_eq!(&p.0[2][1..3], &[1.0, 2.0]);
}

#[test]
fn every_emitted_op_is_interpreted_by_the_shared_interpreter() {
    let wgsl = fundacad_tracer::GRAPH_WGSL;
    for code in super::CODES {
        assert!(wgsl.contains(&format!("case {}u:", code as u32)), "graph.wgsl has no case for op {code}");
    }
    assert_eq!(super::PICTURE, fundacad_tracer::GRAPH_PICTURE_OP, "the tracer looks for it to pick its kernel");
}

#[test]
fn a_preview_ends_at_the_node_it_shows() {
    let g = Graph::of_json(&json!({"nodes": [
        {"id": "n", "type": "noise", "params": {"scale": 3}},
        {"id": "w", "type": "wave"},
        {"id": "r", "type": "colorramp", "in": {"t": "n"}},
        {"id": "m", "type": "math", "in": {"a": "r", "b": "w"}},
        {"id": "b", "type": "bump", "in": {"height": "n"}},
        {"id": "bsdf", "type": "principled", "in": {"roughness": "m", "normal": "b"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"}))
    .unwrap();
    let noise = super::preview(&g, "n").unwrap();
    assert_eq!(ops(&noise), vec![2, 20], "only the noise, into the colour sink");
    let ramp = super::preview(&g, "r").unwrap();
    assert_eq!(ops(&ramp), vec![2, 1, 9, 20], "the ramp and what feeds it, not the wave");
    let last = 1 + 2 * (ramp.ops() - 1);
    assert_eq!(ramp.0[last][2], ramp.0[1 + 2 * 2][1], "the sink reads the ramp's register");
    assert_eq!(ramp.0[last + 1][0], 1.0, "the sink replaces the colour fully");
    assert!(ops(&super::preview(&g, "m").unwrap()).contains(&4));
    assert!(super::preview(&g, "b").is_none() && super::preview(&g, "bsdf").is_none());
}

#[test]
fn a_wave_carries_its_warp_and_an_old_one_has_none() {
    let wave = |params: serde_json::Value| {
        let p =
            compile(&principled(vec![json!({"id": "w", "type": "wave", "params": params})], json!({"roughness": "w"})));
        let at = (0..p.ops()).find(|i| p.0[1 + 2 * i][0] == 4.0).unwrap();
        p.0[2 + 2 * at]
    };
    assert_eq!(wave(json!({"scale": 5, "angle": 0.1, "distortion": 2})), [5.0, 0.1, 2.0, 0.0]);
    assert_eq!(wave(json!({"scale": 5})), [5.0, 0.0, 0.0, 0.0]);
    assert_eq!(wave(json!({"scale": 5, "profile": "rings"})), [5.0, 0.0, 0.0, 1.0]);
    assert_eq!(wave(json!({"scale": 5, "profile": "bands"})), [5.0, 0.0, 0.0, 0.0]);
}

#[test]
fn an_edge_keeps_its_side_width_and_breakup_and_an_occlusion_its_distance() {
    let g = principled(
        vec![
            json!({"id": "n", "type": "noise"}),
            json!({"id": "e", "type": "edge", "in": {"breakup": "n"},
                "params": {"side": "inner", "width": 3.5, "softness": 0.25}}),
            json!({"id": "a", "type": "occlusion", "params": {"reach": 12}}),
        ],
        json!({"roughness": "e", "metallic": "a"}),
    );
    let p = compile(&g);
    let at = |code: f32| (0..p.ops()).find(|i| p.0[1 + 2 * i][0] == code).unwrap();
    let noise = p.0[1 + 2 * at(2.0)][1];
    assert_eq!(p.0[1 + 2 * at(super::EDGE)][2], noise);
    assert_eq!(p.0[2 + 2 * at(super::EDGE)], [3.5, 0.25, 1.0, 1.0]);
    assert_eq!(p.0[2 + 2 * at(super::OCCLUSION)][0], 12.0);
    assert_eq!(fundacad_tracer::wear::reach(&p.0), [0.0, 12.0]);
}

#[test]
fn an_edge_that_feeds_nothing_costs_nothing() {
    let g = principled(vec![json!({"id": "e", "type": "edge"})], json!({}));
    assert!(compile(&g).is_empty());
}

fn pictured(params: serde_json::Value, links: serde_json::Value) -> super::Program {
    compile(
        &Graph::of_json(&json!({"nodes": [
            {"id": "p", "type": "picture", "params": params},
            {"id": "bsdf", "type": "principled", "in": links},
            {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
        ], "output": "out"}))
        .unwrap(),
    )
}

/// The header and settings rows of the first op `code`.
fn op(p: &super::Program, code: u32) -> ([f32; 4], [f32; 4]) {
    let i = (0..p.ops()).find(|i| p.0[1 + 2 * i][0] as u32 == code).unwrap_or_else(|| panic!("no op {code}"));
    (p.0[1 + 2 * i], p.0[2 + 2 * i])
}

#[test]
fn a_picture_carries_its_place_and_its_settings() {
    let p = pictured(
        json!({"width": 42.5, "turn": 0.7, "offsetX": -3, "offsetY": 8, "projection": "cylinder", "axis": "alongX",
               "repeat": "once", "pixels": "sharp", "use": "asData"}),
        json!({"baseColor": "p"}),
    );
    let (head, k) = op(&p, 14);
    assert_eq!(k, [42.5, 0.7, -3.0, 8.0]);
    assert_eq!(head[3], 0.0, "no file yet draws the checker");
    let settings = (0..p.ops()).map(|i| (p.0[1 + 2 * i], p.0[2 + 2 * i])).find(|(h, _)| h[1] == head[2]).unwrap().1;
    assert_eq!(settings[0], (2 | (2 << 4) | (1 << 6) | (1 << 7)) as f32);
}

#[test]
fn only_a_picture_straight_into_the_color_lets_it_through() {
    assert_eq!(op(&pictured(json!({}), json!({"baseColor": "p"})), 20).1[1], 2.0);
    assert_eq!(op(&pictured(json!({}), json!({"baseColor": "p:alpha"})), 20).1[1], 0.0);
}

#[test]
fn the_outputs_of_one_picture_sample_it_once() {
    let p = pictured(json!({}), json!({"baseColor": "p", "roughness": "p:value", "metallic": "p:alpha"}));
    let got = ops(&p);
    assert_eq!(got.iter().filter(|o| **o == 14).count(), 1, "{got:?}");
    assert_eq!(op(&p, 15).1, [0.0, 0.0, 0.0, 1.0]);
    assert!(got.contains(&20) && got.contains(&21) && got.contains(&22), "{got:?}");
}

#[test]
fn a_normal_map_bends_the_surface_only_as_one() {
    let bends = |use_as: &str| ops(&pictured(json!({"use": use_as}), json!({"normal": "p:normal"})));
    assert!(bends("asNormal").contains(&24));
    assert!(!bends("asColor").contains(&24));
    let height = ops(&pictured(json!({}), json!({"normal": "p:value"})));
    assert!(height.contains(&23) && !height.contains(&24), "a value there is a height: {height:?}");
}

#[test]
fn a_placed_program_ends_in_the_body_box() {
    let p = pictured(json!({}), json!({"baseColor": "p"}));
    let n = p.ops();
    let at = p.placed((glam::vec3(-1.0, 2.0, 3.0), glam::vec3(5.0, 4.0, 13.0)));
    assert_eq!(at.0[0], [n as f32, 2.0, 3.0, 8.0]);
    assert_eq!(at.0[1 + 2 * n], [3.0, 1.0, 5.0, 0.0]);
    assert_eq!(at.used().len(), 1 + 2 * n);
    assert!(compile(&Graph::implicit()).placed((glam::Vec3::ZERO, glam::Vec3::ONE)).is_empty());
}
