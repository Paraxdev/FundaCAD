use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::*;
use crate::viewport::material::{finish_in, own_finish};

/// What the program writes with every pattern at `mask`, by the sink's code, an OUT_PARAM's by 100 and its slot.
fn run(p: &Program, mask: f32) -> BTreeMap<u32, [f32; 4]> {
    run_deep(p, mask).0
}

/// [`run`] and how many mm down each pattern is drawn.
fn run_deep(p: &Program, mask: f32) -> (BTreeMap<u32, [f32; 4]>, Vec<f32>) {
    let mut regs = [[0.0f32; 4]; REGS];
    let mut out = BTreeMap::new();
    let (mut deep, mut patterns) = (0.0, vec![]);
    for i in 0..p.ops() {
        let ([code, dst, a, b], k) = (p.0[1 + 2 * i], p.0[2 + 2 * i]);
        let (x, y) = (regs[a as usize], regs[b as usize]);
        let v = match code {
            CONST => k,
            NOISE | VORONOI => {
                patterns.push(deep);
                [mask; 4]
            }
            vectors::SINK => {
                deep = x[0] * k[0];
                continue;
            }
            FACING => [0.0, 0.0, 1.0, 1.0],
            MIX => std::array::from_fn(|c| x[c] + (y[c] - x[c]) * regs[k[0] as usize][0].clamp(0.0, 1.0)),
            PICTURE => [0.5, 0.0, 0.5, 1.0],
            c if c >= OUT_BASE => {
                let key = if c == OUT_PARAM { 100 + k[0] as u32 } else { c as u32 };
                let scale = if c == OUT_PARAM { k[3] } else { 1.0 };
                out.insert(key, x.map(|x| x * scale));
                continue;
            }
            c => shader_mean::fold(c, x, y, k).unwrap_or_else(|| panic!("op {c}")),
        };
        regs[dst as usize] = v;
    }
    (out, patterns)
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 2e-3
}

fn red() -> Value {
    json!({"id": "red", "name": "Red", "color": "#ff0000", "metalness": 0.0, "roughness": 0.2})
}

fn blue() -> Value {
    json!({"id": "blue", "name": "Blue", "color": "#0000ff", "metalness": 1.0, "roughness": 0.8})
}

fn library_node(id: &str, material: &str) -> Value {
    json!({"id": id, "type": LIBRARY, "params": {"material": material}})
}

fn made(id: &str, nodes: Vec<Value>, surface: &str) -> Value {
    let mut nodes = nodes;
    nodes.push(json!({"id": "out", "type": "output", "in": {"surface": surface}}));
    json!({"id": id, "name": id, "color": "#00ff00", "roughness": 0.4,
           "surfaceGraph": {"nodes": nodes, "output": "out"}})
}

/// `a` and `b` of the library mixed by `links` and `params`.
fn mix_of(id: &str, a: &str, b: &str, links: Value, t: f32) -> Value {
    let mut wires = json!({"a": "la", "b": "lb"});
    wires.as_object_mut().unwrap().extend(links.as_object().unwrap().clone());
    let mix = json!({"id": "x", "type": MIX_MATERIALS, "in": wires, "params": {"t": t}});
    made(id, vec![library_node("la", a), library_node("lb", b), json!({"id": "n", "type": "noise"}), mix], "x")
}

#[test]
fn a_fixed_amount_blends_every_field_in_linear_light_without_a_program() {
    let lib = [red(), blue()];
    for (t, color, rough, metal) in
        [(0.0, 0xff0000, 0.2, 0.0), (0.5, 0xbc00bc, 0.5, 0.5), (0.25, 0xe10089, 0.35, 0.25), (1.0, 0x0000ff, 0.8, 1.0)]
    {
        let f = finish_in(&mix_of("m", "red", "blue", json!({}), t), &lib).unwrap();
        assert!(f.graph.is_empty(), "{t}");
        assert_eq!(f.base_color, color, "{t}: {:06x}", f.base_color);
        assert!(near(f.roughness, rough) && near(f.metallic, metal), "{t}: {} {}", f.roughness, f.metallic);
    }
}

#[test]
fn a_mask_gives_a_at_0_b_at_1_and_the_blend_between() {
    let f = finish_in(&mix_of("m", "red", "blue", json!({"t": "n"}), 0.5), &[red(), blue()]).unwrap();
    for (mask, red, blue, rough, metal) in
        [(0.0, 1.0, 0.0, 0.2, 0.0), (0.25, 0.75, 0.25, 0.35, 0.25), (1.0, 0.0, 1.0, 0.8, 1.0)]
    {
        let got = run(&f.graph, mask);
        let c = got[&(OUT_BASE as u32)];
        assert!(near(c[0], red) && near(c[1], 0.0) && near(c[2], blue), "{mask}: {c:?}");
        assert!(near(got[&(OUT_ROUGH as u32)][0], rough) && near(got[&(OUT_METAL as u32)][0], metal), "{mask}");
        assert_eq!(got.len(), 3, "what both sides share needs no step");
    }
}

