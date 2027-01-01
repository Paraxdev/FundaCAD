//! Freeform bodies built from their cage.

use std::f64::consts::{PI, TAU};

use fundacad_core::schema::{CadDocument, Freeform};
use fundacad_freeform::profile::{extrude, lathe, trace, walk, P2};
use fundacad_freeform::{cuboid, cylinder, plane, sphere, torus, tube, Cage, Mirror};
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

/// Straight sided outlines hold exactly what was drawn, so the volumes are known, and so are the flat sides.
#[test]
fn a_cage_made_from_an_outline_or_a_path_builds_one_sound_solid() {
    let round = |x: f64, y: f64, r: f64| -> Vec<P2> {
        (0..=64).map(|i| i as f64 / 64.0 * TAU).map(|a| [x + r * a.cos(), y + r * a.sin()]).collect()
    };
    let rect = |x: f64, y: f64, w: f64, h: f64| -> Vec<P2> { vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]] };
    let ell = vec![[0.0, 0.0], [40.0, 0.0], [40.0, 10.0], [10.0, 10.0], [10.0, 30.0], [0.0, 30.0]];
    let on_axis = |a: P2, b: P2| a[0] == 0.0 && b[0] == 0.0;
    let loops = |all: &[Vec<P2>], n| all.iter().map(|o| trace(o, n, &on_axis).unwrap()).collect::<Vec<_>>();
    let holes = [rect(-20.0, -20.0, 40.0, 40.0), round(0.0, 0.0, 5.0), rect(10.0, 10.0, 4.0, 4.0)];
    let bent: Vec<_> =
        walk(&[[0.0, 0.0], [50.0, 0.0], [50.0, 30.0]], 6, false).iter().map(|p| [p[0], p[1], 0.0]).collect();
    let cases = [
        ("ell", extrude(&loops(&[ell], 6), 12.0, 2), 7200.0, 1e-3, 8),
        ("plate", extrude(&loops(&holes, 12), -5.0, 1), (1584.0 - PI * 25.0) * 5.0, 0.01, 10),
        ("washer", extrude(&loops(&[round(0.0, 0.0, 10.0), round(0.0, 0.0, 4.0)], 8), 6.0, 1), PI * 504.0, 0.01, 2),
        ("rod", lathe(&loops(&[rect(0.0, 0.0, 10.0, 20.0)], 6), TAU, 8), PI * 2000.0, 0.01, 2),
        ("quarter", lathe(&loops(&[rect(0.0, 0.0, 10.0, 20.0)], 6), PI / 2.0, 3), PI * 500.0, 0.01, 4),
        ("tire", lathe(&loops(&[round(20.0, 0.0, 4.0), round(20.0, 0.0, 2.0)], 8), TAU, 10), PI * PI * 480.0, 0.02, 0),
        ("pipe", Some(tube(&bent, 2.0, 8, true)), PI * 320.0, 0.06, 2),
    ];
    for (name, cage, drawn, part, flat) in cases {
        let cage = cage.unwrap();
        let r = rebuild(vec![freeform(&cage, json!({}))]);
        clean(&r);
        assert_eq!(r.bodies.len(), 1, "{name}");
        let (got, want) = (solid(&r, 0), skin_volume(&cage));
        println!("{name}: {got:.2} built, {want:.2} shown, {drawn:.2} drawn");
        assert!((got - want).abs() < want * 4e-3, "{name}: {got} against {want}");
        assert!((got - drawn).abs() < drawn * part, "{name}: {got} against {drawn} drawn");
        let faces = kernel::subshapes(&r.bodies[0].shape, Kind::Face);
        let planes = faces.iter().filter(|f| kernel::face_is_planar(f)).count();
        assert_eq!(planes, flat, "{name}: each flat side is one face, of {}", faces.len());
    }
}

/// Round points in a step that stands at an angle are off their plane by as much as they are rounded.
#[test]
fn flat_sides_at_an_angle_are_one_face_each() {
    let hexagon: Vec<P2> =
        (0..6).map(|i| i as f64 / 6.0 * TAU + 0.2).map(|a| [30.0 * a.cos(), 30.0 * a.sin()]).collect();
    let mut cage = extrude(&[trace(&hexagon, 12, &|_, _| false).unwrap()], 15.0, 2).unwrap();
    let drawn = 1.5 * 3f64.sqrt() * 900.0 * 15.0;
    for turn in [0.0f64, 0.37] {
        let ((s, c), (t, d)) = (turn.sin_cos(), (turn * 2.3).sin_cos());
        cage.map_points(|[x, y, z]| {
            let (y, z) = (y * c - z * s, y * s + z * c);
            [x * d - z * t + 40.0, y, x * t + z * d]
        });
        let r = rebuild(vec![freeform(&cage, json!({}))]);
        clean(&r);
        assert!((solid(&r, 0) - drawn).abs() < drawn * 1e-4, "{turn}: {} against {drawn}", solid(&r, 0));
        assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Face), 8, "{turn}");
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
    assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Face), 1);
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

