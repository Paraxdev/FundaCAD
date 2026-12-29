use glam::{vec3, Quat, Vec3};
use serde_json::{json, Value};

use super::*;
use crate::viewport::shader_program::tools::tests::on_gpu;

/// A row with how many each case has, then the cases: what one is read at and its program.
const MAIN: &str = "
@group(0) @binding(1) var<storage, read> rows: array<vec4f>;
@group(0) @binding(2) var<storage, read_write> results: array<f32>;
@group(0) @binding(3) var graph_pictures: texture_2d_array<f32>;
var<private> first: u32;
fn graph_op(i: u32) -> vec4f { return rows[first + 2u + min(i, u32(rows[0].x) - 3u)]; }
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id: vec3u) {
  first = 1u + id.x / 3u * u32(rows[0].x);
  let p = rows[first];
  g_foot = p.w;
  let n = rows[first + 1u].xyz;
  results[id.x] = graph_run(p.xyz, n, n).base[id.x % 3u];
}
";

pub(in crate::viewport) fn color_of(nodes: Value, from: &str) -> Program {
    let mut all = nodes.as_array().unwrap().clone();
    all.push(json!({"id": "bsdf", "type": "principled", "in": {"baseColor": from}}));
    all.push(json!({"id": "out", "type": "output", "in": {"surface": "bsdf"}}));
    let g = Graph::of_json(&json!({"nodes": all, "output": "out"})).unwrap();
    let r = report(&g);
    assert!(r.undrawn.is_empty() && r.too_big.is_empty(), "{from}: {:?} {:?}", r.undrawn, r.too_big);
    r.program
}

pub(in crate::viewport) fn one(kind: &str, params: Value, output: &str) -> Program {
    color_of(json!([{"id": "k", "type": kind, "params": params}]), &format!("k{output}"))
}

/// Where a program is read: the point, the way the surface faces and how many mm the sample covers.
pub(in crate::viewport) type At = (Vec3, Vec3, f32);

pub(in crate::viewport) const LO: Vec3 = vec3(90.0, -7.0, 21.0);
pub(in crate::viewport) const HI: Vec3 = vec3(130.0, 25.0, 43.0);
const NUMBER: f32 = 0.37;

/// The colors of each program at each place, for a body off the origin. None without a GPU.
pub(in crate::viewport) fn colors(programs: &[Program], places: &[At]) -> Option<Vec<Vec<Vec3>>> {
    colors_near(programs, places, None)
}

/// The same beside what `near` holds, moved by its vector.
pub(in crate::viewport) fn colors_near(
    programs: &[Program],
    places: &[At],
    near: Option<(&Grid, Vec3)>,
) -> Option<Vec<Vec<Vec3>>> {
    let mut cases = vec![];
    for p in programs {
        for (at, n, foot) in places {
            let mut rows = vec![at.extend(*foot).to_array(), n.extend(0.0).to_array()];
            p.place((LO, HI), NUMBER, near, &mut rows);
            cases.push(rows);
        }
    }
    let rows = cases.iter().map(Vec::len).max().unwrap_or(0);
    cases.iter_mut().for_each(|c| c.resize(rows, [0.0; 4]));
    let count = 3 * cases.len();
    cases.insert(0, vec![[rows as f32, 0.0, 0.0, 0.0]]);
    let Some(got) = on_gpu(MAIN, cases.concat().as_flattened(), count) else {
        eprintln!("no GPU, the patterns are not checked");
        return None;
    };
    let got: Vec<Vec3> = got.chunks_exact(3).map(Vec3::from_slice).collect();
    Some(got.chunks_exact(places.len()).map(<[Vec3]>::to_vec).collect())
}

/// Points spread over a slanted face through the body's middle.
fn spread(count: usize, side: f32, foot: f32) -> Vec<At> {
    let n = vec3(0.2, -0.3, 0.93).normalize();
    let (a, b) = n.any_orthonormal_pair();
    let mid = (LO + HI) * 0.5;
    let at = |i: usize| {
        let (x, y) = ((i as f32 * 0.754_877_7).fract() - 0.5, (i as f32 * 0.569_840_3).fract() - 0.5);
        mid + side * (a * x + b * y)
    };
    (0..count).map(|i| (at(i), n, foot)).collect()
}

fn mean(v: &[Vec3]) -> Vec3 {
    v.iter().sum::<Vec3>() / v.len() as f32
}