#[test]
fn a_mix_feeds_a_mix() {
    let nodes = vec![
        library_node("la", "red"),
        library_node("lb", "blue"),
        json!({"id": "p", "type": "principled"}),
        json!({"id": "x", "type": MIX_MATERIALS, "in": {"a": "la", "b": "lb"}, "params": {"t": 0.5}}),
        json!({"id": "y", "type": MIX_MATERIALS, "in": {"a": "x", "b": "p"}, "params": {"t": 0.5}}),
    ];
    let f = finish_in(&made("m", nodes, "y"), &[red(), blue()]).unwrap();
    assert!(near(f.roughness, 0.45), "{}", f.roughness);
    let [r, g, b, _] = linear(f.base_color);
    assert!((r - 0.25).abs() < 0.01 && (g - 0.5).abs() < 0.01 && (b - 0.25).abs() < 0.01);
}

#[test]
fn one_side_alone_or_a_muted_mix_draws_whole() {
    let lib = [red(), blue()];
    let whole = own_finish(&blue()).unwrap();
    let only = |key: &str| {
        let x = json!({"id": "x", "type": MIX_MATERIALS, "in": {key: "l"}, "params": {"t": 0.5}});
        finish_in(&made("m", vec![library_node("l", "blue"), x], "x"), &lib).unwrap()
    };
    assert_eq!((only("a"), only("b")), (whole.clone(), whole));
    let mut m = mix_of("m", "red", "blue", json!({"t": "n"}), 0.5);
    m["surfaceGraph"]["nodes"][3]["muted"] = json!(true);
    assert_eq!(finish_in(&m, &lib), own_finish(&red()));
    let none = made("m", vec![json!({"id": "x", "type": MIX_MATERIALS})], "x");
    assert_eq!(finish_in(&none, &lib), own_finish(&none), "nothing wired leaves the material's own fields");
}

#[test]
fn a_library_material_follows_every_edit_of_the_one_it_names() {
    let mut lib = vec![red(), blue(), made("copy", vec![library_node("l", "red")], "l")];
    let look = |lib: &[Value]| finish_in(&lib[2], lib).unwrap();
    assert_eq!(look(&lib), own_finish(&lib[0]).unwrap());
    lib[0]["color"] = json!("#123456");
    assert_eq!(look(&lib).base_color, 0x123456);
    lib[0] = made(
        "red",
        vec![json!({"id": "n", "type": "noise"}), json!({"id": "p", "type": "principled", "in": {"roughness": "n"}})],
        "p",
    );
    let f = look(&lib);
    assert!(near(run(&f.graph, 0.7)[&(OUT_ROUGH as u32)][0], 0.7), "its graph comes along");
    lib[0]["color"] = json!("#010203");
    assert_eq!(look(&lib).base_color, 0x010203);
}

#[test]
fn a_material_reaches_what_it_is_made_of_at_any_depth_but_not_the_rest() {
    let lib = [
        red(),
        blue(),
        made("one", vec![library_node("l", "red")], "l"),
        made("two", vec![library_node("l", "one")], "l"),
    ];
    assert!(reaches(&lib, "two", "red") && reaches(&lib, "one", "one"));
    assert!(!reaches(&lib, "two", "blue") && !reaches(&lib, "red", "two"));
}

#[test]
fn a_stored_loop_draws_without_hanging() {
    let lib = [made("a", vec![library_node("l", "b")], "l"), made("b", vec![library_node("l", "a")], "l")];
    assert_eq!(finish_in(&lib[0], &lib), own_finish(&lib[0]));
    let x = json!({"id": "x", "type": MIX_MATERIALS, "in": {"a": "x", "b": "x"}});
    let own = made("m", vec![x], "x");
    assert_eq!(finish_in(&own, &[]), own_finish(&own));
}

#[test]
fn a_deleted_material_stays_as_it_last_looked() {
    let mut lib = vec![
        red(),
        blue(),
        made("inner", vec![library_node("l", "red")], "l"),
        mix_of("outer", "inner", "blue", json!({}), 0.5),
    ];
    let before = finish_in(&lib[3], &lib).unwrap();
    let gone = ["inner".to_string(), "red".to_string()];
    keep_last(&mut lib, &gone);
    let left: Vec<Value> = lib.into_iter().filter(|m| m["id"] == "blue" || m["id"] == "outer").collect();
    assert_eq!(finish_in(&left[1], &left), Some(before));
    let nodes = &left[1]["surfaceGraph"]["nodes"];
    assert_eq!(nodes[0]["params"]["last"]["id"], "inner");
    assert_eq!(nodes[1]["params"].get("last"), None, "blue is still there");
}

#[test]
fn a_built_in_material_comes_in_without_being_in_the_library() {
    let f = finish_in(&made("m", vec![library_node("l", "m-gold")], "l"), &[]).unwrap();
    assert_eq!(f.base_color, 0xd4af37);
    let m = made("m", vec![library_node("l", "nowhere")], "l");
    assert_eq!(finish_in(&m, &[]), own_finish(&m));
}

