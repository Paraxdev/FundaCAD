//! Node bodies through the plugin component: `-- [runs] [name]`. Each body's build and mesh, a drag's step with the
//! caches warm at full quality and as the draft a drag shows, and how fast a cancelled full mesh stops. Needs `python scripts/build-plugin-wasm.py FundaCAD.Organic` first.
//! FUNDACAD_BENCH_PHASES=1 adds where the mesh time went.

use std::time::Instant;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::cache::RebuildCache;
use fundacad_geom::{kernel, reply};
use fundacad_protocol::JobResult;
use serde_json::{json, Map, Value};

/// A drag's steps.
const STEPS: usize = 20;

fn node(i: usize, at: [f64; 3], r: f64) -> Value {
    json!({"id": format!("n{}", i + 1), "x": at[0], "y": at[1], "z": at[2],
        "sx": r, "sy": r * 0.8, "sz": r * 1.1, "rx": 0, "ry": 12, "rz": 20})
}

fn body(nodes: Vec<Value>, chains: Vec<Vec<usize>>) -> Value {
    let chains: Vec<Vec<String>> = chains.iter().map(|c| c.iter().map(|i| format!("n{}", i + 1)).collect()).collect();
    json!({"id": "o1", "type": "organic", "nodes": nodes, "chains": chains, "operation": "new", "blend": 0})
}

/// One limb winding through every node.
fn limb(n: usize) -> Value {
    let at = |i: usize| {
        let t = i as f64;
        [7.0 + 14.0 * t, 3.0 + 9.0 * (t * 0.7).sin(), -5.0 + 6.0 * (t * 0.45).cos()]
    };
    body((0..n).map(|i| node(i, at(i), 5.0 + (i % 3) as f64)).collect(), vec![(0..n).collect()])
}

/// A trunk with a two node branch off every other node of it.
fn tree(n: usize) -> Value {
    let trunk = n / 2 + 1;
    let mut nodes: Vec<Value> =
        (0..trunk).map(|i| node(i, [7.0 + 16.0 * i as f64, 3.0 + 4.0 * (i as f64).sin(), -5.0], 6.0)).collect();
    let mut chains = vec![(0..trunk).collect::<Vec<_>>()];
    for j in trunk..n {
        let root = (j - trunk) % trunk;
        let side = if j % 2 == 0 { 1.0 } else { -1.0 };
        nodes.push(node(j, [9.0 + 16.0 * root as f64, side * 26.0, 4.0], 4.0));
        chains.push(vec![root, j]);
    }
    body(nodes, chains)
}

/// Overlapping nodes on no chain.
fn loose(n: usize) -> Value {
    body((0..n).map(|i| node(i, [7.0 + 7.0 * i as f64, 3.0 + 2.0 * (i as f64).sin(), -5.0], 5.0)).collect(), vec![])
}

fn doc(f: Value) -> (CadDocument, Value) {
    let raw = json!({"parameters": {}, "features": [f]});
    (serde_json::from_value(raw.clone()).expect("the document types"), raw)
}

fn nudged(f: &Value, step: usize) -> Value {
    let mut f = f.clone();
    let nodes = f["nodes"].as_array_mut().expect("nodes");
    let mid = nodes.len() / 2;
    let y = nodes[mid]["y"].as_f64().expect("a number");
    nodes[mid]["y"] = json!(y + 0.1 * step as f64);
    f
}

/// The mesh's triangles and the volume they hold, how far it falls short of the body.
fn triangles(m: &JobResult) -> (usize, f64) {
    let (mut n, mut six) = (0, 0.0);
    let JobResult::Mesh(m) = m else { return (0, 0.0) };
    for b in &m.bodies {
        let fundacad_protocol::WireBody::Full(b) = b else { continue };
        n += b.indices.len() / 3;
        let p = |i: u32| {
            let k = i as usize * 3;
            glam::DVec3::new(b.positions[k].into(), b.positions[k + 1].into(), b.positions[k + 2].into())
        };
        six += b.indices.chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2])))).sum::<f64>();
    }
    (n, six / 6.0)
}

/// How long a full mesh runs on after a cancel that comes 150 ms into it.
fn late(typed: &CadDocument, raw: &Value) -> f64 {
    let r = builder::rebuild(typed, raw, &NoWatch).expect("not cancelled");
    let token = fundacad_protocol::CancelToken::default();
    let _cancel = fundacad_geom::cancel::install(Some(token.clone()));
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        token.cancel();
        Instant::now()
    });
    fundacad_geom::mesh::mesh_result(&r.bodies.iter().map(reply::mesh_body).collect::<Vec<_>>(), 0.1, &Map::new());
    let ended = Instant::now();
    let at = canceller.join().expect("the canceller ends");
    ended.saturating_duration_since(at).as_secs_f64() * 1000.0
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn main() {
    let runs: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(5);
    let only = std::env::args().nth(2).unwrap_or_default();
    fundacad_geom::plugins::load();
    let known = Map::new();
    let mut cases = Vec::new();
    for n in [2, 10, 30] {
        cases.push((format!("limb {n}"), limb(n)));
        cases.push((format!("tree {n}"), tree(n)));
        cases.push((format!("loose {n}"), loose(n)));
    }
    for (name, f) in cases.into_iter().filter(|(n, _)| n.contains(&only)) {
        let (typed, raw) = doc(f.clone());
        let (mut built, mut meshed) = (Vec::new(), Vec::new());
        let mut said = String::new();
        for _ in 0..runs {
            let t = Instant::now();
            let r = builder::rebuild(&typed, &raw, &NoWatch).expect("not cancelled");
            built.push(ms(t));
            let t = Instant::now();
            let mesh = reply::mesh_result(&r.bodies, 0.1, &known, &NoWatch);
            meshed.push(ms(t));
            let triangles = triangles(&mesh);
            said = match r.bodies.first() {
                Some(b) => {
                    let (n, sagged) = triangles;
                    let v = kernel::volume(&b.shape);
                    format!(
                        "{} spans, {n} triangles, {:.3} % short, volume {v:.3} box {:.2?}",
                        opencascade::mesh_access::spline_spans(&b.shape),
                        100.0 * (1.0 - sagged / v),
                        kernel::bbox(&b.shape)
                    )
                }
                None => format!("{:?}", r.errors),
            };
        }
        let mut cache = RebuildCache::new(None);
        let r = cache.rebuild(&typed, &raw, &NoWatch).expect("not cancelled");
        cache.mesh(&r, 0.1, &known, &mut |_, _| {});
        let mut drag = |draft: bool, steps: usize| {
            cache.draft = draft;
            let took: Vec<f64> = (1..=steps)
                .map(|k| {
                    let (typed, raw) = doc(nudged(&f, k + usize::from(draft) * STEPS));
                    let t = Instant::now();
                    let r = cache.rebuild(&typed, &raw, &NoWatch).expect("not cancelled");
                    cache.mesh(&r, 0.1, &known, &mut |_, _| {});
                    ms(t)
                })
                .collect();
            (median(took.clone()), took.iter().sum::<f64>())
        };
        let (draft, drafts) = drag(true, STEPS);
        let (full, _) = drag(false, 3);
        println!(
            "{name:9} build {:7.1}  mesh {:7.1}  full step {full:7.1}  step {draft:7.1}  {STEPS} steps {drafts:8.0} ms  cancel {:5.0}  {said}",
            median(built),
            median(meshed),
            late(&typed, &raw),
        );
    }
}
