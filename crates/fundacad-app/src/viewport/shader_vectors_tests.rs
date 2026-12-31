use glam::{Quat, Vec3};
use serde_json::{json, Value};

use super::super::{
    compile, preview, Program, BRUSHED, MATH, OUT_BASE, OUT_HEIGHT, OUT_NORMAL, PICTURE, SCRATCHES, VORONOI, WAVE,
};
use super::*;
use crate::viewport::shader_graph::{conversion, Edit};
use crate::viewport::shader_guide::best_input;

/// A graph of `nodes` whose `from` feeds the Material node's `input`.
fn graph(nodes: Value, input: &str, from: &str) -> Graph {
    let mut all = nodes.as_array().unwrap().clone();
    all.push(json!({"id": "bsdf", "type": "principled", "in": {input: from}}));
    all.push(json!({"id": "out", "type": "output", "in": {"surface": "bsdf"}}));
    Graph::of_json(&json!({"nodes": all, "output": "out"})).unwrap()
}

fn codes(p: &Program) -> Vec<f32> {
    (0..p.ops()).map(|i| p.0[1 + 2 * i][0]).collect()
}

fn row(p: &Program, code: f32) -> [f32; 4] {
    let i = codes(p).iter().position(|c| *c == code).unwrap_or_else(|| panic!("no op {code} in {:?}", codes(p)));
    p.0[2 + 2 * i]
}

/// The color a graph of known values alone comes to.
fn known(nodes: Value, from: &str) -> [f32; 3] {
    let p = compile(&graph(nodes, "baseColor", from));
    assert_eq!(codes(&p), [CONST, OUT_BASE], "everything folds");
    let [r, g, b, _] = row(&p, CONST);
    [r, g, b]
}

#[test]
fn sockets_convert_as_the_wire_says_and_a_bump_only_goes_into_a_normal() {
    use Socket::*;
    assert_eq!(conversion(Float, Vector), Some(Convert::Fill));
    assert_eq!(conversion(Vector, Float), Some(Convert::Length));
    assert_eq!(conversion(Vector, Whole), Some(Convert::Length));
    assert_eq!(conversion(Color, Vector), Some(Convert::AsIs));
    assert_eq!(conversion(Vector, Color), Some(Convert::AsIs));
    assert_eq!(conversion(Vector, Normal), Some(Convert::AsIs));
    assert_eq!(conversion(Float, Whole), Some(Convert::Round));
    assert_eq!(conversion(Float, Normal), Some(Convert::Height));
    for to in [Float, Whole, Color, Vector, Shader] {
        assert_eq!(conversion(Normal, to), None, "{to:?}");
    }
}

#[test]
fn a_pattern_wired_to_the_place_in_the_model_compiles_as_one_without_a_wire() {
    for (kind, pattern) in
        [("noise", NOISE), ("voronoi", VORONOI), ("wave", WAVE), ("scratches", SCRATCHES), ("brushed", BRUSHED)]
    {
        let image = json!({"image": "0123456789abcdef0123456789abcdef"});
        let node = |links: Value| json!([{"id": "p", "type": "position"}, {"id": "n", "type": kind, "params": image, "in": links}]);
        let own = compile(&graph(node(json!({})), "baseColor", "n"));
        assert!(!codes(&own).contains(&AT) && !own.is_empty(), "{kind}");
        assert_eq!(compile(&graph(node(json!({"position": "p"})), "baseColor", "n")), own, "{kind}");
        let body = compile(&graph(node(json!({"position": "p:body"})), "baseColor", "n"));
        let steps = codes(&body);
        let of = |code: f32| steps.iter().position(|c| *c == code).unwrap();
        assert!(steps[0] == PLACE && of(AT) < of(pattern), "{kind}: {steps:?}");
        assert_eq!((row(&body, PLACE)[0], row(&body, AT)[0]), (1.0, 1.0), "{kind}");
    }
}

#[test]
fn a_pattern_without_a_wire_after_a_moved_one_goes_back_to_the_surface_point() {
    let p = compile(&graph(
        json!([
            {"id": "p", "type": "position"},
            {"id": "a", "type": "wave", "in": {"position": "p:body"}},
            {"id": "b", "type": "wave"},
            {"id": "m", "type": "math", "in": {"a": "a", "b": "b"}}
        ]),
        "baseColor",
        "m",
    ));
    assert_eq!(codes(&p), [PLACE, AT, WAVE, AT, WAVE, MATH, OUT_BASE]);
    assert_eq!((p.0[4][0], p.0[8][0]), (1.0, 0.0), "set, then taken back");
}