fn green_glass() -> Value {
    json!({"id": "glass", "color": "#ffffff", "metalness": 0.0, "roughness": 0.0, "transmissionWeight": 1.0,
           "attenuationColor": "#00ff00", "attenuationDistance": 20, "ior": 1.6})
}

#[test]
fn glass_against_a_solid_keeps_its_tint_depth_and_goes_through_by_the_mask() {
    let f = finish_in(&mix_of("m", "glass", "blue", json!({"t": "n"}), 0.5), &[green_glass(), blue()]).unwrap();
    assert_eq!(f.absorption_distance, 20.0, "a solid has no depth to blend with");
    let at = |mask: f32| run(&f.graph, mask);
    let slot = |s: u32| 100 + s;
    for mask in [0.0, 0.25, 1.0] {
        let got = at(mask);
        assert!(near(got[&slot(shader_mean::TRANSMISSION)][0], 1.0 - mask), "{mask}");
        let tint = got[&slot(shader_mean::TINT)];
        assert!(near(tint[1], 1.0) && near(tint[0], mask), "{mask}: {tint:?}");
        assert!(!got.contains_key(&slot(shader_mean::TINT_DEPTH)));
    }
}

#[test]
fn the_side_that_scatters_gives_the_radius_and_both_share_one_scale() {
    let wax = |id: &str, radius: Value, scale: f32| json!({"id": id, "color": "#ffffff", "subsurfaceWeight": 1.0, "subsurfaceRadius": radius, "subsurfaceScale": scale});
    let lib = [wax("w1", json!([1.0, 0.5, 0.2]), 4.0), wax("w2", json!([1.0, 1.0, 1.0]), 1.0), blue()];
    let one = finish_in(&mix_of("m", "w1", "blue", json!({"t": "n"}), 0.5), &lib).unwrap();
    assert_eq!((one.subsurface_scale, one.subsurface_radius), (4.0, [1.0, 0.5, 0.2]));
    let two = finish_in(&mix_of("m", "w1", "w2", json!({}), 0.5), &lib).unwrap();
    let mm = two.subsurface_radius.map(|r| r * two.subsurface_scale);
    assert!(near(mm[0], 2.5) && near(mm[1], 1.5) && near(mm[2], 0.9), "{mm:?}");
}

#[test]
fn heights_blend_about_their_middle_and_a_normal_map_against_the_plain_surface() {
    let bumpy = |id: &str, mm: f32| {
        let b = json!({"id": "b", "type": "bump", "in": {"height": "n"}, "params": {"strength": 1.0, "distance": mm}});
        let p = json!({"id": "p", "type": "principled", "in": {"normal": "b"}});
        made(id, vec![json!({"id": "n", "type": "noise"}), b, p], "p")
    };
    let mapped = made(
        "map",
        vec![
            json!({"id": "i", "type": "picture", "params": {"use": "asNormal"}}),
            json!({"id": "p", "type": "principled", "in": {"normal": "i:normal"}}),
        ],
        "p",
    );
    let lib = [bumpy("deep", 2.0), bumpy("flat", 0.5), red(), mapped];
    let height = |a: &str, b: &str, mask: f32| {
        run(&finish_in(&mix_of("m", a, b, json!({}), 0.25), &lib).unwrap().graph, mask)
            .get(&(OUT_HEIGHT as u32))
            .copied()
    };
    // Three parts of 2 mm and one of 0.5 mm, half a height above the middle.
    assert!(near(height("deep", "flat", 1.0).unwrap()[0], 0.8125));
    assert!(near(height("deep", "red", 1.0).unwrap()[0], 0.75));
    assert!(near(height("deep", "flat", 0.5).unwrap()[0], 0.0));
    assert_eq!(height("red", "red", 1.0), None);
    let f = finish_in(&mix_of("m", "map", "red", json!({}), 0.5), &lib).unwrap();
    let n = run(&f.graph, 0.0)[&(OUT_NORMAL as u32)];
    assert!(near(n[0], 0.25) && near(n[2], 0.75), "{n:?}");
}

#[test]
fn a_mix_too_big_for_the_renderers_names_what_it_leaves_out() {
    let noisy = |id: &str| {
        let mut nodes = vec![json!({"id": "v0", "type": "noise"}), json!({"id": "w", "type": "wave"})];
        for i in 1..180 {
            nodes.push(json!({"id": format!("v{i}"), "type": "math", "in": {"a": format!("v{}", i - 1)}, "params": {"b": i, "op": "add"}}));
        }
        nodes.push(json!({"id": "p", "type": "principled", "in": {"baseColor": "w", "roughness": "v179"}}));
        made(id, nodes, "p")
    };
    let m = mix_of("m", "big", "red", json!({"t": "n"}), 0.5);
    let own = own_finish(&m).unwrap();
    let (f, r) = Whole::new("m", &Graph::of_material(&m), &own, &[noisy("big"), red()]).draw().unwrap();
    assert_eq!(r.too_big, vec!["roughness"]);
    assert!(f.graph.ops() <= MAX_OPS && !f.graph.is_empty());
}

