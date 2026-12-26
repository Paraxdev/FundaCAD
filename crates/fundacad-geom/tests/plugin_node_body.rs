//! The FundaCAD.Organic component through the plugin host: node bodies from the generic loft, ellipse, affine map
//! and combine calls. Needs `python scripts/build-plugin-wasm.py FundaCAD.Organic` first.
#![cfg(feature = "plugins")]

use std::f64::consts::PI;
use std::path::Path;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::cache::store::GeomStore;
use fundacad_geom::cache::RebuildCache;
use fundacad_geom::kernel;
use fundacad_geom::mesh::{mesh_result, mesh_result_full, MeshBody, NoPayloadCache, DRAFT};
use fundacad_geom::reply::mesh_body;
use serde_json::{json, Value};

fn built() -> bool {
    fundacad_geom::plugins::load();
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.Organic/geometry.wasm");
    let Ok(made) = p.metadata().and_then(|m| m.modified()) else {
        eprintln!("skipped: build FundaCAD.Organic with scripts/build-plugin-wasm.py");
        return false;
    };
    for f in std::fs::read_dir(p.with_file_name("geometry-rs").join("src")).expect("the sources") {
        let f = f.expect("a source");
        let edited = f.metadata().and_then(|m| m.modified()).expect("a time");
        assert!(edited <= made, "{:?} is newer than geometry.wasm, run scripts/build-plugin-wasm.py", f.file_name());
    }
    true
}

fn build_with(parameters: Value, features: Vec<Value>) -> Rebuild {
    let doc = json!({"parameters": parameters, "features": features});
    let typed: CadDocument = serde_json::from_value(doc.clone()).expect("parses");
    builder::rebuild(&typed, &doc, &NoWatch).expect("not cancelled")
}

fn build(features: Vec<Value>) -> Rebuild {
    build_with(json!({}), features)
}

fn node(id: &str, at: [f64; 3], s: [f64; 3]) -> Value {
    json!({"id": id, "x": at[0], "y": at[1], "z": at[2], "sx": s[0], "sy": s[1], "sz": s[2]})
}

fn body(nodes: Vec<Value>, chains: Value) -> Value {
    json!({"id": "o1", "type": "organic", "nodes": nodes, "chains": chains, "operation": "new"})
}

fn one_solid(r: &Rebuild) -> f64 {
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.bodies.len(), 1);
    let s = &r.bodies[0].shape;
    assert!(opencascade_sys::plugin_ops::po_is_valid(s.raw()), "the solid is not valid");
    let v = kernel::volume(s);
    assert!(v > 0.0, "{v}");
    v
}

fn ellipsoid_volume(s: [f64; 3]) -> f64 {
    4.0 / 3.0 * PI * s[0] * s[1] * s[2]
}

#[test]
fn a_lone_node_is_its_ellipsoid() {
    if !built() {
        return;
    }
    for s in [[5.0, 5.0, 5.0], [8.0, 3.0, 5.0]] {
        let v = one_solid(&build(vec![body(vec![node("n1", [1.0, 2.0, 3.0], s)], json!([]))]));
        let want = ellipsoid_volume(s);
        assert!((v - want).abs() < 0.01 * want, "{s:?}: {v} vs {want}");
    }
}

#[test]
fn a_turned_node_keeps_its_volume_and_turns_its_extent() {
    if !built() {
        return;
    }
    let mut n = node("n1", [0.0, 0.0, 0.0], [10.0, 2.0, 2.0]);
    n["rz"] = json!(90);
    let r = build(vec![body(vec![n], json!([]))]);
    let v = one_solid(&r);
    let want = ellipsoid_volume([10.0, 2.0, 2.0]);
    assert!((v - want).abs() < 0.01 * want, "{v} vs {want}");
    let b = kernel::bbox(&r.bodies[0].shape).expect("a box");
    assert!((b[4] - b[1] - 20.0).abs() < 0.2, "y extent {:?}", b);
    assert!((b[3] - b[0] - 4.0).abs() < 0.2, "x extent {:?}", b);
}

