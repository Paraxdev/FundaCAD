use std::time::{Duration, Instant};

use serde_json::json;

use super::*;
use crate::viewport::scene::tests::block;
use crate::viewport::shader_graph::Graph;
use crate::viewport::shader_program::report;

/// A finish that looks `reach` mm around it, for its color or for how far its surface moves.
fn looking(reach: f32, moves: bool) -> Finish {
    let input = if moves { "displacement" } else { "roughness" };
    let g = Graph::of_json(&json!({"output": "out", "nodes": [
        {"id": "n", "type": "near", "params": {"reach": reach}},
        {"id": "bsdf", "type": "principled", "in": {input: "n"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}},
    ]}))
    .unwrap();
    Finish { graph: report(&g).program, ..Finish::plain(0xffffff) }
}

fn body(id: &str, lo: Vec3, hi: Vec3) -> Arc<Body> {
    Arc::new(Body { id: id.into(), ..block(lo, hi, "f1") })
}

/// A plate, a pin 0.5 mm above it and a block 30 mm beside it.
fn bodies() -> Vec<Arc<Body>> {
    vec![
        body("plate", Vec3::ZERO, Vec3::new(40.0, 30.0, 4.0)),
        body("pin", Vec3::new(18.0, 13.0, 4.5), Vec3::new(22.0, 17.0, 30.0)),
        body("block", Vec3::new(70.0, 0.0, 0.0), Vec3::new(80.0, 30.0, 30.0)),
    ]
}

fn scene(bodies: &[Arc<Body>]) -> Scene {
    let mut s = Scene::default();
    s.set(bodies);
    s
}

fn done(n: &mut Nears, s: &Scene, worn: &[Option<Finish>]) -> Shown {
    let began = Instant::now();
    while n.step(s, true, worn, &[]) {
        assert!(began.elapsed() < Duration::from_secs(60), "the grid never came");
        std::thread::sleep(Duration::from_millis(5));
    }
    n.shown(s)
}

fn asks(s: &Scene, finishes: &[Option<Finish>], faces: &[Vec<(u32, Finish)>]) -> Vec<Arc<Wanted>> {
    let (looking, most) = super::looking(s, finishes, faces);
    wanted(s, &looking, most)
}

#[test]
fn a_body_looks_as_far_as_its_materials_do() {
    let s = scene(&bodies());
    assert!(asks(&s, &[Some(Finish::plain(0)), None, None], &[]).is_empty());
    let ids = |w: &Wanted| w.others.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
    let w = asks(&s, &[Some(looking(5.0, false)), None, None], &[]);
    assert_eq!((w.len(), &*w[0].own.id, w[0].reach, ids(&w[0])), (1, "plate", 5.0, vec!["pin".to_string()]));
    // A face of its own and a height count as well, the farthest one is what the grid holds.
    let faces = [vec![(3, looking(45.0, true))]];
    let w = asks(&s, &[Some(looking(5.0, false)), None, None], &faces);
    assert_eq!((w[0].reach, ids(&w[0])), (45.0, vec!["pin".to_string(), "block".to_string()]));
    assert_eq!(w[0].most, PER_BODY.min(IN_ALL / 2));
}

#[test]
fn a_grid_follows_the_bodies_and_the_material() {
    let all = bodies();
    let s = scene(&all);
    let worn = [Some(looking(5.0, false)), None, Some(looking(5.0, false))];
    let mut n = Nears::default();
    let first = done(&mut n, &s, &worn);
    let grid = first.get(0).expect("the pin is near the plate").clone();
    assert!(grid.rows.len() > near::NONE.len());
    assert!(first.get(1).is_none() && first.get(2).is_none(), "one does not ask and one stands alone");
    assert_eq!(done(&mut n, &s, &worn), first, "nothing changed, so nothing is worked out again");
    let away = [all[0].clone(), body("pin", Vec3::new(18.0, 13.0, 6.0), Vec3::new(22.0, 17.0, 30.0)), all[2].clone()];
    let moved = scene(&away);
    n.step(&moved, true, &worn, &[]);
    assert!(n.shown(&moved).get(0).is_some(), "the last grid stays until the next is made");
    assert_ne!(done(&mut n, &moved, &worn), first);
    let gone = scene(&all[..1]);
    assert_eq!(done(&mut n, &gone, &worn).get(0), None);
    done(&mut n, &gone, &[None]);
    assert!(n.held.is_empty());
}

#[test]
fn a_view_that_draws_no_material_stops_what_runs() {
    let s = scene(&bodies());
    let mut n = Nears::default();
    let stop = Arc::new(AtomicBool::new(false));
    n.asked.insert("plate".into(), Asked(stop.clone()));
    assert!(!n.step(&s, false, &[Some(looking(5.0, false))], &[]));
    assert!(stop.load(Ordering::Relaxed) && n.asked.is_empty());
}

#[test]
fn a_surface_is_kept_while_its_body_is_there() {
    let mut kept = Surfaces::default();
    let all = bodies();
    let first = kept.of(&all[0]).unwrap();
    assert!(Arc::ptr_eq(&first, &kept.of(&all[0]).unwrap()));
    kept.of(&all[1]);
    drop(all);
    kept.of(&bodies()[2]);
    assert_eq!(kept.0.len(), 1);
}
