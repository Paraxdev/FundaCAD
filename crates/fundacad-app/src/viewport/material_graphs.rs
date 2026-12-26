//! The starter materials' node graphs: the variation, wear and grain that make a real surface read as one. Pattern
//! scales are feature sizes in mm, sized for parts of 10 to 200 mm. Plain designer colours stay clean.

use serde_json::{json, Value};

use super::shader_graph::{Graph, LIBRARY, MIX_MATERIALS, OUTPUT, PRINCIPLED};

pub(super) fn node(id: &str, kind: &str, params: Value, links: Value) -> Value {
    json!({"id": id, "type": kind, "params": params, "in": links})
}

pub(super) fn noise(id: &str, scale: f64, detail: f64, rough: f64) -> Value {
    node(id, "noise", json!({"scale": scale, "detail": detail, "roughness": rough}), json!({}))
}

/// `a` where `t` is 0, `b` where it is 1.
pub(super) fn mix(id: &str, t: &str, a: f64, b: f64) -> Value {
    node(id, "mix", json!({"a": a, "b": b}), json!({"t": t}))
}

/// `a` and `b` weighed by a fixed `t`.
pub(super) fn blend(id: &str, t: f64, a: &str, b: &str) -> Value {
    node(id, "mix", json!({"t": t}), json!({"a": a, "b": b}))
}

pub(super) fn ramp(id: &str, t: &str, a: &str, b: &str) -> Value {
    node(id, "ramp", json!({"colorA": a, "colorB": b}), json!({"t": t}))
}

pub(super) fn stops(id: &str, t: &str, stops: &str) -> Value {
    node(id, "colorramp", json!({"stops": stops}), json!({"t": t}))
}

pub(super) fn bump(id: &str, height: &str, strength: f64, depth: f64) -> Value {
    node(id, "bump", json!({"strength": strength, "distance": depth}), json!({"height": height}))
}

pub(super) fn graph(mut nodes: Vec<Value>, material: Value) -> Value {
    nodes.push(json!({"id": "bsdf", "type": PRINCIPLED, "in": material}));
    nodes.push(json!({"id": "out", "type": OUTPUT, "in": {"surface": "bsdf"}}));
    let raw = json!({"nodes": nodes, "output": "out"});
    Graph::of_json(&raw).map_or(raw, |g| g.to_json())
}

/// The node `a` with `b` over it where `t` is 1, both of `nodes` and each a material.
fn over(mut nodes: Vec<Value>, a: &str, b: &str, t: &str) -> Value {
    nodes.push(node("mix", MIX_MATERIALS, json!({}), json!({"a": a, "b": b, "t": t})));
    nodes.push(node("out", OUTPUT, json!({}), json!({"surface": "mix"})));
    let raw = json!({"nodes": nodes, "output": "out"});
    Graph::of_json(&raw).map_or(raw, |g| g.to_json())
}

/// Roughness drifting between `lo` and `hi` over patches `scale` mm across, the base colour left alone.
fn drift(scale: f64, lo: f64, hi: f64) -> Value {
    graph(vec![noise("noise", scale, 3.0, 0.55), mix("rough", "noise", lo, hi)], json!({"roughness": "rough"}))
}

/// Roughness and a faint colour shift from one noise, as a worked metal surface varies.
fn metal(scale: f64, lo: f64, hi: f64, a: &str, b: &str) -> Value {
    graph(
        vec![noise("noise", scale, 3.0, 0.55), mix("rough", "noise", lo, hi), ramp("tone", "noise", a, b)],
        json!({"roughness": "rough", "baseColor": "tone"}),
    )
}

/// A metal that tarnishes in patches: the colour darkens toward `tarnish` and the roughness rises with it.
fn tarnished(lo: f64, hi: f64, bright: &str, tarnish: &str) -> Value {
    graph(
        vec![
            noise("noise", 22.0, 4.0, 0.55),
            mix("rough", "noise", lo, hi),
            stops("tone", "noise", &format!("0.3:{bright};0.8:{tarnish}")),
        ],
        json!({"roughness": "rough", "baseColor": "tone"}),
    )
}

/// Wood: rings `ring` mm apart around a grain axis along x, warped, fibres streaking along the grain, a slow tone drift, and a slight
/// bump from the same figure.
fn wood(ring: f64, warp: f64, tones: &str, lo: f64, hi: f64) -> Value {
    graph(
        vec![
            node(
                "rings",
                "wave",
                json!({"profile": "rings", "scale": ring, "angle": 0, "distortion": warp}),
                json!({}),
            ),
            node("fibres", "brushed", json!({"scale": 40, "angle": 0}), json!({})),
            blend("grain", 0.3, "rings", "fibres"),
            noise("drift", 45.0, 2.0, 0.5),
            blend("figure", 0.25, "grain", "drift"),
            stops("tone", "figure", tones),
            mix("rough", "figure", hi, lo),
            bump("bump", "figure", 0.5, 0.06),
        ],
        json!({"baseColor": "tone", "roughness": "rough", "normal": "bump"}),
    )
}

