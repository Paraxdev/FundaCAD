use super::*;

fn doc(v: Value) -> Doc {
    v.as_object().unwrap().clone()
}

fn view(id: &str) -> Saved {
    Saved {
        id: id.into(),
        name: "Front".into(),
        camera: Camera { target: Vec3::new(1.5, -2.25, 30.), yaw: 0.7, pitch: 0.3, distance: 240. },
        fov: 35.,
        projection: Projection::Persp,
        picture: Some((1080, 1350)),
    }
}

#[test]
fn a_saved_view_reads_back_and_keeps_what_a_newer_version_wrote() {
    let odd = json!({ "id": "path-1", "kind": "path", "keys": [1, 2] });
    let mut d = doc(json!({ "renderCameras": [odd, { "id": "camera-1", "future": 7, "picture": [64, 64] }] }));
    let mut v = view("camera-1");
    put(&mut d, &v);
    assert_eq!(saved(Some(&d)), [v.clone()]);
    v.picture = None;
    put(&mut d, &v);
    assert_eq!(saved(Some(&d)), [v.clone()]);
    assert_eq!((&d[KEY][0], &d[KEY][1]["future"]), (&odd, &json!(7)));
    doc_list::rename(&mut d, KEY, "camera-1", "Back");
    assert_eq!(saved(Some(&d))[0].name, "Back");
    assert_eq!(doc_list::fresh_number(Some(&d), KEY, ID), 2);
    doc_list::remove(&mut d, KEY, "camera-1");
    assert_eq!(d[KEY], json!([odd]));
    doc_list::remove(&mut d, KEY, "path-1");
    assert!(d.is_empty());
}

#[test]
fn a_damaged_view_is_left_out() {
    let mut entry = view("a").to_json();
    for (key, bad) in [("distance", json!(0)), ("yaw", json!("x")), ("target", json!([1, 2])), ("id", json!(4))] {
        let good = entry[key].take();
        entry[key] = bad;
        assert!(Saved::from_json(&entry).is_none(), "{key}");
        entry[key] = good;
    }
    entry["picture"] = json!([0, 99999]);
    entry["projection"] = json!("fisheye");
    let read = Saved::from_json(&entry).unwrap();
    assert_eq!((read.picture, read.projection), (None, Projection::Auto));
}

#[test]
fn a_view_is_the_one_shown_until_it_is_turned_moved_or_seen_through_another_lens() {
    let v = view("a");
    let now = v.camera.clone();
    let same = |c: &Camera| v.shows(c, 35., Projection::Persp);
    assert!(same(&Camera { yaw: now.yaw + TAU, ..now.clone() }));
    // The depth of the target along the view axis is not a different picture.
    let slid = Camera { distance: 200., target: now.eye() - (now.eye() - now.target) * (200. / 240.), ..now.clone() };
    assert!(same(&slid));
    assert!(!same(&Camera { yaw: now.yaw + 0.05, ..now.clone() }));
    assert!(!same(&Camera { target: now.target + Vec3::X * 3., ..now.clone() }));
    assert!(!v.shows(&now, 40., Projection::Persp));
    assert!(!v.shows(&now, 35., Projection::Ortho));
    let flat = Saved { projection: Projection::Ortho, ..v.clone() };
    assert!(!flat.shows(&slid, 35., Projection::Ortho));
    let axis = (now.eye() - now.target).normalize();
    assert!(flat.shows(&Camera { target: now.target + axis * 50., ..now }, 35., Projection::Ortho));
}