fn three_chain() -> Value {
    body(
        vec![
            node("a", [0.0, 0.0, 0.0], [6.0, 6.0, 6.0]),
            node("b", [20.0, 5.0, 4.0], [4.0, 5.0, 4.0]),
            node("c", [38.0, 0.0, 12.0], [3.0, 3.0, 3.0]),
        ],
        json!([["a", "b", "c"]]),
    )
}

#[test]
fn a_chain_is_one_closed_smooth_solid_a_box_can_cut() {
    if !built() {
        return;
    }
    let r = build(vec![three_chain()]);
    let whole = one_solid(&r);
    // Each end rounds past its node, so the limb reaches beyond both centres.
    let b = kernel::bbox(&r.bodies[0].shape).unwrap();
    assert!(b[0] < -5.0 && b[3] > 40.0, "{b:?}");
    assert!(whole > ellipsoid_volume([6.0, 6.0, 6.0]), "{whole}");

    let cutter = json!({"id": "k", "type": "box", "length": 20, "width": 40, "height": 40, "operation": "cut"});
    let r = build(vec![three_chain(), cutter]);
    let cut = one_solid(&r);
    assert!(cut < whole - 1.0 && cut > 0.2 * whole, "{cut} of {whole}");
}

#[test]
fn turned_nodes_turn_their_sections() {
    if !built() {
        return;
    }
    let flat = |rx: f64| {
        let mut a = node("a", [0.0, 0.0, 0.0], [4.0, 8.0, 2.0]);
        let mut b = node("b", [0.0, 30.0, 0.0], [4.0, 8.0, 2.0]);
        a["ry"] = json!(rx);
        b["ry"] = json!(rx);
        body(vec![a, b], json!([["a", "b"]]))
    };
    let r0 = build(vec![flat(0.0)]);
    let r90 = build(vec![flat(90.0)]);
    let (v0, v90) = (one_solid(&r0), one_solid(&r90));
    assert!((v0 - v90).abs() < 0.02 * v0, "{v0} vs {v90}");
    let (b0, b90) = (kernel::bbox(&r0.bodies[0].shape).unwrap(), kernel::bbox(&r90.bodies[0].shape).unwrap());
    // A node 4 wide and 2 tall, turned a quarter about Y, is 2 wide and 4 tall.
    assert!((b0[3] - b0[0] - 8.0).abs() < 0.3 && (b0[5] - b0[2] - 4.0).abs() < 0.3, "{b0:?}");
    assert!((b90[3] - b90[0] - 4.0).abs() < 0.3 && (b90[5] - b90[2] - 8.0).abs() < 0.3, "{b90:?}");
}

/// The viewport mesh's area at `tolerance`, meshed from scratch.
fn mesh_area(r: &Rebuild, tolerance: f64) -> f64 {
    let b = &r.bodies[0];
    let mb = fundacad_geom::mesh::MeshBody {
        id: b.id.clone(),
        name: b.name.clone(),
        shape: Some(&b.shape),
        ..Default::default()
    };
    let out = fundacad_geom::mesh::mesh_result(&[mb], tolerance, &Default::default());
    let Some(fundacad_protocol::WireBody::Full(m)) = out.bodies.into_iter().next() else {
        panic!("a full body");
    };
    let p = |i: u32| {
        let k = i as usize * 3;
        [m.positions[k] as f64, m.positions[k + 1] as f64, m.positions[k + 2] as f64]
    };
    m.indices
        .chunks_exact(3)
        .map(|t| {
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
        })
        .sum()
}

#[test]
fn a_long_span_meshes_whole() {
    if !built() {
        return;
    }
    // Two spans ten radii long: lofted at the kernel's degree 8 through a section every half radius, the mesher
    // left a sixth of it uncovered at 0.05 mm.
    let spine = [[0.0, 0.0, 0.0], [32.23, -36.79, 12.0], [62.35, -47.77, 12.0]];
    let nodes = spine.iter().enumerate().map(|(i, c)| node(&format!("n{i}"), *c, [5.0; 3])).collect();
    let r = build(vec![body(nodes, json!([["n0", "n1", "n2"]]))]);
    one_solid(&r);
    let brep = kernel::area(&r.bodies[0].shape);
    let mesh = mesh_area(&r, 0.05);
    assert!((mesh - brep).abs() < 0.01 * brep, "mesh {mesh} vs {brep}");
}