#[test]
fn a_preview_of_a_material_shows_its_color() {
    let m = mix_of("m", "red", "blue", json!({"t": "n"}), 0.5);
    let w = Whole::new("m", &Graph::of_material(&m), &own_finish(&m).unwrap(), &[red(), blue()]);
    let color = |node: &str, mask: f32| run(&w.preview(node).unwrap(), mask)[&(OUT_BASE as u32)];
    assert!(near(color("la", 0.0)[0], 1.0) && near(color("lb", 0.0)[2], 1.0));
    assert!(near(color("x", 0.25)[0], 0.75));
    assert!(near(color("n", 0.6)[1], 0.6), "other nodes preview as before");
}

/// A material as FundaCAD 1 stores one: its patterns go straight into the output, each with an amount.
fn older(id: &str, extra: Vec<Value>, wires: Value) -> Value {
    let mut nodes = vec![
        json!({"id": "n", "type": "noise"}),
        json!({"id": "c", "type": "ramp", "params": {"colorA": "#000000", "colorB": "#ffffff"}, "in": {"t": "n"}}),
        json!({"id": "p", "type": "principled"}),
        json!({"id": "out", "type": "output", "in": wires,
               "params": {"colorAmount": 0.5, "roughAmount": 0.25, "bumpAmount": 0.4}}),
    ];
    nodes.extend(extra);
    json!({"id": id, "name": id, "color": "#ff0000", "roughness": 0.2,
           "surfaceGraph": {"nodes": nodes, "output": "out"}})
}

fn wood() -> Value {
    older("wood", vec![], json!({"surface": "p", "color": "c", "roughness": "n", "bump": "n"}))
}

#[test]
fn a_node_that_feeds_nothing_leaves_the_outputs_older_inputs_drawn() {
    let before = finish_in(&wood(), &[red()]).unwrap();
    assert!(!before.graph.is_empty());
    let wires = &wood()["surfaceGraph"]["nodes"][3]["in"];
    for extra in [library_node("l", "red"), json!({"id": "x", "type": MIX_MATERIALS})] {
        let m = older("wood", vec![extra.clone()], wires.clone());
        assert_eq!(finish_in(&m, &[red()]).unwrap(), before, "{extra}");
        let mut loose = wires.clone();
        loose.as_object_mut().unwrap().remove("surface");
        let m = older("wood", vec![extra.clone()], loose);
        assert_eq!(finish_in(&m, &[red()]).unwrap(), before, "{extra}, no surface");
    }
}

#[test]
fn the_outputs_older_inputs_come_along_with_a_material_brought_in() {
    let lib = [wood(), red()];
    let alone = finish_in(&wood(), &lib).unwrap();
    assert_eq!(finish_in(&made("b", vec![library_node("l", "wood")], "l"), &lib).unwrap(), alone);
    // No Material node stored, as the older editor left them out.
    let mut bare = wood();
    bare["surfaceGraph"]["nodes"].as_array_mut().unwrap().remove(2);
    bare["surfaceGraph"]["nodes"][2]["in"].as_object_mut().unwrap().remove("surface");
    assert_eq!(finish_in(&made("b", vec![library_node("l", "wood")], "l"), &[bare]).unwrap(), alone);
}

#[test]
fn a_mix_blends_the_outputs_older_inputs_by_their_amounts() {
    let f = finish_in(&mix_of("m", "wood", "blue", json!({}), 0.25), &[wood(), blue()]).unwrap();
    for mask in [0.0, 0.5, 1.0] {
        let got = run(&f.graph, mask);
        let c = got[&(OUT_BASE as u32)];
        // Half of the pattern over red, then a quarter of blue over that.
        assert!(near(c[0], 0.75 * (0.5 + 0.5 * mask)) && near(c[1], 0.375 * mask), "{mask}: {c:?}");
        assert!(near(c[2], 0.375 * mask + 0.25), "{mask}: {c:?}");
        assert!(near(got[&(OUT_ROUGH as u32)][0], 0.75 * (0.15 + 0.25 * mask) + 0.2), "{mask}");
        assert!(near(got[&(OUT_HEIGHT as u32)][0], 0.75 * 0.4 * (mask - 0.5)), "{mask}");
    }
}

#[test]
fn the_older_inputs_stay_on_the_materials_own_side_of_a_mix_and_else_cover_all_of_it() {
    let mixed = |a: &str, t: f32| {
        let x = json!({"id": "x", "type": MIX_MATERIALS, "in": {"a": a, "b": "l"}, "params": {"t": t}});
        let extra = vec![library_node("k", "red"), library_node("l", "blue"), x];
        finish_in(&older("m", extra, json!({"surface": "x", "roughness": "n"})), &[red(), blue()]).unwrap()
    };
    let rough = |f: &Finish, mask: f32| run(&f.graph, mask)[&(OUT_ROUGH as u32)][0];
    assert_eq!(mixed("p", 1.0), own_finish(&blue()).unwrap(), "the other side is as it was");
    let alone = older("alone", vec![], json!({"surface": "p", "roughness": "n"}));
    assert_eq!(mixed("p", 0.0), finish_in(&alone, &[]).unwrap());
    assert!(near(rough(&mixed("p", 0.5), 1.0), 0.5 * 0.4 + 0.5 * 0.8));
    // Neither side is the material's own: a quarter of the pattern over both.
    assert!(near(rough(&mixed("k", 0.5), 1.0), 0.75 * 0.5 + 0.25));
}

