use serde_json::json;

use super::*;
use crate::viewport::scene::tests::block;
use crate::viewport::shader_graph::Graph;

const LO: Vec3 = Vec3::ZERO;
const HI: Vec3 = Vec3::new(40.0, 30.0, 10.0);

/// A finish whose surface moves by noise of `strength` mm out, or by the same everywhere without `noise`.
fn finish(strength: f32, noise: bool) -> Finish {
    let from = if noise { json!({"height": "n"}) } else { json!({}) };
    let g = Graph::of_json(&json!({"output": "out", "nodes": [
        {"id": "n", "type": "noise", "params": {"scale": 6.0}},
        {"id": "d", "type": "displacement", "in": from,
         "params": {"strength": strength, "middle": 0.0, "height": 1.0}},
        {"id": "bsdf", "type": "principled", "in": {"displacement": "d"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}},
    ]}))
    .unwrap();
    Finish { graph: super::super::shader_program::report(&g).program, ..Finish::plain(0xffffff) }
}

fn moves(body: Option<Finish>, faces: &[(u32, Finish)], budget: usize) -> Moves {
    Moves { budget, ..Moves::of(body.as_ref(), faces).expect("something moves") }
}

fn made(origin: &Arc<Body>, moves: &Moves) -> Option<Raised> {
    let gpu = GraphHeights::new(None).map_err(|e| eprintln!("no GPU, the displacement is not checked: {e}")).ok()?;
    raise(origin, moves, &gpu, &|| false).unwrap()
}

fn corners(b: &SceneBody) -> impl Iterator<Item = (Vec3, u32)> + '_ {
    b.vertices.iter().map(|v| (Vec3::from(v.position), v.face))
}

#[test]
fn only_a_material_with_a_displacement_moves_a_body() {
    let (plain, bumpy) = (Finish::plain(0x808080), finish(1.0, true));
    assert_eq!(Moves::of(None, &[]), None);
    assert_eq!(Moves::of(Some(&plain), &[(2, plain.clone())]), None);
    let m = Moves::of(Some(&bumpy), &[(2, plain.clone())]).unwrap();
    assert!(m.on(0).is_some() && m.on(2).is_none());
    let m = Moves::of(Some(&plain), &[(2, bumpy)]).unwrap();
    assert!(m.on(0).is_none() && m.on(2).is_some());
}

#[test]
fn a_height_the_same_everywhere_grows_a_box_by_it() {
    let origin = Arc::new(block(LO, HI, "f1"));
    let Some(r) = made(&origin, &moves(Some(finish(1.5, false)), &[], 5_000)) else { return };
    let (lo, hi) = r.body.extent().unwrap();
    assert!((lo - (LO - 1.5)).abs().max_element() < 1e-3, "{lo}");
    assert!((hi - (HI + 1.5)).abs().max_element() < 1e-3, "{hi}");
    assert!(r.body.closed && r.body.segments.is_empty());
    assert_eq!(r.body.source.id, origin.id);
    assert_ne!(r.body.source.etag, origin.etag);
    // The graph reads every corner where the body has it.
    for v in &r.body.vertices {
        assert!((v.lift - 1.5).abs() < 1e-3);
        let own = Vec3::from(v.position) - Vec3::from(v.normal) * v.lift;
        assert!(own.cmpge(LO - 1.51).all() && own.cmple(HI + 1.51).all(), "{own}");
    }
}

#[test]
fn noise_moves_the_faces_that_wear_it_within_the_budget() {
    let origin = Arc::new(block(LO, HI, "f1"));
    let Some(r) = made(&origin, &moves(None, &[(5, finish(2.0, true))], 20_000)) else { return };
    let triangles = r.body.indices.len() / 3;
    assert!((1_000..32_000).contains(&triangles), "{triangles}");
    let top: Vec<f32> = corners(&r.body).filter(|(_, f)| *f == 5).map(|(p, _)| p.z - HI.z).collect();
    let (least, most) = top.iter().fold((f32::MAX, f32::MIN), |(l, m), z| (l.min(*z), m.max(*z)));
    assert!(least > -0.01 && most < 2.01 && most - least > 0.5, "{least} to {most}");
    assert!(corners(&r.body).filter(|(_, f)| *f == 4).all(|(p, _)| p.z == 0.0));
    assert_eq!(r.relief().lifts.len() * 3, r.body.source.positions.len());
    assert_eq!(r.relief().base.tri_count(), 12);
}