/// A limb winding through `n` slanted nodes.
fn winding(n: usize) -> Value {
    let nodes = (0..n).map(|i| {
        let t = i as f64;
        let (at, r) =
            ([7.0 + 14.0 * t, 3.0 + 9.0 * (t * 0.7).sin(), -5.0 + 6.0 * (t * 0.45).cos()], 5.0 + (i % 3) as f64);
        let mut n = node(&format!("n{}", i + 1), at, [r, r * 0.8, r * 1.1]);
        n["ry"] = json!(12);
        n["rz"] = json!(20);
        n
    });
    let ids: Vec<String> = (1..=n).map(|i| format!("n{i}")).collect();
    body(nodes.collect(), json!([ids]))
}

/// Documents saved before nodes had shown names, and before drafts, with what they built then.
#[test]
fn a_saved_body_keeps_its_volume_and_bounds() {
    if !built() {
        return;
    }
    for (n, volume, lo, hi) in [
        (2, 1926.309, [2.086, -1.126, -6.217], [26.897, 13.750, 7.081]),
        (10, 14328.894, [2.086, -10.738, -18.132], [137.913, 17.574, 6.973]),
    ] {
        let r = build(vec![winding(n)]);
        let v = one_solid(&r);
        assert!((v - volume).abs() < 0.01, "{n} nodes: {v}");
        let b = kernel::bbox(&r.bodies[0].shape).expect("a box");
        for (got, want) in [(&b[..3], lo), (&b[3..], hi)] {
            for (g, w) in got.iter().zip(want) {
                assert!((g - w).abs() < 0.002, "{n} nodes: {got:?} is not {want:?}");
            }
        }
    }
}

/// The volume a closed mesh holds.
fn held(m: &fundacad_protocol::MeshResult) -> f64 {
    let fundacad_protocol::WireBody::Full(b) = &m.bodies[0] else { panic!("a stub") };
    let p = |i: u32| {
        let k = i as usize * 3;
        glam::DVec3::new(b.positions[k].into(), b.positions[k + 1].into(), b.positions[k + 2].into())
    };
    b.indices.chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2])))).sum::<f64>() / 6.0
}

#[test]
fn a_draft_shows_the_whole_limb() {
    if !built() {
        return;
    }
    let mut short = Vec::new();
    for (n, dy) in
        [(4, 0.0), (10, -6.0), (12, 12.0), (16, 0.0), (20, 0.0), (20, 6.0), (30, 0.0), (30, -12.0), (30, 12.0)]
    {
        let mut f = winding(n);
        let y = f["nodes"][n / 2]["y"].as_f64().expect("a number");
        f["nodes"][n / 2]["y"] = json!(y + dy);
        let r = build(vec![f]);
        let brep = one_solid(&r);
        let bodies = [MeshBody { draft: true, ..mesh_body(&r.bodies[0]) }];
        let m = mesh_result_full(&bodies, 0.1, &serde_json::Map::new(), &mut NoPayloadCache, &mut |_, _| {});
        assert_eq!(m.fields.get(DRAFT), Some(&json!(true)), "{n} nodes at {dy} are not drafted");
        let off = 1.0 - held(&m) / brep;
        if off.abs() > 0.05 {
            short.push(format!("{n} nodes at {dy}: {:.1} % short", 100.0 * off));
        }
    }
    assert!(short.is_empty(), "{short:#?}");
}

fn triangles(m: &fundacad_protocol::MeshResult) -> usize {
    let fundacad_protocol::WireBody::Full(b) = &m.bodies[0] else { panic!("a stub") };
    b.indices.len() / 3
}