#[test]
fn every_built_pattern_draws_each_of_its_outputs() {
    for s in &SPECS {
        for (key, _) in s.outputs {
            let output = if *key == s.outputs[0].0 { String::new() } else { format!(":{key}") };
            let p = one(s.kind, json!({}), &output);
            assert!(p.used()[1..].chunks_exact(2).any(|r| CODES.contains(&r[0][0])), "{} {key}", s.kind);
        }
        assert!(crate::viewport::shader_graph::addable().any(|k| k == s.kind), "{}", s.kind);
    }
    let wgsl = fundacad_tracer::GRAPH_WGSL;
    for code in CODES {
        assert!(wgsl.contains(&format!("case {code}u: {{")), "op {code}");
    }
}

#[test]
fn a_tile_pattern_is_taken_once_for_all_its_outputs() {
    let nodes = json!([
        {"id": "k", "type": "tiles"},
        {"id": "x", "type": "blend", "in": {"a": "k", "b": "k:random", "t": "k:joint"}},
    ]);
    let p = color_of(nodes, "x");
    assert_eq!(p.used()[1..].chunks_exact(2).filter(|r| r[0][0] == TILES).count(), 1);
}

#[test]
fn square_tiles_are_as_high_as_wide() {
    let sizes = |shape: &str| {
        let p = one("tiles", json!({"shape": shape, "width": 12, "height": 3}), ":joint");
        let k = p.used()[1..].chunks_exact(2).find(|r| r[0][0] == TILES).unwrap()[1];
        (k[0], k[1])
    };
    assert_eq!((sizes("square"), sizes("herringbone")), ((12.0, 12.0), (12.0, 3.0)));
}

#[test]
fn bricks_lie_in_rows_with_a_joint_between_and_a_number_each() {
    let up = Vec3::Z;
    // Bricks of 10 by 4 with joints of 2, the rows half a brick apart, on the top face.
    let at = |x: f32, y: f32| (vec3(x, y, 43.0), up, 0.01);
    let places =
        [at(98.0, 3.0), at(100.0, 1.5), at(107.8, 3.0), at(110.0, 3.0), at(98.0, 6.0), at(104.0, 9.0), at(102.0, 9.0)];
    let params = json!({"width": 10, "height": 4, "joint": 2, "shift": 0.5, "rounded": 0});
    let all = [":joint", ":random", ":value"].map(|o| one("brick", params.clone(), o));
    let Some(got) = colors(&all, &places) else { return };
    let joint: Vec<f32> = got[0].iter().map(|c| c.x).collect();
    assert_eq!(joint, [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0], "{joint:?}");
    let random: Vec<f32> = got[1].iter().map(|c| c.x).collect();
    assert_eq!(random[0], random[1], "one brick");
    assert!(random[0] != random[3] && random[0] != random[5], "{random:?}");
    for (v, j) in got[2].iter().zip(&joint) {
        assert_eq!(v.x, 1.0 - j);
    }
}

/// Each pattern seen from too far off is the mean of what it is up close.
#[test]
fn a_pattern_smaller_than_a_pixel_is_its_own_average() {
    let cases = [
        one("brick", json!({}), ":joint"),
        one("brick", json!({"rounded": 0}), ""),
        one("tiles", json!({}), ":joint"),
        one("tiles", json!({"shape": "hexagon", "joint": 2}), ":joint"),
        one("tiles", json!({"shape": "herringbone", "joint": 1}), ":joint"),
        one("checker", json!({}), ":value"),
        one("dots", json!({}), ""),
        one("dots", json!({"shift": 0.3}), ":random"),
        one("wood", json!({}), ":value"),
        one("marble", json!({"scale": 8}), ":value"),
        one("whitenoise", json!({}), ":color"),
        one("flakes", json!({}), ""),
        one("voronoi", json!({}), ":random"),
        one("voronoi", json!({"feature": "rounded"}), ""),
    ];
    let Some(near) = colors(&cases, &spread(1500, 300.0, 0.001)) else { return };
    let Some(far) = colors(&cases, &spread(40, 300.0, 1000.0)) else { return };
    for (i, (near, far)) in near.iter().zip(&far).enumerate() {
        assert!(far.iter().all(|c| c.distance(far[0]) < 1e-3), "case {i} still shows");
        assert!(near.iter().any(|c| c.distance(near[0]) > 0.05), "case {i} is flat up close");
        assert!(mean(near).distance(far[0]) < 0.09, "case {i}: {} up close, {} far off", mean(near), far[0]);
    }
}