#[test]
fn an_older_input_shows_in_the_look_and_the_preview_of_its_node() {
    let x = json!({"id": "x", "type": MIX_MATERIALS, "in": {"a": "p", "b": "l"}});
    let m = older("m", vec![library_node("l", "blue"), x], json!({"surface": "x", "color": "c"}));
    let w = Whole::new("m", &Graph::of_material(&m), &own_finish(&m).unwrap(), &[blue()]);
    assert!(!w.look("p").unwrap().graph.is_empty() && w.look("l").unwrap().graph.is_empty());
    let c = run(&w.preview("p").unwrap(), 1.0)[&(OUT_BASE as u32)];
    assert!(near(c[0], 1.0) && near(c[1], 0.5), "{c:?}");
}

#[test]
fn the_side_that_has_a_lobe_gives_its_detail() {
    let velvet = json!({"id": "v", "color": "#808080", "sheen": 0.8, "sheenRoughness": 0.3, "sheenColor": "#ff0000",
        "anisotropy": 0.6, "anisotropyRotation": 120, "clearcoat": 1, "clearcoatIor": 2, "clearcoatColor": "#00ff00"});
    let f = finish_in(&mix_of("m", "v", "blue", json!({}), 0.5), &[velvet, blue()]).unwrap();
    assert!(near(f.sheen_weight, 0.4) && near(f.anisotropy, 0.3) && near(f.coat_weight, 0.5));
    assert!(near(f.sheen_roughness, 0.3) && near(f.anisotropy_rotation, 120.0) && near(f.coat_ior, 2.0));
    assert_eq!((f.sheen_color, f.coat_color), (Some(0xff0000), 0x00ff00));
}

#[test]
fn a_mask_drives_the_finer_lobes() {
    let velvet = json!({"id": "v", "color": "#808080", "sheen": 0.8, "anisotropy": 0.6, "anisotropyRotation": 90,
        "diffuseRoughness": 0.5});
    let f = finish_in(&mix_of("m", "v", "blue", json!({"t": "n"}), 0.5), &[velvet, blue()]).unwrap();
    for (mask, share) in [(0.0, 1.0), (0.25, 0.75), (1.0, 0.0)] {
        let got = run(&f.graph, mask);
        for (slot, full) in [(shader_mean::SHEEN, 0.8), (shader_mean::ANISOTROPY, 0.6), (shader_mean::CHALK, 0.5)] {
            assert!(near(got[&(100 + slot)][0], full * share), "{slot} at {mask}");
        }
    }
}

/// The mm the displacement of `nodes`, wired to a Material node's `displacement` from `from`, gives at a pattern of
/// `mask`, None when the surface stays.
fn moved_by(nodes: Value, from: &str, mask: f32) -> Option<f32> {
    let mut nodes = nodes.as_array().unwrap().clone();
    nodes.push(json!({"id": "bsdf", "type": "principled", "in": {"displacement": from}}));
    let m = made("m", nodes, "bsdf");
    let f = finish_in(&m, std::slice::from_ref(&m)).unwrap();
    let relief = f.graph.2.as_ref()?;
    // A renderer that has no moved mesh yet shows the same height as a bump.
    assert_eq!(run(&f.graph, mask)[&23], run(relief, mask)[&23]);
    assert_eq!(run(relief, mask).len(), 1);
    Some(run(relief, mask)[&23][0])
}

fn displaced(params: Value, wires: Value) -> Value {
    json!([
        {"id": "n", "type": "noise"},
        {"id": "d", "type": "displacement", "params": params, "in": wires},
    ])
}

#[test]
fn a_displacement_moves_the_surface_by_its_height_about_the_middle() {
    let wires = json!({"height": "n"});
    let of = |params: Value, mask: f32| moved_by(displaced(params, wires.clone()), "d", mask).unwrap();
    assert!(near(of(json!({"strength": 2.0}), 1.0), 1.0));
    assert!(near(of(json!({"strength": 2.0}), 0.0), -1.0));
    assert!(near(of(json!({"strength": 2.0, "middle": 0.0}), 1.0), 2.0));
    assert!(near(of(json!({"strength": -3.0, "middle": 1.0}), 0.0), 3.0));
    // A pattern as the amount.
    let driven = displaced(json!({"height": 1.0, "middle": 0.0}), json!({"strength": "n"}));
    assert!(near(moved_by(driven, "d", 0.25).unwrap(), 0.25));
}

