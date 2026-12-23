//! What one frame and one drag step of the node editor cost, run by hand with `--ignored --nocapture`.

use std::hint::black_box;
use std::time::Instant;

use fundacad_tracer::graph_preview::GraphPreview;
use serde_json::json;

use super::node_previews;
use crate::viewport::material;
use crate::viewport::shader_graph::{self, layout, Edit};
use crate::viewport::shader_guide;
use crate::viewport::shader_program;

const RUNS: u32 = 200;

fn time(name: &str, mut f: impl FnMut()) {
    f();
    let t = Instant::now();
    (0..RUNS).for_each(|_| f());
    println!("{name}: {:.3} ms", t.elapsed().as_secs_f64() * 1e3 / f64::from(RUNS));
}

fn doc() -> material::Doc {
    let mut d = material::Doc::new();
    material::assign(&mut d, &["body1".into()], Some("m-concrete"));
    d
}

#[test]
#[ignore]
fn costs_per_frame_and_per_step() {
    let d = doc();
    let g = shader_graph::of_doc(Some(&d), "m-concrete").unwrap();
    println!("concrete: {} nodes, document {} bytes", g.nodes.len(), json!(d).to_string().len());
    time("graph read for the editor", || drop(black_box(shader_graph::of_doc(Some(&d), "m-concrete"))));
    time("library read", || drop(black_box(material::library(Some(&d)))));
    let lib = material::library(Some(&d));
    time("finishes of the library", || {
        black_box(lib.iter().filter_map(material::finish_of).count());
    });
    time("document copy", || drop(black_box(d.clone())));
    let mut n = 0.0;
    let mut e = d.clone();
    time("value step on the document", || {
        n += 0.01;
        let edit = Edit::Param { id: "mottle".into(), key: "scale".into(), value: json!(n) };
        shader_graph::apply(&mut e, "m-concrete", &edit).unwrap();
    });
    time("position step on the document", || {
        n += 1.0;
        shader_graph::apply(&mut e, "m-concrete", &Edit::Place(vec![("mottle".into(), (n, 0.0))])).unwrap();
    });
    time("node drag step in the editor", || {
        n += 1.0;
        let mut g = shader_graph::of_doc(Some(&d), "m-concrete").unwrap();
        g.place(&[("mottle".into(), (n, 0.0))]);
        black_box(shader_guide::wire_under(&g, "mottle"));
    });
    time("preview programs of every node", || {
        g.nodes.iter().for_each(|n| {
            black_box(shader_program::preview(&g, &n.id));
        })
    });
    time("revision", || {
        black_box(node_previews::revision(&g));
    });
    time("row layout of every node", || g.nodes.iter().for_each(|n| drop(black_box(layout::rows(n)))));
    let gpu = match GraphPreview::new(None) {
        Ok(g) => g,
        Err(e) => return println!("{e}"),
    };
    let programs: Vec<_> = g.nodes.iter().filter_map(|n| shader_program::preview(&g, &n.id)).collect();
    println!("{} previews", programs.len());
    time("previews of every node on the GPU", || {
        programs.iter().for_each(|p| drop(black_box(gpu.render(p.used(), node_previews::SIDE, 20.0).unwrap())))
    });
}
