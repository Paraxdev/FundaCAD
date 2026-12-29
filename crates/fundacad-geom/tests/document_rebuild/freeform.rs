//! Freeform bodies built from their cage.

use fundacad_core::schema::{CadDocument, Freeform};
use fundacad_freeform::{cuboid, cylinder, plane, sphere, torus, Cage, Mirror};
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, Kind};
use serde_json::{json, Value};

use fundacad_isolated_test::isolated_test as test;

fn rebuild(features: Vec<Value>) -> Rebuild {
    let doc = json!({"parameters":{}, "features":features});
    let typed: CadDocument = serde_json::from_value(doc.clone()).unwrap();
    builder::rebuild(&typed, &doc, &NoWatch).expect("not cancelled")
}

fn freeform(cage: &Cage, more: Value) -> Value {
    let mut f: Freeform = serde_json::from_value(json!({"id":"ff1","points":[],"faces":[]})).unwrap();
    f.set_cage(cage);
    let mut out = serde_json::to_value(f).unwrap();
    out["type"] = json!("freeform");
    out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    out
}

fn clean(r: &Rebuild) {
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    assert!(
        !r.diagnostics.iter().any(|d| d["code"] == "notSolid" || d["code"] == "freeformCoarse"),
        "{:?}",
        r.diagnostics
    );
}

fn refused(r: &Rebuild, text: &str) {
    assert!(
        r.errors.iter().any(|e| e.message.contains(text)),
        "{:?}",
        r.errors.iter().map(|e| &e.message).collect::<Vec<_>>()
    );
}

fn solid(r: &Rebuild, i: usize) -> f64 {
    let s = &r.bodies[i].shape;
    assert_eq!(kernel::count(s, Kind::Solid), 1);
    assert_eq!(kernel::open_edge_count(s), 0);
    assert_eq!(kernel::inward_solids(s), 0);
    assert!(s.is_valid().unwrap());
    kernel::volume_precise(s)
}

/// What the same smooth surface encloses as fine triangles.
fn skin_volume(cage: &Cage) -> f64 {
    let smooth = fundacad_freeform::Smooth::new(cage, 5).unwrap();
    let skin = smooth.skin(&smooth.shape(&cage.points));
    let six: f64 = skin
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| skin.positions[i as usize]);
            a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum();
    six / 6.0
}

#[test]
fn every_closed_cage_builds_one_sound_solid() {
    let mut sharp = cuboid([30.0, 20.0, 10.0], [2, 2, 1]);
    let top: Vec<[u32; 2]> =
        sharp.edges().into_iter().filter(|e| e.iter().all(|&v| sharp.points[v as usize][2] > 4.9)).collect();
    sharp.set_creases(&top, true, &Mirror::NONE).unwrap();
    for (name, cage) in [
        ("box", cuboid([40.0, 40.0, 40.0], [2, 2, 2])),
        ("creased", sharp),
        ("sphere", sphere(20.0, 2)),
        ("cylinder", cylinder(10.0, 30.0, 8, 2)),
        ("ring", torus(30.0, 8.0, 12, 6)),
    ] {
        let start = std::time::Instant::now();
        let r = rebuild(vec![freeform(&cage, json!({}))]);
        let took = start.elapsed();
        clean(&r);
        assert_eq!(r.bodies.len(), 1, "{name}");
        let (got, want) = (solid(&r, 0), skin_volume(&cage));
        println!(
            "{name}: {} faces, {got:.2} against {want:.2}, {took:?}",
            kernel::count(&r.bodies[0].shape, Kind::Face)
        );
        assert!((got - want).abs() < want * 4e-3, "{name}: {got} against {want}");
    }
}

#[test]
fn the_origin_moves_it_and_a_large_cage_still_builds() {
    let cage = cuboid([40.0, 40.0, 40.0], [12, 12, 12]);
    let start = std::time::Instant::now();
    let r = rebuild(vec![freeform(&cage, json!({"origin":[100, 0, 0]}))]);
    println!("{} cage faces in {:?}", cage.faces.len(), start.elapsed());
    clean(&r);
    solid(&r, 0);
    let b = kernel::bbox(&r.bodies[0].shape).unwrap();
    assert!((b[0] - 80.0).abs() < 0.5 && (b[3] - 120.0).abs() < 0.5, "{b:?}");
}

#[test]
fn open_cages_stay_a_skin() {
    let sheet = plane([40.0, 20.0], [3, 2]);
    let r = rebuild(vec![freeform(&sheet, json!({}))]);
    clean(&r);
    assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Solid), 0);
    assert!(kernel::count(&r.bodies[0].shape, Kind::Face) >= 6);
    assert!((r.bodies[0].shape.surface_area() - 800.0).abs() < 40.0);
    let ball = sphere(10.0, 1);
    let r = rebuild(vec![freeform(&ball, json!({"result":"surface"}))]);
    clean(&r);
    assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Solid), 0);
    let r = rebuild(vec![freeform(&sheet, json!({"operation":"join"}))]);
    refused(&r, "open surface");
}

#[test]
fn it_joins_and_cuts_like_any_solid() {
    let block = json!({"id":"b1","type":"box","length":40,"width":40,"height":20});
    let ball = sphere(8.0, 1);
    let up = |op: &str| rebuild(vec![block.clone(), freeform(&ball, json!({"origin":[0,0,10],"operation":op}))]);
    let (join, cut) = (up("join"), up("cut"));
    clean(&join);
    clean(&cut);
    let (more, less) = (solid(&join, 0) - 32000.0, 32000.0 - solid(&cut, 0));
    let half = skin_volume(&ball) / 2.0;
    assert!((more - half).abs() < half * 0.02 && (less - half).abs() < half * 0.02, "{more} {less} {half}");
}

#[test]
fn pieces_apart_make_one_body_and_an_inner_one_a_hollow() {
    let mut cage = sphere(20.0, 1);
    let mut inner = sphere(10.0, 1);
    inner.flip();
    let n = cage.points.len() as u32;
    cage.points.extend(inner.points.iter());
    cage.faces.extend(inner.faces.iter().map(|f| f.iter().map(|v| v + n).collect::<Vec<_>>()));
    let r = rebuild(vec![freeform(&cage, json!({}))]);
    clean(&r);
    let want = skin_volume(&cage);
    let got = solid(&r, 0);
    assert!((got - want).abs() < want * 0.01, "{got} against {want}");
}

#[test]
fn a_body_of_many_meters_is_as_close_as_its_size_asks() {
    let ball = sphere(20_000.0, 1);
    let r = rebuild(vec![freeform(&ball, json!({}))]);
    clean(&r);
    let want = skin_volume(&ball);
    assert!((solid(&r, 0) - want).abs() < want * 0.02);
}

#[test]
fn faces_of_many_sides_count_toward_the_limit() {
    let mut cage = sphere(20.0, 1);
    cage.faces = vec![(0..8).cycle().take(17_000).collect()];
    refused(&rebuild(vec![freeform(&cage, json!({}))]), "too many");
}

#[test]
fn a_cage_that_cannot_be_built_says_why() {
    let mut cage = cuboid([10.0; 3], [1; 3]);
    cage.faces[0][0] = 99;
    refused(&rebuild(vec![freeform(&cage, json!({}))]), "Freeform: ");
    refused(&rebuild(vec![freeform(&Cage::default(), json!({}))]), "Freeform: ");
}
