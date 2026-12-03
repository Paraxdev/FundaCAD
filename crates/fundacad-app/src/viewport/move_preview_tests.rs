use glam::{DMat3, DVec3, Vec3};
use serde_json::{json, Value};

use super::{carry, previews, MovePreview};

/// builder_ops.hxx bo_euler (gp_Intrinsic_XYZ, Rx Ry Rz) then bo_translated, written out by hand.
fn engine_placed(f: &Value, p: DVec3) -> DVec3 {
    let n = |k: &str| f[k].as_f64().unwrap_or(0.0);
    let r = DMat3::from_rotation_x(n("rx").to_radians())
        * DMat3::from_rotation_y(n("ry").to_radians())
        * DMat3::from_rotation_z(n("rz").to_radians());
    r * p + DVec3::new(n("dx"), n("dy"), n("dz"))
}

fn mv(d: [f64; 3], r: [f64; 3]) -> Value {
    json!({"id": "move3", "type": "move", "bodies": ["b2", "b7"],
        "dx": d[0], "dy": d[1], "dz": d[2], "rx": r[0], "ry": r[1], "rz": r[2]})
}

#[test]
fn the_carried_mesh_lands_where_the_engine_puts_the_written_move() {
    let source = [DVec3::new(12.5, -3.25, 7.0), DVec3::new(-40.0, 18.0, 2.5), DVec3::new(0.75, 66.0, -9.5)];
    let built = mv([4.0, -2.5, 1.25], [10.0, -25.0, 40.0]);
    for now in [built.clone(), mv([37.5, -2.5, 1.25], [10.0, -25.0, 40.0]), mv([-8.0, 14.0, 3.0], [-35.0, 60.0, 15.0])]
    {
        let m = carry(&built, &now);
        let shown: Vec<Vec3> = source.iter().map(|p| m.transform_point3(engine_placed(&built, *p).as_vec3())).collect();
        let rebuilt: Vec<Vec3> = source.iter().map(|p| engine_placed(&now, *p).as_vec3()).collect();
        for (a, b) in shown.iter().zip(&rebuilt) {
            assert!(a.distance(*b) < 1e-3, "{a} vs {b}");
        }
    }
}

#[test]
fn only_a_move_naming_its_bodies_previews() {
    assert!(previews(&mv([1.5, 0.0, 0.0], [0.0; 3])));
    let mut copy = mv([1.5, 0.0, 0.0], [0.0; 3]);
    copy["type"] = json!("duplicate");
    assert!(!previews(&copy));
    let mut active = mv([1.5, 0.0, 0.0], [0.0; 3]);
    active["bodies"] = json!([]);
    assert!(!previews(&active));
    active.as_object_mut().unwrap().remove("bodies");
    assert!(!previews(&active));
}

#[test]
fn a_preview_holds_from_the_drag_until_the_mesh_of_its_write_shows() {
    let start = mv([2.0, -1.0, 0.5], [0.0, 0.0, 15.0]);
    let ticks: Vec<Value> = (1..=5).map(|i| mv([2.0 + 7.5 * i as f64, -1.0, 0.5], [0.0, 0.0, 15.0])).collect();
    let mut p = None;
    for t in &ticks {
        p = Some(MovePreview::step(p, &start, t));
    }
    let p = p.unwrap();
    assert_eq!(
        p,
        MovePreview {
            feature: "move3".into(),
            bodies: vec!["b2".into(), "b7".into()],
            built: start.clone(),
            now: ticks[4].clone(),
            sent: vec![],
            dragging: true,
            ticks: 5,
        }
    );
    let p = p.released(Some(41)).unwrap();
    assert_eq!((p.dragging, p.sent.clone()), (false, vec![(41, ticks[4].clone())]));
    assert_eq!(p.clone().shown(40).as_ref(), Some(&p));
    assert_eq!(p.shown(41), None);
}

#[test]
fn a_second_drag_before_the_first_write_shows_counts_from_the_meshes_on_screen() {
    let start = mv([0.0; 3], [0.0; 3]);
    let first = mv([25.0, 0.0, 0.0], [0.0; 3]);
    let p = MovePreview::step(None, &start, &first).released(Some(7)).unwrap();
    let second = mv([25.0, 30.0, 0.0], [0.0; 3]);
    let p = MovePreview::step(Some(p), &first, &second);
    assert_eq!(p.built, start);
    let p = p.shown(7).unwrap();
    assert_eq!((p.built.clone(), p.sent.clone(), p.ticks), (first.clone(), vec![], 2));
    let p = p.released(Some(9)).unwrap().shown(8).unwrap();
    assert_eq!(p.shown(12), None);
    assert_eq!(MovePreview::step(None, &start, &first).released(None), None);
}

#[test]
fn a_preview_of_another_feature_starts_over() {
    let a = MovePreview::step(None, &mv([0.0; 3], [0.0; 3]), &mv([5.0, 0.0, 0.0], [0.0; 3])).released(Some(3));
    let mut other = mv([0.0, 9.0, 0.0], [0.0; 3]);
    other["id"] = json!("move4");
    let p = MovePreview::step(a, &mv([0.0; 3], [0.0; 3]), &other);
    assert_eq!((p.feature.as_str(), p.sent.len(), p.ticks), ("move4", 0, 1));
}

#[test]
fn a_failed_release_build_drops_the_preview_so_the_meshes_show_what_they_hold() {
    let start = mv([0.0; 3], [0.0; 3]);
    let p = MovePreview::step(None, &start, &mv([20.0, 0.0, 0.0], [0.0; 3])).released(Some(4)).unwrap();
    assert!(p.clone().failed(3).is_some());
    assert!(p.clone().failed(4).is_none());
    let dragging = MovePreview::step(Some(p), &start, &mv([30.0, 0.0, 0.0], [0.0; 3]));
    assert!(dragging.failed(4).is_some());
}
