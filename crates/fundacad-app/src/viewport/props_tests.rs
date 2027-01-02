use std::collections::HashMap;

use serde_json::json;

use super::*;
use crate::viewport::camera::Camera;

fn prop(kind: Kind) -> Prop {
    Prop {
        id: "prop-1".into(),
        name: "Table".into(),
        kind,
        position: DVec3::new(3.0, -7.5, 11.0),
        turn: DVec3::ZERO,
        size: DVec3::new(40.0, 25.0, 12.0),
        visible: true,
    }
}

fn doc(v: Value) -> Doc {
    v.as_object().unwrap().clone()
}

/// Six times the volume and whether every edge is walked once in each direction.
fn solid(b: &Body) -> (f64, bool) {
    let at = |i: u32| DVec3::from_array([0, 1, 2].map(|k| f64::from(b.positions[i as usize * 3 + k])));
    let key = |p: DVec3| (p * 1e3).round().to_array().map(|v| v as i64);
    let (mut six, mut edges) = (0.0, HashMap::<_, i32>::new());
    for t in b.indices.chunks(3) {
        let [p, q, r] = [at(t[0]), at(t[1]), at(t[2])];
        six += p.dot(q.cross(r));
        for (a, b) in [(p, q), (q, r), (r, p)] {
            let (a, b) = (key(a), key(b));
            *edges.entry(if a < b { (a, b) } else { (b, a) }).or_default() += if a < b { 1 } else { -1 };
        }
    }
    (six / 6.0, edges.values().all(|n| *n == 0))
}

#[test]
fn a_prop_keeps_the_keys_and_the_entries_it_does_not_know() {
    let odd = json!({"id": "x", "kind": "torus", "size": [1, 1, 1], "position": [0, 0, 0]});
    let mut d = doc(json!({KEY: [
        {"id": "prop-1", "kind": "box", "position": [1, 2, 3], "size": [4, 5, 6], "later": {"a": 1}}, odd
    ]}));
    let mut p = find(Some(&d), "prop-1").unwrap();
    assert_eq!((props(Some(&d)).len(), p.visible, p.turn), (1, true, DVec3::ZERO));
    p.visible = false;
    p.turn.z = 30.0;
    put(&mut d, &p);
    assert_eq!(d[KEY][0]["later"], json!({"a": 1}));
    assert_eq!(d[KEY][1], odd);
    assert_eq!(find(Some(&d), "prop-1"), Some(p));
    set_visible(&mut d, "prop-1", true);
    assert_eq!(d[KEY][0].get("visible"), None);
    for bad in [json!({"size": [0, 5, 6]}), json!({"position": [1, null, 3]}), json!({"kind": 4})] {
        let mut v = d[KEY][0].clone();
        v.as_object_mut().unwrap().extend(doc(bad));
        assert!(Prop::from_json(&v).is_none(), "{v}");
    }
}

#[test]
fn a_removed_prop_takes_its_material_along_and_leaves_the_bodies_theirs() {
    let mut d = doc(json!({"features": [], KEY: [
        {"id": "prop-1", "kind": "box", "position": [1, 2, 3], "size": [4, 5, 6]}
    ]}));
    let bare = doc(json!({"features": []}));
    let mut plain = d.clone();
    remove(&mut plain, "prop-1");
    assert_eq!(plain, bare, "a document without props is as it was");
    let id = material::id_of(&material::library(None)[0]).unwrap().to_string();
    let mut alone = d.clone();
    material::assign(&mut alone, &["prop-1".into()], Some(&id));
    assert_eq!(material::body_material(&alone, "prop-1"), Some(id.clone()));
    remove(&mut alone, "prop-1");
    assert!(!alone.contains_key(material::ASSIGN_KEY));
    material::assign(&mut d, &["prop-1".into(), "body1".into()], Some(&id));
    remove(&mut d, "prop-1");
    assert_eq!(d[material::ASSIGN_KEY], json!({"body1": id}));
}

#[test]
fn every_kind_is_closed_faces_out_and_fills_its_box() {
    for (kind, _) in Kind::ALL {
        let p = prop(kind);
        let b = p.body();
        let (volume, closed) = solid(&b);
        assert!(closed, "{kind:?}");
        let whole = p.size.element_product();
        let share = volume / whole;
        let want = match kind {
            Kind::Box => 1.0..=1.0001,
            Kind::Cylinder => 0.77..=0.786,
            Kind::Sphere => 0.51..=0.524,
            Kind::Backdrop => 0.02..=0.4,
        };
        assert!(want.contains(&(share + 1e-5)), "{kind:?} fills {share}");
        let (lo, hi) = SceneBody::new(Arc::new(b)).extent.unwrap();
        let (lo, hi) = (lo.as_dvec3(), hi.as_dvec3());
        assert!(((lo + hi) * 0.5 - p.position).length() < 0.05, "{kind:?}");
        assert!((hi - lo - p.size).length() < 0.1, "{kind:?} {lo} {hi}");
    }
}