#[test]
fn a_heavy_body_is_drafted_only_when_asked_and_then_meshed_as_if_never_drafted() {
    if !built() {
        return;
    }
    let known = serde_json::Map::new();
    let build = |cache: &mut RebuildCache, f: Value| {
        let raw = json!({"parameters": {}, "features": [f]});
        let typed: CadDocument = serde_json::from_value(raw.clone()).expect("parses");
        cache.rebuild(&typed, &raw, &NoWatch).expect("not cancelled")
    };
    let mut cache = RebuildCache::new(None);
    let r = build(&mut cache, winding(10));
    let mut mesh = |r: &Rebuild, draft: bool| {
        cache.draft = draft;
        cache.mesh(r, 0.1, &known, &mut |_, _| {})
    };
    let draft = mesh(&r, true);
    let full = mesh(&r, false);
    let kept = mesh(&r, true);
    let fresh = mesh_result(&[mesh_body(&build_with(json!({}), vec![winding(10)]).bodies[0])], 0.1, &known);
    assert_eq!(draft.fields.get(DRAFT), Some(&json!(true)));
    assert_eq!((full.fields.get(DRAFT), kept.fields.get(DRAFT)), (None, None), "a full mesh made is kept");
    assert!(triangles(&draft) * 3 < triangles(&full), "{} and {}", triangles(&draft), triangles(&full));
    assert_eq!((triangles(&full), triangles(&kept)), (triangles(&fresh), triangles(&fresh)));

    let mut cache = RebuildCache::new(None);
    let r =
        build(&mut cache, json!({"id": "b1", "type": "box", "width": 7, "height": 5, "depth": 9, "operation": "new"}));
    cache.draft = true;
    assert_eq!(cache.mesh(&r, 0.1, &known, &mut |_, _| {}).fields.get(DRAFT), None, "a light body needs none");
}

/// The stored bytes keep a mesh but not the angle it was made at.
#[test]
fn a_body_stored_while_it_shows_a_draft_is_meshed_in_full_after_a_restore() {
    if !built() {
        return;
    }
    let known = serde_json::Map::new();
    let root = std::env::temp_dir().join(format!("fundacad-draft-blob-{}", std::process::id()));
    let store = GeomStore::open(&root).expect("a store");
    let r = build(vec![winding(4)]);
    let bodies = [MeshBody { draft: true, ..mesh_body(&r.bodies[0]) }];
    let draft = mesh_result_full(&bodies, 0.1, &known, &mut NoPayloadCache, &mut |_, _| {});
    let key = "5c".repeat(16);
    store.put_blob(&key, &r.bodies[0].shape).expect("stored");
    let restored = store.get_blob(&key).expect("restored");
    let again = mesh_result(&[MeshBody { shape: Some(&restored), ..mesh_body(&r.bodies[0]) }], 0.1, &known);
    let fresh = mesh_result(&[mesh_body(&build(vec![winding(4)]).bodies[0])], 0.1, &known);
    let _ = std::fs::remove_dir_all(&root);
    assert!(triangles(&draft) < triangles(&fresh));
    assert_eq!(triangles(&again), triangles(&fresh));
}

#[test]
fn a_cancel_stops_the_mesh_of_a_heavy_body_and_the_next_one_is_whole() {
    if !built() {
        return;
    }
    let r = build(vec![winding(10)]);
    let bodies = [mesh_body(&r.bodies[0])];
    let known = serde_json::Map::new();
    let token = fundacad_protocol::CancelToken::default();
    let cancel = fundacad_geom::cancel::install(Some(token.clone()));
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        token.cancel();
        std::time::Instant::now()
    });
    let stopped = mesh_result(&bodies, 0.1, &known);
    let late = std::time::Instant::now().saturating_duration_since(canceller.join().unwrap());
    drop(cancel);
    assert!(stopped.bodies.is_empty(), "the mesh finished before the cancel, the test proves nothing");
    assert!(late < std::time::Duration::from_millis(400), "it ran on for {late:?}");
    let again = mesh_result(&bodies, 0.1, &known);
    let fresh = mesh_result(&[mesh_body(&build(vec![winding(10)]).bodies[0])], 0.1, &known);
    assert_eq!(triangles(&again), triangles(&fresh));
}