#[test]
fn a_noise_bends_a_wave_and_the_bump_reads_the_bent_height() {
    let p = compile(&graph(
        json!([
            {"id": "p", "type": "position"},
            {"id": "n", "type": "noise", "params": {"scale": 7}},
            {"id": "s", "type": "vectormath", "params": {"op": "scale", "t": 5}, "in": {"a": "n"}},
            {"id": "add", "type": "vectormath", "in": {"a": "p", "b": "s"}},
            {"id": "w", "type": "wave", "in": {"position": "add"}},
            {"id": "b", "type": "bump", "in": {"height": "w"}}
        ]),
        "normal",
        "b",
    ));
    assert_eq!(codes(&p), [PLACE, NOISE, CONST, MATH, MATH, AT, WAVE, OUT_HEIGHT]);
}

#[test]
fn known_values_split_combine_and_calculate_as_written() {
    let math = |op: &str, more: Value| {
        let mut params = json!({"op": op, "aX": 0.5, "aY": 0.25, "aZ": 0.75, "bX": 0.25, "bY": 0.5, "bZ": 0.125});
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        known(json!([{"id": "v", "type": "vectormath", "params": params}]), "v")
    };
    let close = |got: [f32; 3], want: [f32; 3], what: &str| {
        assert!(got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-5), "{what}: {got:?} not {want:?}");
    };
    close(math("add", json!({})), [0.75, 0.75, 0.875], "add");
    close(math("subtract", json!({})), [0.25, -0.25, 0.625], "subtract");
    close(math("multiply", json!({})), [0.125, 0.125, 0.09375], "multiply");
    close(math("scale", json!({"t": 2})), [1.0, 0.5, 1.5], "scale");
    close(math("dot", json!({})), [0.34375; 3], "dot");
    close(math("cross", json!({})), [-0.34375, 0.125, 0.1875], "cross");
    close(math("length", json!({})), [0.875f32.sqrt(); 3], "length");
    close(math("distance", json!({})), [0.515_625f32.sqrt(); 3], "distance");
    close(math("reflect", json!({"bX": 0, "bY": 0, "bZ": 0})), [0.5, 0.25, -0.75], "no direction counts as z");

    let split = json!([
        {"id": "c", "type": "combine", "params": {"x": 0.2, "y": 0.4, "z": 0.6}},
        {"id": "s", "type": "split", "in": {"vector": "c:color"}},
        {"id": "back", "type": "combine", "in": {"x": "s:z", "y": "s", "z": "s:y"}}
    ]);
    close(known(split, "back:color"), [0.6, 0.2, 0.4], "split and combined in another order");
}

#[test]
fn a_switch_passes_on_the_input_its_number_names_and_holds_at_either_end() {
    let pick = |n: f32| {
        known(
            json!([
                {"id": "x", "type": "combine", "params": {"x": 0.1, "y": 0.2, "z": 0.3}},
                {"id": "s", "type": "switch", "in": {"i1": "x"},
                 "params": {"kind": "asColor", "count": 3, "pick": n, "i2Color": "#ff0000", "i3Color": "#0000ff"}}
            ]),
            "s",
        )
    };
    let first = [0.1, 0.2, 0.3];
    assert_eq!([pick(-4.0), pick(1.0), pick(1.4)], [first; 3]);
    assert_eq!([pick(1.6), pick(2.0)], [[1.0, 0.0, 0.0]; 2]);
    assert_eq!([pick(3.0), pick(9.0)], [[0.0, 0.0, 1.0]; 2]);

    let nodes = json!([
        {"id": "n", "type": "noise"},
        {"id": "s", "type": "switch", "in": {"pick": "n"}, "params": {"count": 3, "i1": 0.1, "i2": 0.2, "i3": 0.3}}
    ]);
    let p = compile(&graph(nodes, "roughness", "s"));
    let steps: Vec<f32> = (0..p.ops()).filter(|i| p.0[1 + 2 * i][0] == CHOOSE).map(|i| p.0[2 + 2 * i][1]).collect();
    assert_eq!(steps, [2.0, 3.0], "a number only known at the surface is compared with each input's own");
}

#[test]
fn a_normal_map_draws_without_a_vector_step() {
    let nodes = json!([{"id": "i", "type": "picture", "params": {"use": "asNormal"}}]);
    assert_eq!(codes(&compile(&graph(nodes, "normal", "i:normal"))), [CONST, PICTURE, OUT_NORMAL]);
}

