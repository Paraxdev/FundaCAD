//! The starter materials made of the built patterns.

use serde_json::{json, Value};

use super::material_graphs::{blend, bump, graph, mix, node, noise, ramp, stops};

/// A pattern whose color is the material's and whose height stands out by `depth` mm, the joints rougher.
fn laid(kind: &str, params: Value, rough: (f64, f64), depth: f64) -> Value {
    graph(
        vec![
            node("tiles", kind, params, json!({})),
            mix("rough", "tiles:joint", rough.0, rough.1),
            bump("bump", "tiles:value", 1.0, depth),
        ],
        json!({"baseColor": "tiles", "roughness": "rough", "normal": "bump"}),
    )
}

/// A wood whose fibers show in the gloss as well.
fn grown(ring: f64, wander: f64, a: &str, b: &str, rough: (f64, f64)) -> Value {
    let params = json!({"ring": ring, "wander": wander, "colorA": a, "colorB": b, "axis": "alongX"});
    graph(
        vec![node("wood", "wood", params, json!({})), mix("rough", "wood:value", rough.0, rough.1)],
        json!({"baseColor": "wood", "roughness": "rough"}),
    )
}

fn veined(scale: f64, vein: f64, a: &str, b: &str) -> Value {
    let params = json!({"scale": scale, "vein": vein, "colorA": a, "colorB": b});
    graph(vec![node("marble", "marble", params, json!({}))], json!({"baseColor": "marble"}))
}

/// Flakes that face their own way and shine between `a` and `b`.
fn metallic(size: f64, a: &str, b: &str) -> Value {
    graph(
        vec![
            node("flakes", "flakes", json!({"scale": size, "cover": 0.7, "tilt": 0.22}), json!({})),
            ramp("tone", "flakes", a, b),
        ],
        json!({"baseColor": "tone", "normal": "flakes:normal"}),
    )
}

pub(super) fn starter(id: &str) -> Option<Value> {
    Some(match id {
        "m-brick-red" => laid("brick", json!({}), (0.8, 0.95), 0.4),
        "m-brick-white" => laid(
            "brick",
            json!({"width": 16, "height": 5, "joint": 0.8, "rounded": 0.6,
                "colorA": "#d8d5cc", "colorB": "#e6e3dc", "jointColor": "#c9c5bb"}),
            (0.55, 0.75),
            0.4,
        ),
        "m-tiles-white" => {
            laid("tiles", json!({"width": 10, "colorA": "#e9e7e2", "colorB": "#e0ddd6"}), (0.12, 0.85), 0.2)
        }
        "m-tiles-hexagon" => laid(
            "tiles",
            json!({"shape": "hexagon", "width": 10, "colorA": "#3f6f64", "colorB": "#6b9a86", "jointColor": "#d5d1c7"}),
            (0.15, 0.85),
            0.2,
        ),
        "m-parquet" => laid(
            "tiles",
            json!({"shape": "herringbone", "width": 24, "height": 6, "joint": 0.12, "rounded": 0.1,
                "colorA": "#8a562c", "colorB": "#c08a54", "jointColor": "#2c1c10"}),
            (0.4, 0.8),
            0.05,
        ),
        "m-checker-floor" => {
            graph(vec![node("squares", "checker", json!({"width": 12}), json!({}))], json!({"baseColor": "squares"}))
        }
        "m-checker-soft" => graph(
            vec![node("squares", "checker", json!({"width": 5, "colorA": "#a6a8ab", "colorB": "#c3c5c7"}), json!({}))],
            json!({"baseColor": "squares"}),
        ),
        "m-rubber-studded" => graph(
            vec![
                node("studs", "dots", json!({"spacing": 4, "diameter": 2.4, "rounded": 0.5, "shift": 0.5}), json!({})),
                bump("bump", "studs", 1.0, 0.5),
            ],
            json!({"normal": "bump"}),
        ),
        "m-enamel-dotted" => graph(
            vec![
                node("dots", "dots", json!({"spacing": 6, "diameter": 2.6, "shift": 0.5}), json!({})),
                ramp("tone", "dots", "#b3262d", "#f0ece2"),
            ],
            json!({"baseColor": "tone"}),
        ),
        "m-anodized-fade" => graph(
            vec![
                node("fade", "fade", json!({"start": -15, "length": 30}), json!({})),
                stops("tone", "fade", "0:#1f62b8;0.5:#4a4fb4;1:#8a3da6"),
            ],
            json!({"baseColor": "tone"}),
        ),
        "m-steel-heated" => graph(
            vec![
                noise("drift", 8.0, 2.0, 0.5),
                node("fade", "fade", json!({"axis": "alongX", "start": -20, "length": 40}), json!({})),
                blend("heat", 0.12, "fade", "drift"),
                stops("tone", "heat", "0.1:#a7a9ab;0.35:#c9a869;0.5:#a8643f;0.6:#6d3f7d;0.72:#34559c;0.88:#7f9fb4"),
            ],
            json!({"baseColor": "tone"}),
        ),
        "m-pine" => grown(3.5, 0.7, "#dcb67c", "#b07b41", (0.62, 0.45)),
        "m-mahogany" => grown(1.6, 1.2, "#7f3b23", "#4a1d10", (0.42, 0.3)),
        "m-marble-black" => veined(24.0, 0.05, "#141518", "#c9bfae"),
        "m-marble-green" => veined(16.0, 0.12, "#1f4234", "#9db8a4"),
        "m-sandpaper" => graph(
            vec![
                node("grit", "whitenoise", json!({"scale": 0.25}), json!({})),
                ramp("tone", "grit", "#6e432a", "#a8734a"),
                bump("bump", "grit", 0.5, 0.05),
            ],
            json!({"baseColor": "tone", "normal": "bump"}),
        ),
        "m-terrazzo" => graph(
            vec![
                node("chips", "voronoi", json!({"feature": "rounded", "scale": 3.0}), json!({})),
                stops("cover", "chips", "0.16:#000000;0.2:#ffffff"),
                stops("stone", "chips:random", "0:#8d8478;0.3:#c4a98c;0.55:#5c5a58;0.8:#a65f47;1:#e8e3d8"),
                node("ground", "rgb", json!({"color": "#dbd6cc"}), json!({})),
                node("tone", "blend", json!({}), json!({"a": "ground", "b": "stone", "t": "cover"})),
            ],
            json!({"baseColor": "tone"}),
        ),
        "m-paint-metallic-blue" => metallic(0.25, "#17356b", "#3566b4"),
        "m-paint-metallic-silver" => metallic(0.2, "#8f9398", "#c9ccd0"),
        "m-plastic-mixed" => graph(
            vec![
                node("own", "bodyrandom", json!({}), json!({})),
                node(
                    "tone",
                    "colorramp",
                    json!({"stops": "0:#c63d33;0.25:#e0a02e;0.5:#3f8f5a;0.75:#2f6db3;1:#7a4a9c"}),
                    json!({"t": "own"}),
                ),
            ],
            json!({"baseColor": "tone"}),
        ),
        "m-wood-mixed" => graph(
            vec![
                node("own", "bodyrandom", json!({}), json!({})),
                node("wood", "wood", json!({"axis": "alongX", "ring": 2.5}), json!({})),
                ramp("pale", "wood:value", "#d6ab72", "#a97440"),
                ramp("dark", "wood:value", "#8a5a34", "#4f2e18"),
                node("tone", "blend", json!({}), json!({"a": "pale", "b": "dark", "t": "own"})),
            ],
            json!({"baseColor": "tone"}),
        ),
        _ => return None,
    })
}