#[test]
fn a_height_the_same_everywhere_moves_by_it_and_none_leaves_the_mesh_alone() {
    let flat = displaced(json!({"height": 1.0, "strength": 4.0}), json!({}));
    assert!(near(moved_by(flat, "d", 0.0).unwrap(), 2.0));
    assert_eq!(moved_by(displaced(json!({"strength": 0.0}), json!({"height": "n"})), "d", 1.0), None);
    assert_eq!(moved_by(displaced(json!({}), json!({})), "d", 1.0), None);
    let plain = made("m", vec![json!({"id": "bsdf", "type": "principled"})], "bsdf");
    assert_eq!(finish_in(&plain, std::slice::from_ref(&plain)).unwrap().graph.2, None);
}

#[test]
fn a_height_takes_no_distance_from_the_eye() {
    for wire in ["c", "c:depth", "p:camera"] {
        let nodes = vec![
            json!({"id": "c", "type": "camera"}),
            json!({"id": "p", "type": "position"}),
            json!({"id": "d", "type": "displacement", "params": {"middle": 0.0, "strength": 1.0}, "in": {"height": wire}}),
            json!({"id": "bsdf", "type": "principled", "in": {"displacement": "d"}}),
        ];
        let m = made("m", nodes, "bsdf");
        let f = finish_in(&m, std::slice::from_ref(&m)).unwrap();
        assert!(!f.graph.is_empty() && f.graph.2.is_none(), "{wire}");
    }
}

#[test]
fn a_displacement_too_big_for_the_renderers_leaves_the_mesh_alone() {
    let relief = |n: usize| {
        let mut nodes = vec![json!({"id": "s0", "type": "noise"})];
        for i in 1..n {
            let from = format!("s{}", i - 1);
            nodes.push(
                json!({"id": format!("s{i}"), "type": "math", "in": {"a": from}, "params": {"b": i, "op": "add"}}),
            );
        }
        nodes.push(json!({"id": "bsdf", "type": "principled", "in": {"displacement": format!("s{}", n - 1)}}));
        let m = made("m", nodes, "bsdf");
        finish_in(&m, std::slice::from_ref(&m)).unwrap().graph.2.is_some()
    };
    assert_eq!([relief(3), relief(200)], [true, false]);
}

#[test]
fn a_plain_value_wired_to_the_displacement_counts_as_a_millimeter_about_its_middle() {
    let noise = || json!([{"id": "n", "type": "noise"}]);
    assert!(near(moved_by(noise(), "n", 1.0).unwrap(), 0.5));
    assert!(near(moved_by(noise(), "n", 0.5).unwrap(), 0.0));
}

#[test]
fn a_mix_moves_as_its_sides_do_where_each_shows() {
    let up = |id: &str, strength: f32| {
        let mut nodes = displaced(json!({"strength": strength, "middle": 0.0, "height": 1.0}), json!({}));
        let all = nodes.as_array_mut().unwrap();
        all.push(json!({"id": "bsdf", "type": "principled", "in": {"displacement": "d"}}));
        made(id, all.clone(), "bsdf")
    };
    let height = |lib: &[Value], a: &str, b: &str, mask: f32| {
        let f = finish_in(&mix_of("m", a, b, json!({"t": "n"}), 0.5), lib).unwrap();
        f.graph.2.as_ref().map(|p| run(p, mask)[&23][0])
    };
    let lib = [up("high", 3.0), up("low", -1.0), red()];
    for (mask, want) in [(0.0, 3.0), (0.25, 2.0), (1.0, -1.0)] {
        assert!(near(height(&lib, "high", "low", mask).unwrap(), want), "{mask}");
    }
    // A side without one stays where it is.
    assert!(near(height(&lib, "high", "red", 1.0).unwrap(), 0.0));
    assert!(near(height(&lib, "high", "red", 0.5).unwrap(), 1.5));
    assert_eq!(height(&lib, "red", "red", 0.5), None);
}

#[test]
fn a_reroute_and_a_library_material_keep_the_displacement() {
    let mut nodes = displaced(json!({"strength": 2.0}), json!({"height": "n"}));
    nodes.as_array_mut().unwrap().push(json!({"id": "r", "type": "reroute", "in": {"in": "d"}}));
    assert!(near(moved_by(nodes.clone(), "r", 1.0).unwrap(), 1.0));
    let all = nodes.as_array_mut().unwrap();
    all.push(json!({"id": "bsdf", "type": "principled", "in": {"displacement": "r"}}));
    let lib = [made("bumpy", all.clone(), "bsdf"), made("m", vec![library_node("l", "bumpy")], "l")];
    let f = finish_in(&lib[1], &lib).unwrap();
    assert!(near(run(f.graph.2.as_ref().unwrap(), 1.0)[&23][0], 1.0));
}

/// `top` over `base` of the library, `cover` a number or a node of it.
fn layer_of(top: &str, base: &str, cover: Value, depth: f32) -> Value {
    let mut wires = json!({"top": "lt", "base": "lb"});
    let mut params = json!({"depth": depth});
    if cover.is_string() {
        wires["cover"] = cover;
    } else {
        params["cover"] = cover;
    }
    let l = json!({"id": "x", "type": LAYER, "in": wires, "params": params});
    made("m", vec![library_node("lt", top), library_node("lb", base), json!({"id": "n", "type": "noise"}), l], "x")
}