#[test]
fn wood_runs_through_the_body_along_its_axis() {
    let p = one("wood", json!({"axis": "alongX", "fiber": 0, "wander": 0}), ":value");
    let at = |x: f32, y: f32| (vec3(x, y, 30.0), Vec3::Z, 0.001);
    let places = [at(92.0, 4.0), at(127.0, 4.0), at(92.0, 5.4)];
    let Some(got) = colors(&[p], &places) else { return };
    assert!(got[0][0].distance(got[0][1]) < 1e-3, "{:?}", got[0]);
    assert!(got[0][0].distance(got[0][2]) > 0.05, "{:?}", got[0]);
}

#[test]
fn a_gradient_runs_from_the_middle_of_the_body() {
    let mid = (LO + HI) * 0.5;
    let at = |d: Vec3| (mid + d, Vec3::Z, 0.01);
    let places = [at(vec3(3.0, 4.0, -2.5)), at(vec3(3.0, 4.0, 5.0)), at(vec3(30.0, 0.0, 0.0))];
    let fade = |way: &str| one("fade", json!({"way": way, "start": 0, "length": 10}), "");
    let Some(got) = colors(&[fade("linear"), fade("ball"), fade("tube")], &places) else { return };
    let want = [[0.0, 0.5, 0.0], [31.25f32.sqrt() / 10.0, 50.0f32.sqrt() / 10.0, 1.0], [0.5, 0.5, 1.0]];
    for (got, want) in got.iter().zip(want) {
        for (got, want) in got.iter().zip(want) {
            assert!((got.x - want).abs() < 1e-4, "{got} {want}");
        }
    }
}

#[test]
fn random_per_body_is_the_number_of_the_body() {
    let Some(got) = colors(&[one("bodyrandom", json!({}), "")], &spread(3, 20.0, 0.1)) else { return };
    assert!(got[0].iter().all(|c| (c.x - NUMBER).abs() < 1e-6), "{got:?}");
    let numbers: Vec<f32> = (0..200).map(|i| fundacad_tracer::body_number(&format!("body{i}"))).collect();
    let mut sorted = numbers.clone();
    sorted.sort_by(f32::total_cmp);
    sorted.dedup();
    assert_eq!(sorted.len(), 200);
    assert!(sorted[0] < 0.05 && sorted[199] > 0.95 && sorted[199] < 1.0);
    let steps = numbers.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / 199.0;
    assert!((0.2..0.5).contains(&steps), "neighbors in the tree look alike: {steps}");
}

/// The Picture node shows its checker while it has no picture, which is enough to see where it lies.
#[test]
fn a_picture_with_a_place_lies_on_a_body_off_the_origin_as_one_without() {
    let picture = |projection: &str, place: Value, from: Option<&str>| {
        let mut own = json!({"id": "i", "type": "picture", "params": {"projection": projection, "width": 24}});
        if let Some(from) = from {
            own["in"] = json!({"position": from});
        }
        color_of(json!([own, place]), "i")
    };
    let q = Quat::from_rotation_z(0.6) * Quat::from_rotation_y(-0.3) * Quat::from_rotation_x(0.8);
    let mid = (LO + HI) * 0.5;
    let places = spread(300, 30.0, 0.01);
    let back: Vec<At> =
        places.iter().map(|(p, n, f)| (mid + q.inverse() * (*p - mid) / 2.0, q.inverse() * *n, *f)).collect();
    for projection in ["box", "flat", "sphere"] {
        let mapping = |params: Value| json!({"id": "m", "type": "mapping", "params": params});
        let bare = picture(projection, mapping(json!({})), None);
        let set = json!({"turnX": 0.8, "turnY": -0.3, "turnZ": 0.6, "scaleX": 2, "scaleY": 2, "scaleZ": 2});
        // A bend of nothing keeps the place from being folded into one without a wire.
        let nudge = mapping(json!({"moveX": 1e-6}));
        let body = json!({"id": "m", "type": "position"});
        let all = [
            bare.clone(),
            picture(projection, nudge, Some("m")),
            picture(projection, body, Some("m:body")),
            picture(projection, mapping(set), Some("m")),
        ];
        let Some(got) = colors(&all, &places) else { return };
        let Some(want) = colors(&[bare], &back) else { return };
        let off = |a: &[Vec3], b: &[Vec3]| a.iter().zip(b).filter(|(a, b)| a.distance(**b) > 0.01).count();
        assert!(got[0].iter().any(|c| c.distance(got[0][0]) > 0.1), "{projection} shows nothing");
        assert!(off(&got[1], &got[0]) <= 1 && off(&got[2], &got[0]) == 0, "{projection} left the body");
        if projection != "sphere" {
            let off = off(&got[3], &want[0]);
            assert!(off <= 6, "{projection} turned and scaled about another point: {off}");
        }
    }
}