#[test]
fn a_switch_of_vectors_holds_three_numbers_for_each_input_without_a_wire() {
    let nodes = json!([
        {"id": "x", "type": "combine", "params": {"x": 0.1, "y": 0.2, "z": 0.3}},
        {"id": "s", "type": "switch", "in": {"i1": "x"},
         "params": {"kind": "asVector", "pick": 2, "i2X": 0.4, "i2Y": 0.5, "i2Z": 0.6}}
    ]);
    assert_eq!(known(nodes.clone(), "s"), [0.4, 0.5, 0.6]);
    let mut g = graph(nodes, "baseColor", "s");
    let shown = |g: &Graph| {
        let n = g.node("s").unwrap();
        n.spec().unwrap().params.iter().map(|p| p.0).filter(|k| n.shows(k)).collect::<Vec<_>>()
    };
    assert_eq!(shown(&g), ["kind", "count", "i2X", "i2Y", "i2Z"]);
    g.set_param("s", "kind", json!("asValue"));
    assert_eq!(shown(&g), ["kind", "count"]);
}

#[test]
fn a_wire_past_the_count_of_a_switch_blocks_no_link_and_goes_when_it_would_close_a_loop() {
    let nodes = json!([
        {"id": "m", "type": "mapping"},
        {"id": "c", "type": "combine"},
        {"id": "s", "type": "switch", "in": {"i4": "m", "i5": "c"}, "params": {"kind": "asVector", "count": 6}}
    ]);
    let mut g = graph(nodes, "baseColor", "s");
    assert!(g.link("s", "m", "position").is_err(), "a wire in view still counts");
    g.set_param("s", "count", json!(2));
    assert_eq!(g.can_link("s", "m", "position"), Ok(()));
    let wires = |g: &Graph| g.node("s").unwrap().links.keys().cloned().collect::<Vec<_>>();
    assert_eq!(wires(&g), ["i4", "i5"], "kept while the count is low");
    g.link("s", "m", "position").unwrap();
    assert_eq!(wires(&g), ["i5"], "only the one that would close a loop goes");
    g.set_param("s", "count", json!(6));
    assert!(!compile(&g).is_empty());
}

#[test]
fn a_switch_and_the_vector_math_show_only_what_they_read() {
    let mut g = Graph::implicit();
    let s = g.add("switch", (0.0, 0.0)).unwrap();
    let keys = |g: &Graph, id: &str| g.node(id).unwrap().inputs().iter().map(|i| i.key).collect::<Vec<_>>();
    assert_eq!(keys(&g, &s), ["pick", "i1", "i2"]);
    g.set_param(&s, "count", json!(4));
    g.set_param(&s, "kind", json!("asVector"));
    assert_eq!(keys(&g, &s), ["pick", "i1", "i2", "i3", "i4"]);
    let n = g.node(&s).unwrap();
    assert_eq!((n.output(), n.input("i3").unwrap().socket), (Some(Socket::Vector), Socket::Vector));
    assert_eq!(
        (n.input("pick").unwrap().hi, n.whole("pick"), n.whole("count"), n.whole("i1")),
        (4.0, true, true, false)
    );

    let v = g.add("vectormath", (0.0, 0.0)).unwrap();
    for (op, takes, gives) in [
        ("add", &["a", "b"][..], Socket::Vector),
        ("scale", &["a", "t"], Socket::Vector),
        ("turnabout", &["a", "b", "angle"], Socket::Vector),
        ("normalize", &["a"], Socket::Vector),
        ("length", &["a"], Socket::Float),
        ("dot", &["a", "b"], Socket::Float),
    ] {
        g.set_param(&v, "op", json!(op));
        assert_eq!(keys(&g, &v), takes, "{op}");
        let n = g.node(&v).unwrap();
        assert_eq!((n.output(), n.shows("aX"), n.shows("bX")), (Some(gives), true, takes.contains(&"b")), "{op}");
    }
    g.link(&s, &v, "a").unwrap();
    assert!(!g.node(&v).unwrap().shows("aX"), "a wire takes the place of the three numbers");
}

#[test]
fn a_vector_math_wire_stays_when_its_operation_gives_a_number_instead() {
    let mut g = graph(json!([{"id": "v", "type": "vectormath"}]), "baseColor", "v");
    g.apply(&Edit::Param { id: "v".into(), key: "op".into(), value: json!("dot") }).unwrap();
    assert_eq!(g.link_conversion("bsdf", "baseColor"), Some(Convert::Gray));
}

#[test]
fn a_vector_drives_the_normal_and_a_bump_stays_out_of_the_vector_inputs() {
    let p = compile(&graph(json!([{"id": "d", "type": "direction"}]), "normal", "d:view"));
    assert_eq!(codes(&p), [VIEW, NORMAL, OUT_NORMAL]);
    let mut g = graph(json!([{"id": "b", "type": "bump"}, {"id": "m", "type": "mapping"}]), "baseColor", "m");
    assert!(g.link("b", "m", "position").is_err());
}