/// A fine `scale` mm grain that bumps the surface, with the roughness drifting over larger patches.
fn grained(scale: f64, strength: f64, depth: f64, lo: f64, hi: f64) -> Value {
    graph(
        vec![
            noise("grain", scale, 3.0, 0.6),
            bump("bump", "grain", strength, depth),
            noise("noise", 15.0, 3.0, 0.55),
            mix("rough", "noise", lo, hi),
        ],
        json!({"normal": "bump", "roughness": "rough"}),
    )
}

pub fn starter_graph(id: &str) -> Option<Value> {
    Some(match id {
        "m-aluminium" => metal(14.0, 0.38, 0.5, "#9da1a5", "#a6aaae"),
        "m-steel" => graph(
            vec![
                noise("noise", 12.0, 3.0, 0.55),
                mix("drift", "noise", 0.22, 0.33),
                node("scratches", "scratches", json!({"scale": 30, "angle": 0.6}), json!({})),
                node("rough", "mix", json!({"b": 0.42}), json!({"t": "scratches", "a": "drift"})),
                ramp("tone", "noise", "#8a9096", "#949aa0"),
            ],
            json!({"roughness": "rough", "baseColor": "tone"}),
        ),
        "m-brass" => tarnished(0.24, 0.4, "#cca52a", "#b08d32"),
        "m-copper" => tarnished(0.2, 0.38, "#b56d3d", "#99593a"),
        "m-gold" => drift(18.0, 0.18, 0.27),
        "m-chrome" => drift(20.0, 0.02, 0.06),
        "m-titanium" => metal(12.0, 0.36, 0.5, "#94989e", "#a0a3a6"),
        "m-plastic-white" => drift(25.0, 0.57, 0.63),
        "m-plastic-black" => drift(25.0, 0.47, 0.53),
        "m-rubber" => grained(0.35, 0.6, 0.04, 0.88, 1.0),
        "m-wood" => wood(5.0, 0.9, "0:#5e3c20;0.2:#83562f;0.45:#9a6b3f;1:#a97a4b", 0.62, 0.78),
        "m-wax" => drift(10.0, 0.36, 0.46),
        "m-soft-plastic" => drift(12.0, 0.46, 0.54),
        "m-jade" => graph(
            vec![
                node(
                    "clouds",
                    "noise",
                    json!({"scale": 14, "detail": 4, "roughness": 0.5, "distortion": 0.3}),
                    json!({}),
                ),
                stops("tone", "clouds", "0.3:#5ea57a;0.7:#86c39c"),
                mix("rough", "clouds", 0.1, 0.16),
            ],
            json!({"baseColor": "tone", "roughness": "rough"}),
        ),
        "m-oak" => wood(6.0, 0.8, "0:#8a6038;0.18:#b3875a;0.42:#c99f70;1:#d8b283", 0.5, 0.66),
        "m-walnut" => wood(4.5, 1.0, "0:#3a2214;0.2:#4a2c1b;0.45:#573623;1:#64412b", 0.42, 0.58),
        "m-concrete" => graph(
            vec![
                noise("mottle", 10.0, 4.0, 0.55),
                node("cells", "voronoi", json!({"scale": 2.5}), json!({})),
                stops("pores", "cells", "0.06:#000000;0.14:#ffffff"),
                node("surface", "math", json!({"op": "multiply"}), json!({"a": "mottle", "b": "pores"})),
                stops("tone", "surface", "0:#3f3d3a;0.15:#7a7772;0.4:#86837e;0.6:#918e88"),
                mix("rough", "surface", 0.98, 0.78),
                noise("sand", 0.8, 3.0, 0.6),
                node("relief", "math", json!({"op": "multiply"}), json!({"a": "sand", "b": "pores"})),
                bump("bump", "relief", 0.7, 0.12),
            ],
            json!({"baseColor": "tone", "roughness": "rough", "normal": "bump"}),
        ),
        "m-aluminium-brushed" => graph(
            vec![
                node("brush", "brushed", json!({"scale": 8, "angle": 0}), json!({})),
                noise("noise", 20.0, 2.0, 0.5),
                blend("streaks", 0.35, "brush", "noise"),
                ramp("tone", "brush", "#8c9094", "#a6aaae"),
                mix("rough", "streaks", 0.38, 0.52),
                bump("bump", "brush", 0.3, 0.02),
            ],
            json!({"baseColor": "tone", "roughness": "rough", "normal": "bump"}),
        ),
        "m-steel-rusty" => graph(
            vec![
                node(
                    "patches",
                    "noise",
                    json!({"scale": 18, "detail": 5, "roughness": 0.6, "distortion": 0.6}),
                    json!({}),
                ),
                noise("flakes", 1.5, 3.0, 0.6),
                blend("rust", 0.25, "patches", "flakes"),
                stops("tone", "rust", "0:#5c6166;0.47:#686d72;0.53:#4e2a17;1:#94522a"),
                stops("mask", "rust", "0.46:#000000;0.54:#ffffff"),
                mix("rough", "mask", 0.45, 0.92),
                mix("metal", "mask", 0.9, 0.15),
                bump("bump", "flakes", 0.5, 0.05),
            ],
            json!({"baseColor": "tone", "roughness": "rough", "metallic": "metal", "normal": "bump"}),
        ),
        "m-cast-iron" => graph(
            vec![
                noise("sand", 0.6, 3.0, 0.6),
                bump("bump", "sand", 0.6, 0.05),
                noise("noise", 16.0, 3.0, 0.55),
                mix("rough", "noise", 0.55, 0.75),
                ramp("tone", "noise", "#45474a", "#56585b"),
            ],
            json!({"normal": "bump", "roughness": "rough", "baseColor": "tone"}),
        ),
        "m-granite" => graph(
            vec![
                noise("grains", 1.1, 2.0, 0.7),
                noise("clouds", 6.0, 2.0, 0.5),
                blend("stone", 0.2, "grains", "clouds"),
                stops("tone", "stone", "0.34:#1e1e20;0.38:#4a4846;0.41:#8f8984;0.53:#a39c96;0.59:#c2bab2;0.63:#e4ddd5"),
                mix("rough", "grains", 0.12, 0.22),
            ],
            json!({"baseColor": "tone", "roughness": "rough"}),
        ),
        // The place the bands are drawn at is pushed up to 9 mm to either side by a noise, which bends them into veins.
        "m-marble" => graph(
            vec![
                node("place", "position", json!({}), json!({})),
                noise("swirl", 16.0, 5.0, 0.55),
                node(
                    "middle",
                    "vectormath",
                    json!({"op": "subtract", "bX": 0.5, "bY": 0.5, "bZ": 0.5}),
                    json!({"a": "swirl"}),
                ),
                node("push", "vectormath", json!({"op": "scale", "t": 55}), json!({"a": "middle"})),
                node("bent", "vectormath", json!({"op": "add"}), json!({"a": "place", "b": "push"})),
                node("veins", "wave", json!({"scale": 22, "angle": 0.6}), json!({"position": "bent"})),
                stops("tone", "veins", "0:#6d7278;0.03:#92959a;0.12:#c3c3c1;0.35:#dedcd7;1:#eeece7"),
            ],
            json!({"baseColor": "tone"}),
        ),
        "m-felt" => graph(
            vec![
                noise("fibres", 0.25, 4.0, 0.7),
                noise("noise", 6.0, 3.0, 0.55),
                blend("fuzz", 0.3, "noise", "fibres"),
                ramp("tone", "fuzz", "#62666b", "#7c8085"),
                bump("bump", "fibres", 0.5, 0.03),
            ],
            json!({"baseColor": "tone", "normal": "bump"}),
        ),
        "m-cork" => graph(
            vec![
                node("cells", "voronoi", json!({"feature": "edge", "scale": 2.5}), json!({})),
                noise("noise", 0.5, 2.0, 0.6),
                blend("granules", 0.4, "cells", "noise"),
                stops("tone", "granules", "0:#5a3b22;0.12:#8b6038;0.4:#ad7f50;0.8:#c69a68"),
                bump("bump", "granules", 0.6, 0.08),
            ],
            json!({"baseColor": "tone", "normal": "bump"}),
        ),
        "m-leather" => graph(
            vec![
                node("creases", "voronoi", json!({"feature": "edge", "scale": 1.2}), json!({})),
                noise("noise", 10.0, 3.0, 0.55),
                blend("hide", 0.35, "noise", "creases"),
                ramp("tone", "hide", "#4e2e1b", "#7a4b2e"),
                mix("rough", "creases", 0.72, 0.5),
                bump("bump", "creases", 0.6, 0.06),
            ],
            json!({"baseColor": "tone", "roughness": "rough", "normal": "bump"}),
        ),
        "m-plastic-textured" => grained(0.3, 0.5, 0.02, 0.62, 0.78),
        "m-paint-chipped" => over(
            vec![
                noise("chips", 12.0, 4.0, 0.6),
                stops("bare", "chips", "0.55:#000000;0.57:#ffffff"),
                stops("coat", "chips", "0.54:#ffffff;0.56:#000000"),
                bump("rim", "coat", 0.6, 0.1),
                node("bsdf", PRINCIPLED, json!({}), json!({"normal": "rim"})),
                node("steel", LIBRARY, json!({"material": "m-steel"}), json!({})),
            ],
            "bsdf",
            "steel",
            "bare",
        ),
        "m-plastic-dusty" => over(
            vec![
                noise("patches", 28.0, 4.0, 0.5),
                noise("specks", 0.8, 3.0, 0.7),
                blend("lies", 0.3, "patches", "specks"),
                stops("cover", "lies", "0.35:#4c4c4c;0.5:#6e6e6e;0.7:#a0a0a0"),
                node("bsdf", PRINCIPLED, json!({}), json!({})),
                node("tone", "rgb", json!({"color": "#a8a298"}), json!({})),
                node("matte", "value", json!({"value": 0.95}), json!({})),
                node("dust", PRINCIPLED, json!({}), json!({"baseColor": "tone", "roughness": "matte"})),
            ],
            "bsdf",
            "dust",
            "cover",
        ),
        _ => return super::pattern_graphs::starter(id),
    })
}