#[test]
fn a_turned_normal_turns_with_its_pattern() {
    let flakes = |from: Option<&str>| {
        let mut k = json!({"id": "k", "type": "flakes", "params": {"scale": 4, "tilt": 0.4}});
        if let Some(from) = from {
            k["in"] = json!({"position": from});
        }
        let turn = json!({"id": "m", "type": "mapping", "params": {"turnX": 0.8, "turnY": -0.3, "turnZ": 2.6}});
        let half =
            json!({"id": "h", "type": "vectormath", "params": {"op": "scale", "t": 0.5}, "in": {"a": "k:normal"}});
        let up =
            json!({"id": "u", "type": "vectormath", "params": {"bX": 0.5, "bY": 0.5, "bZ": 0.5}, "in": {"a": "h"}});
        color_of(json!([k, turn, half, up]), "u")
    };
    let q = Quat::from_rotation_z(2.6) * Quat::from_rotation_y(-0.3) * Quat::from_rotation_x(0.8);
    let places = spread(100, 30.0, 0.01);
    let back: Vec<At> = places.iter().map(|(p, n, f)| (q.inverse() * *p, q.inverse() * *n, *f)).collect();
    let Some(got) = colors(&[flakes(Some("m"))], &places) else { return };
    let Some(want) = colors(&[flakes(None)], &back) else { return };
    let near = got[0].iter().zip(&want[0]).filter(|(a, b)| {
        let (a, b) = (**a * 2.0 - 1.0, **b * 2.0 - 1.0);
        a.distance(q * b) < 0.01
    });
    let near = near.count();
    assert!(near >= 97, "{near} of 100");
}

#[test]
fn a_turned_pattern_keeps_the_number_of_its_chips() {
    let flakes = |uneven: f32| {
        let k = json!({"id": "k", "type": "flakes", "in": {"position": "m"}, "params": {"scale": 4, "uneven": uneven}});
        let turn = json!({"id": "m", "type": "mapping", "params": {"turnX": 0.8, "turnY": -0.3, "turnZ": 2.6}});
        color_of(json!([k, turn]), "k")
    };
    let Some(got) = colors(&[flakes(1.0)], &spread(100, 30.0, 0.01)) else { return };
    for c in &got[0] {
        assert!((c.x - c.y).abs() < 1e-6 && (c.x - c.z).abs() < 1e-6, "{c}");
    }
}

#[test]
fn every_setting_to_its_ends_gives_a_number() {
    let mut all = vec![];
    for s in &SPECS {
        for end in [false, true] {
            let mut params = serde_json::Map::new();
            for (key, p) in s.params {
                match p {
                    Param::Float { lo, hi, .. } => {
                        drop(params.insert((*key).into(), json!(if end { *hi } else { *lo })))
                    }
                    Param::Choice(o) => drop(params.insert((*key).into(), json!(o[if end { o.len() - 1 } else { 0 }]))),
                    _ => {}
                }
            }
            for (key, _) in s.outputs {
                let output = if *key == s.outputs[0].0 { String::new() } else { format!(":{key}") };
                all.push(one(s.kind, Value::Object(params.clone()), &output));
            }
        }
    }
    let mut places = spread(40, 80.0, 0.0);
    places.extend(spread(10, 1e6, 3.0));
    places.push((Vec3::ZERO, Vec3::X, 0.0));
    let Some(got) = colors(&all, &places) else { return };
    for (i, c) in got.iter().enumerate() {
        assert!(c.iter().all(|c| c.is_finite() && c.min_element() >= 0.0 && c.max_element() <= 1.0), "case {i}: {c:?}");
    }
}

#[test]
fn decals_face_one_direction_and_do_not_repeat_past_the_picture() {
    let projections = ["decalPlus", "decalMinus", "flat"];
    let programs = projections.map(|projection| {
        one("picture", json!({"projection":projection,"axis":"alongX","width":12,"offsetX":1.5,"turn":0.35}), "")
    });
    let mid = (LO + HI) * 0.5;
    let n = vec3(0.8, 0.6, 0.);
    let samples = [
        (mid + Vec3::X * 20., n, 0.01),
        (mid - Vec3::X * 20., -n, 0.01),
        (mid, Vec3::Y, 0.01),
        (mid + Vec3::Y * 15., n, 0.01),
    ];
    let Some(rows) = colors(&programs, &samples) else { return };
    assert_eq!(
        rows.iter().map(|row| row.iter().map(|c| c.length() > 0.01).collect::<Vec<_>>()).collect::<Vec<_>>(),
        [[true, false, false, false], [false, true, false, false], [true, true, true, true]]
    );
}