/// A material whose roughness is a pattern.
fn rough(id: &str, color: &str, extra: Value) -> Value {
    let p = json!({"id": "p", "type": "principled", "in": {"roughness": "v"}});
    let mut m = made(id, vec![json!({"id": "v", "type": "voronoi"}), p], "p");
    m["color"] = json!(color);
    m.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    m
}

const COAT: u32 = 100 + shader_mean::COAT;
const COAT_ROUGH: u32 = 100 + shader_mean::COAT_ROUGH;

#[test]
fn a_layer_shows_the_base_where_it_does_not_cover_and_the_base_is_drawn_deeper() {
    let lib = [red(), rough("base", "#0000ff", json!({}))];
    let f = finish_in(&layer_of("red", "base", json!("n"), 0.4), &lib).unwrap();
    for mask in [0.0, 0.25, 1.0] {
        let (got, deep) = run_deep(&f.graph, mask);
        let c = got[&(OUT_BASE as u32)];
        assert!(near(c[0], mask) && near(c[2], 1.0 - mask), "{mask}: {c:?}");
        assert!(near(got[&(OUT_ROUGH as u32)][0], mask * (1.0 - mask) + 0.2 * mask), "{mask}");
        assert_eq!(deep, [0.0, 0.4], "the cover lies on top, the pattern of the base under it");
    }
}

#[test]
fn layers_lie_as_deep_as_all_that_is_over_them() {
    let lib = [
        rough("top", "#ff0000", json!({"clearcoat": 1, "clearcoatThickness": 0.2})),
        rough("base", "#0000ff", json!({})),
    ];
    let inner =
        json!({"id": "y", "type": LAYER, "in": {"top": "s", "base": "lb", "cover": "n"}, "params": {"depth": 0.5}});
    let outer =
        json!({"id": "x", "type": LAYER, "in": {"top": "lt", "base": "y", "cover": "n"}, "params": {"depth": 0.1}});
    let nodes = vec![
        library_node("lt", "top"),
        library_node("lb", "base"),
        json!({"id": "s", "type": SURFACE}),
        json!({"id": "n", "type": "noise"}),
        inner,
        outer,
    ];
    let f = finish_in(&made("m", nodes, "x"), &lib).unwrap();
    let (got, mut deep) = run_deep(&f.graph, 0.5);
    deep.sort_by(f32::total_cmp);
    deep.dedup_by(|a, b| near(*a, *b));
    let want = [0.2, 0.3, 0.8];
    assert!(deep.len() == 3 && deep.iter().zip(want).all(|(a, b)| near(*a, b)), "{deep:?}");
    assert!(!got.contains_key(&COAT) && f.coat_weight == 1.0, "the coat of the top covers all of it");
}

#[test]
fn a_clear_layer_becomes_the_coat_and_dyes_by_its_thickness() {
    let mut lacquer = green_glass();
    lacquer["roughness"] = json!(0.1);
    lacquer["attenuationDistance"] = json!(4);
    lacquer["attenuationColor"] = json!("#808080");
    let f = finish_in(&layer_of("glass", "blue", json!(1.0), 2.0), &[lacquer.clone(), blue()]).unwrap();
    assert!(near(f.coat_weight, 1.0) && near(f.coat_roughness, 0.1) && near(f.coat_ior, 1.6), "{f:?}");
    assert_eq!(f.base_color, 0x0000ff);
    assert!(near(f.transmission_weight, 0.0));
    // Two mm in and two out of a tint reached after four.
    let grey = linear(f.coat_color);
    assert!((grey[0] - linear(0x808080)[0]).abs() < 5e-3, "{grey:?}");
    let f = finish_in(&layer_of("glass", "blue", json!("n"), 2.0), &[lacquer, blue()]).unwrap();
    for mask in [0.0, 0.5, 1.0] {
        assert!(near(run(&f.graph, mask)[&COAT][0], mask), "{mask}");
    }
}

#[test]
fn a_colored_coat_under_another_dyes_what_it_lies_on() {
    let candy = json!({"id": "candy", "color": "#ffffff", "metalness": 1.0, "roughness": 0.3, "clearcoat": 1,
        "clearcoatColor": "#ff0000"});
    let glass = json!({"id": "glass", "color": "#ffffff", "metalness": 0, "transmissionWeight": 1.0, "roughness": 0.0});
    let f = finish_in(&layer_of("glass", "candy", json!(1.0), 0.0), &[glass, candy]).unwrap();
    assert_eq!((f.base_color, f.coat_color), (0xff0000, 0xffffff));
}