/// Sheets far wider than thick, bent like leaves, `n` of them side by side and `step` apart.
fn leaves(n: usize, step: f64) -> Cage {
    let mut leaf = cuboid([40.0, 25.0, 1.0], [1, 1, 1]);
    leaf.map_points(|[x, y, z]| [x + y * 0.3, y * (1.0 - x * 0.012), z + x * y * 0.02 + x * 0.2]);
    let mut all = Cage::default();
    for i in 0..n {
        let from = all.points.len() as u32;
        let (col, row) = ((i % 8) as f64, (i / 8) as f64);
        all.points.extend(leaf.points.iter().map(|p| [p[0], p[1] + row * 60.0, p[2] + col * step]));
        all.faces.extend(leaf.faces.iter().map(|f| f.iter().map(|v| v + from).collect::<Vec<_>>()));
    }
    all
}

/// Every boolean copies and checks the whole body so far, a plant of 60 leaves waited for that 59 times.
#[test]
fn pieces_that_do_not_meet_need_no_boolean() {
    std::env::set_var("FUNDACAD_BENCH_PHASES", "1");
    let booleans = || {
        let r = fundacad_geom::bench::report();
        fundacad_geom::bench::reset();
        r.get("bool_build").map_or(0, |v| v[1].as_u64().unwrap())
    };
    let one = {
        let r = rebuild(vec![freeform(&leaves(1, 0.0), json!({}))]);
        clean(&r);
        solid(&r, 0)
    };
    booleans();
    let r = rebuild(vec![freeform(&leaves(60, 30.0), json!({}))]);
    clean(&r);
    assert_eq!((r.bodies.len(), booleans()), (1, 0));
    let s = &r.bodies[0].shape;
    assert_eq!(kernel::count(s, Kind::Solid), 60);
    assert!(s.is_valid().unwrap() && kernel::inward_solids(s) == 0);
    let all = kernel::volume_precise(s);
    assert!((all - 60.0 * one).abs() < all * 1e-6, "{all} is 60 times {one}");
}

#[test]
fn pieces_that_meet_become_one_and_one_inside_another_adds_nothing() {
    let ball = |r: f64, x: f64, into: &mut Cage| {
        let mut one = sphere(r, 1);
        one.map_points(|[a, b, c]| [a + x, b, c]);
        let from = into.points.len() as u32;
        into.points.extend(one.points.iter());
        into.faces.extend(one.faces.iter().map(|f| f.iter().map(|v| v + from).collect::<Vec<_>>()));
    };
    let mut cage = Cage::default();
    ball(10.0, 0.0, &mut cage);
    let big = skin_volume(&cage);
    ball(4.0, 0.0, &mut cage);
    let r = rebuild(vec![freeform(&cage, json!({}))]);
    clean(&r);
    let got = solid(&r, 0);
    assert!((got - big).abs() < big * 0.01, "{got} against {big}");

    ball(6.0, 8.0, &mut cage);
    let r = rebuild(vec![freeform(&cage, json!({}))]);
    clean(&r);
    let more = solid(&r, 0);
    assert!(more > got * 1.02 && more < got * 1.2, "{more} against {got}");

    ball(5.0, 60.0, &mut cage);
    let r = rebuild(vec![freeform(&cage, json!({}))]);
    clean(&r);
    assert_eq!((r.bodies.len(), kernel::count(&r.bodies[0].shape, Kind::Solid)), (1, 2));
}

/// The rim of a leaf bends far tighter than its face, which was cut into some 20 000 triangles for it.
#[test]
fn a_thin_bent_piece_is_not_shown_in_slivers() {
    use fundacad_geom::mesh::{body_payload, profile::viewport_profile};
    let r = rebuild(vec![freeform(&leaves(1, 0.0), json!({}))]);
    clean(&r);
    let shape = &r.bodies[0].shape;
    let view = body_payload(shape, "b", "b", 0.1, viewport_profile(1));
    let triangles = view.indices.len() / 3;
    assert!((500..20_000).contains(&triangles), "{triangles}");
    let corner = |i: u32| std::array::from_fn::<f64, 3, _>(|k| view.positions[i as usize * 3 + k] as f64);
    let six: f64 = view
        .indices
        .chunks_exact(3)
        .map(|t| {
            let [a, b, c] = [corner(t[0]), corner(t[1]), corner(t[2])];
            a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum();
    let (shown, held) = (six / 6.0, solid(&r, 0));
    assert!((shown - held).abs() < held * 0.02, "shown {shown}, holds {held}");
}