#[test]
fn only_a_vector_let_go_over_a_pattern_goes_into_its_position() {
    let g = graph(json!([{"id": "w", "type": "wave"}]), "baseColor", "w");
    assert_eq!(best_input(&g, "w", Socket::Vector), Some("position"));
    assert_eq!(best_input(&g, "w", Socket::Float), None);
    assert_eq!(best_input(&g, "w", Socket::Color), None);
}

#[test]
fn a_node_set_to_nothing_adds_no_step() {
    let nodes = json!([{"id": "m", "type": "mapping"}, {"id": "w", "type": "wave", "in": {"position": "m"}}]);
    assert_eq!(codes(&compile(&graph(nodes, "roughness", "w"))), [WAVE, OUT_ROUGH]);
}

/// The interpreter on the GPU against the same sums done here, on a surface that is not square to any axis.
#[test]
fn the_renderers_calculate_what_the_nodes_say() {
    let Ok(gpu) = fundacad_tracer::graph_preview::GraphPreview::new(None) else {
        eprintln!("no GPU, the vector steps are not checked");
        return;
    };
    let n = Vec3::new(0.0, -(0.6f32.sin()), 0.6f32.cos());
    let b = Vec3::new(0.3, -0.7, 0.5);
    let u = b.normalize();
    let turned = Quat::from_axis_angle(u, 0.8) * n;
    let q = Quat::from_rotation_z(-0.4) * Quat::from_rotation_y(0.9) * Quat::from_rotation_x(0.3);
    let mapped = q.inverse() * (n - Vec3::new(0.2, 0.1, -0.3)) / Vec3::new(2.0, 0.5, 1.5);
    let math = |op: &str| {
        json!({"id": "v", "type": "vectormath", "in": {"a": "d"},
               "params": {"op": op, "bX": 0.3, "bY": -0.7, "bZ": 0.5, "t": 1.5, "angle": 0.8}})
    };
    let cases = [
        (math("add"), n + b),
        (math("subtract"), n - b),
        (math("multiply"), n * b),
        (math("scale"), n * 1.5),
        (math("dot"), Vec3::splat(n.dot(b))),
        (math("cross"), n.cross(b)),
        (math("length"), Vec3::ONE),
        (math("distance"), Vec3::splat(n.distance(b))),
        (math("normalize"), n),
        (math("reflect"), n - 2.0 * n.dot(u) * u),
        (math("turnabout"), turned),
        (
            json!({"id": "v", "type": "mapping", "in": {"position": "d"}, "params": {
                "moveX": 0.2, "moveY": 0.1, "moveZ": -0.3, "turnX": 0.3, "turnY": 0.9, "turnZ": -0.4,
                "scaleX": 2, "scaleY": 0.5, "scaleZ": 1.5}}),
            mapped,
        ),
        (json!({"id": "v", "type": "combine", "in": {"x": "s:z", "y": "s", "z": "s:y"}}), Vec3::new(n.z, n.x, n.y)),
        (
            json!({"id": "v", "type": "switch", "in": {"pick": "far", "i1": "far", "i2": "d"},
                "params": {"kind": "asVector"}}),
            n,
        ),
    ];
    for (node, want) in cases {
        let nodes = json!([
            {"id": "d", "type": "direction"},
            {"id": "s", "type": "split", "in": {"vector": "d"}},
            {"id": "far", "type": "vectormath", "params": {"op": "scale", "t": 2}, "in": {"a": "d"}},
            node,
            {"id": "less", "type": "vectormath", "params": {"op": "scale", "t": 0.25}, "in": {"a": "v"}},
            {"id": "mid", "type": "vectormath", "params": {"bX": 0.5, "bY": 0.5, "bZ": 0.5}, "in": {"a": "less"}}
        ]);
        let p = compile(&graph(nodes, "baseColor", "mid"));
        assert!(p.ops() > 3, "{node} was worked out before the GPU saw it");
        let px = gpu.render(p.used(), 8, 20.0).unwrap();
        let linear = |c: u8| crate::viewport::look::linear(u32::from(c), 1.0)[2];
        let got = Vec3::new(linear(px[0]), linear(px[1]), linear(px[2]));
        let want = (want * 0.25 + 0.5).clamp(Vec3::ZERO, Vec3::ONE);
        assert!((got - want).abs().max_element() < 0.006, "{node}: {got} not {want}");
    }
}