#[test]
fn a_stopped_job_gives_nothing() {
    let Ok(gpu) = GraphHeights::new(None) else { return };
    let origin = Arc::new(block(LO, HI, "f1"));
    let r = raise(&origin, &moves(Some(finish(1.0, true)), &[], 5_000), &gpu, &|| true).unwrap();
    assert!(r.is_none());
}

fn scene(bodies: Vec<Arc<Body>>) -> Scene {
    let mut s = Scene::default();
    s.set(&bodies);
    s
}

fn stub(origin: &Arc<Body>, number: u64) -> Arc<Raised> {
    let source = Arc::new(block(LO - 1.0, HI + 1.0, "f1"));
    let body = SceneBody::raised(source, &[], true);
    Arc::new(Raised { origin: origin.clone(), body, lifts: vec![], base: Arc::default(), number })
}

#[test]
fn a_moved_body_shows_until_its_material_or_its_mesh_is_another() {
    let origin = Arc::new(block(LO, HI, "f1"));
    let s = scene(vec![origin.clone()]);
    let worn = [Some(finish(1.0, true))];
    let mut r = Reliefs::default();
    let moves = Moves::of(worn[0].as_ref(), &[]).unwrap();
    r.held.insert(origin.id.clone(), Held { origin: origin.clone(), moves, raised: Some(stub(&origin, 7)) });
    let shown = r.shown(&s, &worn, &[]);
    assert_eq!(shown.of(0, &s.bodies[0]).unwrap().number, 7);
    assert_eq!(shown.aabb(&s), Some((LO - 1.0, HI + 1.0)));
    assert_eq!(r.shown(&s, &[Some(finish(3.0, true))], &[]), shown, "the last mesh stays until the next is made");
    assert_eq!(r.shown(&s, &[Some(Finish::plain(0))], &[]), Shown::default());
    let edited = scene(vec![Arc::new(block(LO, HI * 2.0, "f1"))]);
    assert_eq!(r.shown(&edited, &worn, &[]), Shown::default());
    let mut held = shown.clone();
    held.clear(0);
    assert_ne!(held, shown);
    assert_eq!(held.aabb(&s), Some((LO, HI)));
}

#[test]
fn a_view_that_draws_no_material_asks_for_nothing_and_stops_what_runs() {
    let origin = Arc::new(block(LO, HI, "f1"));
    let s = scene(vec![origin.clone()]);
    let mut r = Reliefs::default();
    let stop = Arc::new(AtomicBool::new(false));
    r.asked.insert(origin.id.clone(), Asked { origin: origin.clone(), stop: stop.clone() });
    assert!(!r.step(&s, false, &[Some(finish(1.0, true))], &[], &Default::default()));
    assert!(stop.load(Ordering::Relaxed) && r.asked.is_empty());
    assert!(!r.step(&s, true, &[Some(Finish::plain(0))], &[], &Default::default()));
}

#[test]
fn a_height_that_looks_for_other_bodies_is_made_anew_with_their_grid() {
    let near = json!({"output": "out", "nodes": [
        {"id": "n", "type": "near"},
        {"id": "bsdf", "type": "principled", "in": {"displacement": "n"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}},
    ]});
    let program = super::super::shader_program::report(&Graph::of_json(&near).unwrap()).program;
    let looks = Finish { graph: program, ..Finish::plain(0xffffff) };
    let grid = Grid::new(fundacad_tracer::near::NONE.to_vec());
    let of = |f: &Finish, g: Option<&Arc<Grid>>| Moves::of(Some(f), &[]).unwrap().beside(g);
    assert_ne!(of(&looks, None), of(&looks, Some(&grid)));
    let plain = finish(1.0, true);
    assert_eq!(of(&plain, None), of(&plain, Some(&grid)));
}