#[test]
fn a_turned_prop_is_sized_along_the_axis_the_handle_points_to() {
    let p = prop(Kind::Box);
    let q = p.posed(DVec3::new(1.0, 0.0, -2.0), DQuat::from_rotation_z(FRAC_PI_2), DVec3::ONE);
    assert_eq!((q.position, q.turn, q.size), (DVec3::new(4.0, -7.5, 9.0), DVec3::new(0.0, 0.0, 90.0), p.size));
    let wide = q.posed(DVec3::ZERO, DQuat::IDENTITY, DVec3::new(2.0, 1.0, 1.0));
    assert_eq!(wide.size, DVec3::new(40.0, 50.0, 12.0), "its own Y lies along the world's X");
    let all = q.posed(DVec3::ZERO, DQuat::IDENTITY, DVec3::splat(0.5));
    assert_eq!(all.size, p.size * 0.5);
    let none = q.posed(DVec3::ZERO, DQuat::IDENTITY, DVec3::splat(0.0));
    assert_eq!(none.size, DVec3::splat(SIZE_MIN));
}

#[test]
fn a_new_shelf_and_backdrop_carry_the_model_and_no_shadow_floor_cuts_them() {
    let model = Some((Vec3::new(10.0, -30.0, 4.0), Vec3::new(70.0, 15.0, 44.0)));
    let shown = |presets: &[Preset], yaw: f32| {
        let mut s = Shown::default();
        let made = presets.iter().enumerate().map(|(i, preset)| {
            let (position, turn, size) = placed(*preset, model, yaw, i);
            Prop {
                id: format!("prop-{i}"),
                name: String::new(),
                kind: preset.kind(),
                position,
                turn,
                size,
                visible: true,
            }
        });
        s.set(made.collect());
        s
    };
    for yaw in [0.0, 0.9, -2.4] {
        assert!(shown(&[Preset::Shelf], yaw).carry(model));
        assert!(shown(&[Preset::Backdrop], yaw).carry(model), "{yaw}");
        let cam = Camera { yaw, ..Camera::default() };
        let back = &shown(&[Preset::Backdrop], yaw).list[0].prop;
        let open = back.quat() * -DVec3::Y;
        let toward = (cam.eye() - cam.target).as_dvec3();
        assert!(open.truncate().normalize().dot(toward.truncate().normalize()) > 0.99, "open toward the camera");
    }
    let beside = shown(&[Preset::Box, Preset::Sphere], 0.0);
    assert!(!beside.carry(model));
    let (a, b) = (beside.list[0].body.extent.unwrap(), beside.list[1].body.extent.unwrap());
    assert!(a.0.x > model.unwrap().1.x && b.0.x > a.1.x, "side by side, off the model");
    let wide = shown(&[Preset::Backdrop], 0.0).around(model).unwrap();
    assert!((wide.1 - wide.0).length() < 4.0 * 85.0, "a wide backdrop does not coarsen the shadows");
    assert_eq!(Shown::default().around(model), model);
}

#[test]
fn a_change_of_one_prop_keeps_the_meshes_of_the_others() {
    let (a, mut b) = (prop(Kind::Box), Prop { id: "prop-2".into(), ..prop(Kind::Sphere) });
    let mut s = Shown::default();
    assert!(s.set(vec![a.clone(), b.clone()]));
    let before = s.clone();
    assert!(!s.set(vec![a.clone(), b.clone()]) && s == before);
    b.position.x += 1.0;
    assert!(s.set(vec![a, b]) && s != before);
    assert!(Arc::ptr_eq(&s.list[0], &before.list[0]) && !Arc::ptr_eq(&s.list[1], &before.list[1]));
    assert!(s.set(vec![]) && s == Shown::default(), "none is the plain view again");
}

#[test]
fn a_prop_that_is_moved_turned_or_sized_is_another_mesh_to_the_tracer() {
    let key = |p: &Prop| crate::viewport::trace::feed::mesh_key(&p.body(), &[]);
    let p = prop(Kind::Cylinder);
    for (shift, turn, factor) in [
        (DVec3::X, DQuat::IDENTITY, DVec3::ONE),
        (DVec3::ZERO, DQuat::from_rotation_x(0.5), DVec3::ONE),
        (DVec3::ZERO, DQuat::IDENTITY, DVec3::new(1.0, 1.0, 2.0)),
    ] {
        let posed = p.posed(shift, turn, factor);
        assert_ne!(key(&posed), key(&p), "{posed:?}");
    }
    assert_ne!(key(&Prop { kind: Kind::Box, ..p.clone() }), key(&p));
    assert_eq!(key(&Prop { name: "Desk".into(), ..p.clone() }), key(&p), "a name is no reason to build it again");
}