#[test]
fn a_vector_node_has_a_preview_and_the_step_codes_are_known_to_both_renderers() {
    let g = graph(json!([{"id": "p", "type": "position"}, {"id": "d", "type": "direction"}]), "baseColor", "p");
    assert_eq!(codes(&preview(&g, "p").unwrap()), [PLACE, CONST, CONST, MATH, MATH, OUT_BASE]);
    assert!(preview(&g, "d").is_some());
    for code in CODES {
        assert!(fundacad_tracer::GRAPH_WGSL.contains(&format!("case {code}u:")), "op {code}");
        assert!(!(40.0..50.0).contains(&code), "{code} is kept for other nodes");
    }
}

#[test]
fn a_picture_with_a_place_counts_from_the_body_and_a_noise_beside_it_from_the_model() {
    let nodes = json!([
        {"id": "m", "type": "mapping", "params": {"scaleX": 2.0, "scaleY": 2.0, "scaleZ": 2.0}},
        {"id": "i", "type": "picture", "in": {"position": "m"}},
        {"id": "n", "type": "noise", "in": {"position": "m"}},
        {"id": "x", "type": "mix", "in": {"a": "n", "b": "i:value", "t": "n"}},
    ]);
    let p = compile(&graph(nodes, "roughness", "x"));
    let mut from = vec![];
    for r in p.used()[1..].chunks_exact(2).filter(|r| r[0][0] == PLACE) {
        from.push(r[1][0]);
    }
    from.sort_by(f32::total_cmp);
    assert_eq!(from, [0.0, 1.0], "one node, two places: {:?}", codes(&p));

    let same = |from: &str| {
        let nodes = json!([
            {"id": "p", "type": "position"},
            {"id": "m", "type": "mapping"},
            {"id": "i", "type": "picture", "in": {"position": from}},
        ]);
        compile(&graph(nodes, "baseColor", "i"))
    };
    let bare = compile(&graph(json!([{"id": "i", "type": "picture"}]), "baseColor", "i"));
    for from in ["p", "p:body", "m"] {
        assert_eq!(same(from), bare, "{from} leaves the picture where it is without a wire");
    }
}

#[test]
fn a_mapping_hands_its_turn_to_the_pattern_through_what_bends_it() {
    let turn = |nodes: Value, from: &str| {
        let mut all = nodes;
        let own = json!({"id": "i", "type": "picture", "params": {"use": "asNormal"}, "in": {"position": from}});
        all.as_array_mut().unwrap().push(own);
        let k = row(&compile(&graph(all, "normal", "i:normal")), AT);
        Quat::from_xyzw(k[1], k[2], k[3], (1.0 - k[1] * k[1] - k[2] * k[2] - k[3] * k[3]).max(0.0).sqrt())
    };
    let a = json!({"id": "a", "type": "mapping", "params": {"turnX": 0.4, "turnY": -0.7, "turnZ": 2.9}});
    let b = json!({"id": "b", "type": "mapping", "params": {"turnZ": 1.3}, "in": {"position": "a"}});
    let first = Quat::from_euler(EulerRot::ZYX, 2.9, -0.7, 0.4).inverse();
    let both = Quat::from_rotation_z(-1.3) * first;
    let n = glam::vec3(0.3, -0.5, 0.8);
    let near = |q: Quat, want: Quat| assert!((q * n).distance(want * n) < 1e-3, "{q} {want}");
    near(turn(json!([a]), "a"), first);
    near(turn(json!([a, b]), "b"), both);
    let noise = json!({"id": "n", "type": "noise"});
    let bent = json!({"id": "v", "type": "vectormath", "in": {"a": "n", "b": "b"}});
    near(turn(json!([a, b, noise, bent]), "v"), both);
    near(turn(json!([{"id": "m", "type": "mapping", "params": {"moveX": 3.0}}]), "m"), Quat::IDENTITY);
}

#[test]
fn a_switch_lists_the_wires_it_shows_and_keeps_the_others() {
    let shown = |count: u32| {
        let s =
            json!({"id": "s", "type": "switch", "in": {"pick": "n", "i2": "n", "i4": "n"}, "params": {"count": count}});
        let g = graph(json!([{"id": "n", "type": "noise"}, s]), "roughness", "s");
        let s = g.node("s").unwrap();
        assert_eq!(s.links.len(), 3);
        s.shown_links().map(|(k, _)| k.clone()).collect::<Vec<_>>()
    };
    assert_eq!(
        (shown(2), shown(4)),
        (vec!["i2".to_string(), "pick".into()], vec!["i2".to_string(), "i4".into(), "pick".into()])
    );
}