#[test]
fn a_coat_with_a_thickness_buries_the_pattern_and_stays_smooth_over_bumps() {
    let bumpy = |extra: Value| {
        let nodes = vec![
            json!({"id": "n", "type": "noise"}),
            json!({"id": "b", "type": "bump", "in": {"height": "n"}}),
            json!({"id": "p", "type": "principled", "in": {"normal": "b"}}),
        ];
        let mut m = made("m", nodes, "p");
        m.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        finish_in(&m, &[]).unwrap()
    };
    let slot = COAT_ROUGH + 2;
    let (got, deep) = run_deep(&bumpy(json!({"clearcoat": 1, "clearcoatThickness": 0.5})).graph, 0.5);
    assert_eq!((deep, got[&slot]), (vec![0.5], [0.0, 0.0, 1.0, 1.0]));
    let (got, deep) = run_deep(&bumpy(json!({"clearcoat": 1})).graph, 0.5);
    assert!(deep == [0.0] && !got.contains_key(&slot), "a coat without a thickness is as before");
    let (_, deep) = run_deep(&bumpy(json!({"clearcoatThickness": 0.5})).graph, 0.5);
    assert_eq!(deep, [0.0], "no coat, no thickness");
}

#[test]
fn a_material_without_layers_goes_nowhere_down() {
    for m in [mix_of("m", "base", "red", json!({"t": "n"}), 0.5), rough("m", "#ffffff", json!({"clearcoat": 1}))] {
        let f = finish_in(&m, &[rough("base", "#0000ff", json!({})), red()]).unwrap();
        assert!((0..f.graph.ops()).all(|i| f.graph.0[1 + 2 * i][0] != vectors::SINK));
    }
}

#[test]
fn one_side_of_a_layer_alone_draws_whole() {
    let lib = [red(), blue()];
    for (key, id) in [("top", "red"), ("base", "blue")] {
        let x = json!({"id": "x", "type": LAYER, "in": {key: "l"}});
        let got = finish_in(&made("m", vec![library_node("l", id), x], "x"), &lib).unwrap();
        assert_eq!(got, own_finish(&lib[usize::from(id == "blue")]).unwrap(), "{key}");
    }
}

#[test]
fn a_solid_layer_that_covers_all_of_its_base_is_named() {
    let hiding = |m: Value, lib: &[Value]| {
        let g = Graph::of_material(&m);
        let w = Whole::new("m", &g, &own_finish(&m).unwrap(), lib);
        w.hiding(&g).map(|n| n.id.clone())
    };
    let lib = [red(), blue(), green_glass()];
    assert_eq!(hiding(layer_of("red", "blue", json!(1.0), 0.1), &lib).as_deref(), Some("x"));
    assert_eq!(hiding(layer_of("red", "blue", json!(0.9), 0.1), &lib), None);
    assert_eq!(hiding(layer_of("red", "blue", json!("n"), 0.1), &lib), None);
    assert_eq!(hiding(layer_of("glass", "blue", json!(1.0), 0.1), &lib), None);

    let mut inner = layer_of("red", "blue", json!(1.0), 0.1);
    inner["id"] = json!("inner");
    let lib = [red(), blue(), inner];
    assert_eq!(hiding(made("m", vec![library_node("l", "inner")], "l"), &lib), None, "it is not in this graph");
}

#[test]
fn deep_layers_take_no_more_work_than_they_have_nodes() {
    for sides in [["top", "top"], ["base", "base"], ["top", "base"]] {
        let mut nodes =
            vec![json!({"id": "x0", "type": SURFACE, "params": {"transmission": 1, "metallic": 0, "roughness": 0.25}})];
        nodes.extend((1..=40).map(|i| {
            let side = sides[i % 2];
            let other = if side == "top" { "base" } else { "top" };
            json!({"id": format!("x{i}"), "type": LAYER, "in": {side: format!("x{}", i - 1), other: "x0"},
                   "params": {"cover": 0.5}})
        }));
        let m = made("m", nodes, "x40");
        let (say, hear) = std::sync::mpsc::channel();
        std::thread::spawn(move || say.send(finish_in(&m, &[])));
        let f = hear.recv_timeout(std::time::Duration::from_secs(60)).expect("done in time").unwrap();
        assert!(near(f.roughness, 0.25), "{sides:?}: {}", f.roughness);
    }
}

#[test]
fn what_a_layer_covers_moves_as_the_top_does_and_the_rest_as_the_base() {
    let up = |id: &str, strength: f32| {
        let mut nodes = displaced(json!({"strength": strength, "middle": 0.0, "height": 1.0}), json!({}));
        let all = nodes.as_array_mut().unwrap();
        all.push(json!({"id": "bsdf", "type": "principled", "in": {"displacement": "d"}}));
        made(id, all.clone(), "bsdf")
    };
    let lib = [up("high", 3.0), up("low", -1.0), red()];
    let height = |top: &str, base: &str, cover: Value, mask: f32| {
        let f = finish_in(&layer_of(top, base, cover, 0.2), &lib).unwrap();
        run(f.graph.2.as_ref().unwrap(), mask)[&23][0]
    };
    for (mask, want) in [(0.0, -1.0), (0.5, 1.0), (1.0, 3.0)] {
        assert!(near(height("high", "low", json!("n"), mask), want), "{mask}");
        assert!(near(height("high", "red", json!("n"), mask), 3.0 * mask), "{mask}");
        assert!(near(height("red", "low", json!("n"), mask), -1.0), "a top without one lies on the base as it moves");
    }
    assert!(near(height("high", "low", json!(1.0), 0.5), 3.0));
}