#[test]
fn a_box_cutting_a_limb_in_two_keeps_both_pieces() {
    if !built() {
        return;
    }
    // Placed in the app by clicking. A smoothed loft here came out of the cut with only the small piece left.
    let limb = body(
        vec![
            node("n1", [-0.000003, 0.0, 0.0], [16.0, 5.0, 5.0]),
            node("n2", [32.234547, -36.786047, 12.0], [5.0; 3]),
            node("n3", [62.353181, -47.767785, 12.0], [5.0; 3]),
            node("n4", [71.702167, -38.645596, 17.831926], [5.0; 3]),
        ],
        json!([["n1", "n2", "n3", "n4"]]),
    );
    let whole = one_solid(&build(vec![limb.clone()]));
    let slab = json!({"id": "k", "type": "box", "length": 16, "width": 60, "height": 60});
    let mut cut = slab.clone();
    cut["operation"] = json!("cut");
    let mut common = slab;
    common["operation"] = json!("intersect");
    let kept = one_solid(&build(vec![limb.clone(), cut]));
    let inside = one_solid(&build(vec![limb, common]));
    assert!((kept + inside - whole).abs() < 0.01 * whole, "{kept} + {inside} vs {whole}");
    assert!(kept > 0.5 * whole, "{kept} of {whole}");
}

fn y_shape(blend: Option<f64>) -> Value {
    let mut f = body(
        vec![
            node("root", [0.0, 0.0, 0.0], [5.0, 5.0, 5.0]),
            node("fork", [0.0, 0.0, 20.0], [5.0, 5.0, 5.0]),
            node("left", [-14.0, 0.0, 34.0], [3.0, 3.0, 3.0]),
            node("right", [14.0, 0.0, 34.0], [3.0, 3.0, 3.0]),
        ],
        json!([["root", "fork", "left"], ["fork", "right"]]),
    );
    if let Some(b) = blend {
        f["blend"] = json!(b);
    }
    f
}

#[test]
fn a_fork_fuses_and_blends_or_says_why_not() {
    if !built() {
        return;
    }
    let plain = one_solid(&build(vec![y_shape(None)]));
    let r = build(vec![y_shape(Some(2.0))]);
    let blended = one_solid(&r);
    let warned = r.diagnostics.iter().any(|d| d.get("kind").and_then(Value::as_str) == Some("edgeOpFailed"));
    if !warned {
        // A concave junction rounded over adds material.
        assert!(blended > plain, "{blended} vs {plain}");
    }
    assert!((blended - plain).abs() < 0.1 * plain, "{blended} vs {plain}");
}

#[test]
fn a_size_bound_to_a_parameter_follows_it() {
    if !built() {
        return;
    }
    let f = || {
        let mut n = node("n1", [0.0, 0.0, 0.0], [5.0, 5.0, 5.0]);
        n["sx"] = json!("r");
        n["sy"] = json!("q");
        body(vec![n], json!([]))
    };
    let small = one_solid(&build_with(json!({"r": 4, "q": 8}), vec![f()]));
    let large = one_solid(&build_with(json!({"r": 6, "q": 12}), vec![f()]));
    assert!((small - ellipsoid_volume([4.0, 8.0, 5.0])).abs() < 0.01 * small, "{small}");
    assert!((large - ellipsoid_volume([6.0, 12.0, 5.0])).abs() < 0.01 * large, "{large}");
}

#[test]
fn bad_chains_are_named() {
    if !built() {
        return;
    }
    let r = build(vec![body(vec![node("a", [0.0; 3], [5.0; 3])], json!([["a", "zz"]]))]);
    let said = &r.errors[0].message;
    assert!(said.contains("chain 1 runs through a node that is not in the list") && !said.contains("zz"), "{said}");
    let mut flat = node("n9", [31.0, -4.0, 7.0], [5.0; 3]);
    flat["sy"] = json!(0);
    let r = build(vec![body(vec![node("n4", [2.0, 1.0, 3.0], [5.0; 3]), flat], json!([]))]);
    let said = &r.errors[0].message;
    assert!(said.contains("node 2 radius Y must be greater than 0") && !said.contains("n9"), "{said}");
    let twin = |id: &str| node(id, [12.0, -7.0, 4.0], [5.0; 3]);
    let r = build(vec![body(vec![twin("n8"), twin("n3")], json!([["n8", "n3"]]))]);
    let said = &r.errors[0].message;
    assert!(said.contains("nodes 1 and 2 sit on the same point"), "{said}");
    let r = build(vec![body(vec![], json!([]))]);
    assert!(r.errors[0].message.contains("node"), "{}", r.errors[0].message);
}
