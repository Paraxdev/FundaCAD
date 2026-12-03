use serde_json::{json, Value};

use super::{
    enter_on, enter_step, face_mark, face_of, hover_lit, plane_exists, plane_label, plane_name, plane_set, plane_value,
    preview, prune_datums, ready, with_origin_planes, Lit, MirrorView, Step,
};
use crate::tools::run::Run;
use crate::tools::{Doc, MIRROR_BODIES, PLANE_PICK};

fn doc(features: Value) -> Doc {
    json!({"features": features}).as_object().cloned().unwrap()
}

#[test]
fn enter_moves_to_the_empty_list_then_applies() {
    assert_eq!(enter_step(0, false), Step::Objects);
    assert_eq!(enter_step(0, true), Step::Objects);
    assert_eq!(enter_step(2, false), Step::Plane);
    assert_eq!(enter_step(1, true), Step::Apply);
}

#[test]
fn the_starters_xy_is_no_plane_until_one_is_picked() {
    let bare = json!({"type": "mirror", "plane": "XY"});
    assert!(!plane_set(&bare, &[], true));
    assert!(!plane_set(&bare, &["bodies"], true));
    assert!(plane_set(&bare, &["plane"], true));
    assert!(plane_set(&json!({"type": "mirror", "plane": {"name": "YZ"}}), &[], true));
    assert!(plane_set(&json!({"type": "mirror", "plane": "f4"}), &[], true));
    assert_eq!(plane_name(&json!({"plane": {"name": "f4"}})), Some("f4"));
    assert_eq!(plane_name(&json!({})), None);
}

#[test]
fn a_plane_button_names_its_plane_once_bodies_are_listed() {
    assert_eq!(plane_value(&json!({"type": "mirror"}), "XZ"), json!("XZ"));
    assert_eq!(plane_value(&json!({"type": "mirror", "bodies": []}), "XZ"), json!("XZ"));
    assert_eq!(plane_value(&json!({"type": "mirror", "bodies": ["f1"]}), "XZ"), json!({"name": "XZ"}));
}

#[test]
fn a_plane_reads_as_fundacad_1_labels_it() {
    let d = doc(json!([
        {"id": "f1", "type": "box"},
        {"id": "f2", "type": "datumPlane", "name": "Mirror plane", "face": {"kind": "face"}, "offset": 0},
    ]));
    assert_eq!(plane_label(&d, "YZ"), "YZ plane");
    assert_eq!(plane_label(&d, "f2"), "Flat face");
    assert_eq!(plane_label(&d, "f9"), "f9");
}

#[test]
fn a_saved_mirror_about_xy_reads_as_set_and_applies_without_bodies() {
    let old = json!({"type": "mirror", "plane": "XY"});
    assert!(plane_set(&old, &[], false));
    assert!(ready(&old, &[], false));
    assert!(!ready(&old, &["plane"], true));
    let named = json!({"type": "mirror", "plane": {"name": "XY"}, "bodies": ["body1"]});
    assert!(ready(&named, &[], false));
    assert!(!ready(&named, &[], true));
    assert!(ready(&named, &["plane"], true));
}

fn mirror_run(mirror: Value) -> (Run, Doc) {
    let before = doc(json!([{"id": "f1", "type": "box"}]));
    let mut d = before.clone();
    crate::tools::insert(&mut d, mirror).unwrap();
    (Run::new(before, "Mirror".into(), "Add Mirror 1".into(), "f2".into(), vec![MIRROR_BODIES]), d)
}

#[test]
fn the_build_runs_past_a_ready_mirror_while_objects_takes_the_clicks() {
    let (mut r, mut d) = mirror_run(json!({"id": "f2", "type": "mirror", "plane": {"name": "YZ"}, "bodies": ["f1"]}));
    r.set_arm(&mut d, Some(MIRROR_BODIES));
    preview(&mut r, &mut d);
    assert_eq!(d.get("rollback"), None);
    r.set_arm(&mut d, Some(PLANE_PICK));
    preview(&mut r, &mut d);
    assert_eq!(d.get("rollback"), Some(&json!(1)));
    r.finish(&mut d, false).unwrap();
    assert_eq!(d.get("rollback"), None);
}

#[test]
fn a_mirror_waiting_for_its_bodies_keeps_the_build_rolled_back() {
    let (mut r, mut d) = mirror_run(json!({"id": "f2", "type": "mirror", "plane": "YZ"}));
    r.set_arm(&mut d, Some(MIRROR_BODIES));
    preview(&mut r, &mut d);
    assert_eq!(d.get("rollback"), Some(&json!(1)));
    let (mut r, mut d) = mirror_run(json!({"id": "f2", "type": "mirror", "plane": {"name": "XY"}, "bodies": ["f1"]}));
    r.set_arm(&mut d, Some(MIRROR_BODIES));
    preview(&mut r, &mut d);
    assert_eq!(d.get("rollback"), Some(&json!(1)));
}

#[test]
fn picking_a_plane_shows_all_three_origin_planes_once() {
    let ids = |m: &[super::Mark]| m.iter().map(|m| m.id().to_string()).collect::<Vec<_>>();
    assert_eq!(ids(&with_origin_planes(Vec::new())), ["XY", "XZ", "YZ"]);
    let xz = with_origin_planes(Vec::new()).into_iter().filter(|m| m.id() == "XZ").collect();
    assert_eq!(ids(&with_origin_planes(xz)), ["XY", "XZ", "YZ"]);
}

fn face_datum(id: &str) -> Value {
    json!({"id": id, "type": "datumPlane", "name": "Mirror plane", "face": {"kind": "face"}, "offset": 0})
}

fn ids(d: &Doc) -> Vec<&str> {
    d["features"].as_array().unwrap().iter().filter_map(|f| f["id"].as_str()).collect()
}

#[test]
fn a_face_datum_this_run_made_goes_once_the_mirror_names_another_plane() {
    let (r, mut d) = mirror_run(json!({"id": "f2", "type": "mirror", "plane": {"name": "f4"}, "bodies": ["f1"]}));
    let list = d.get_mut("features").and_then(Value::as_array_mut).unwrap();
    list.insert(1, face_datum("f3"));
    list.insert(2, face_datum("f4"));
    prune_datums(&r, &mut d);
    assert_eq!(ids(&d), ["f1", "f4", "f2"]);
    crate::tools::set_target(&mut d, "f2", "plane", json!({"name": "XZ"}), false, false).unwrap();
    prune_datums(&r, &mut d);
    assert_eq!(ids(&d), ["f1", "f2"]);
}

#[test]
fn a_face_datum_the_document_had_before_the_run_stays() {
    let before = doc(json!([{"id": "f1", "type": "box"}, face_datum("f3")]));
    let mut d = before.clone();
    crate::tools::insert(&mut d, json!({"id": "f2", "type": "mirror", "plane": "XY"})).unwrap();
    let r = Run::new(before, "Mirror".into(), "Edit Mirror".into(), "f2".into(), vec![MIRROR_BODIES]);
    prune_datums(&r, &mut d);
    assert_eq!(ids(&d), ["f1", "f3", "f2"]);
}

#[test]
fn a_datum_deleted_since_the_mirror_was_saved_is_no_plane() {
    let d = doc(json!([{"id": "f1", "type": "box"}, face_datum("f3")]));
    assert!(plane_exists(&d, "XZ"));
    assert!(plane_exists(&d, "f3"));
    assert!(!plane_exists(&d, "f9"));
}

#[test]
fn a_face_datum_this_run_made_stays_while_another_feature_uses_it() {
    let (r, mut d) = mirror_run(json!({"id": "f2", "type": "mirror", "plane": {"name": "XZ"}, "bodies": ["f1"]}));
    let list = d.get_mut("features").and_then(Value::as_array_mut).unwrap();
    list.insert(1, face_datum("f3"));
    list.push(json!({"id": "f4", "type": "sketch", "plane": "f3"}));
    prune_datums(&r, &mut d);
    assert_eq!(ids(&d), ["f1", "f3", "f2", "f4"]);
}

#[test]
fn a_datum_the_user_made_without_a_face_stays() {
    let (r, mut d) = mirror_run(json!({"id": "f2", "type": "mirror", "plane": {"name": "XZ"}, "bodies": ["f1"]}));
    let list = d.get_mut("features").and_then(Value::as_array_mut).unwrap();
    list.insert(1, json!({"id": "f3", "type": "datumPlane", "name": "Plane 1", "offset": 4}));
    prune_datums(&r, &mut d);
    assert_eq!(ids(&d), ["f1", "f3", "f2"]);
}

#[test]
fn a_saved_mirror_about_a_deleted_datum_keeps_the_build_rolled_back() {
    let before = doc(json!([{"id": "f1", "type": "box"}, {"id": "f2", "type": "mirror", "plane": "f9"}]));
    let mut d = before.clone();
    let mut r = Run::new(before, "Mirror".into(), "Edit Mirror".into(), "f2".into(), vec![MIRROR_BODIES]);
    r.set_arm(&mut d, Some(MIRROR_BODIES));
    preview(&mut r, &mut d);
    assert_eq!(d.get("rollback"), Some(&json!(1)));
}

fn view(objects: usize, plane: bool, ready: bool, active_body: bool) -> MirrorView {
    MirrorView {
        objects: vec!["Body 1".into(); objects],
        plane: plane.then(|| "XY plane".into()),
        base: None,
        on_plane: false,
        ready,
        active_body,
    }
}

#[test]
fn enter_on_a_saved_mirror_of_the_active_body_waiting_for_a_plane_goes_to_the_plane() {
    assert_eq!(enter_on(&view(0, false, false, true)), Step::Plane);
    assert_eq!(enter_on(&view(0, false, false, false)), Step::Objects);
    assert_eq!(enter_on(&view(0, true, true, true)), Step::Apply);
    assert_eq!(enter_on(&view(1, false, false, false)), Step::Plane);
}

#[test]
fn only_a_datum_a_face_click_made_names_a_face_to_mark() {
    let face = json!({"kind": "face", "body": "f2", "point": [12.5, -3.0, 7.25]});
    let d = doc(json!([
        {"id": "f2", "type": "extrude", "face": {"kind": "face", "body": "f1", "point": [1, 2, 3]}},
        {"id": "f3", "type": "datumPlane", "offset": 0, "name": "Mirror plane", "face": face.clone()},
        {"id": "f4", "type": "datumPlane", "offset": 4.5, "name": "Side"},
    ]));
    assert_eq!(face_of(&d, "f3"), Some(&face));
    assert_eq!(face_of(&d, "f4"), None);
    assert_eq!(face_of(&d, "f2"), None);
    assert_eq!(face_of(&d, "YZ"), None);
    assert_eq!(face_of(&d, "f9"), None);
}

#[test]
fn a_face_mark_is_its_triangles_in_the_pick_line_colour() {
    use glam::Vec3;
    let a = [Vec3::new(3.0, -1.5, 2.0), Vec3::new(7.5, 0.5, 2.75), Vec3::new(4.0, 6.0, -1.25)];
    let b = [a[1], Vec3::new(9.0, 4.5, 1.0), a[2]];
    let pick_line = 0xb48cff;
    let color = crate::viewport::datums::draw::linear(pick_line, 0.6);
    assert!(face_mark(&[], pick_line).is_empty());
    let one: Vec<([f32; 3], [f32; 4])> = face_mark(&[a], pick_line).iter().map(|v| (v.position, v.color)).collect();
    assert_eq!(one, a.iter().map(|p| (p.to_array(), color)).collect::<Vec<_>>());
    let many: Vec<[f32; 3]> = face_mark(&[a, b], 0xff79c6).iter().map(|v| v.position).collect();
    assert_eq!(many, a.iter().chain(&b).map(|p| p.to_array()).collect::<Vec<_>>());
    assert!(face_mark(&[a, b], 0xff79c6)
        .iter()
        .all(|v| v.color == crate::viewport::datums::draw::linear(0xff79c6, 0.6)));
}

#[test]
fn the_objects_list_or_a_keep_modifier_lights_the_whole_body() {
    for (plane_nearer, flat) in [(false, false), (true, false), (false, true), (true, true)] {
        assert_eq!(hover_lit(false, false, plane_nearer, flat), Lit::Body);
        assert_eq!(hover_lit(false, true, plane_nearer, flat), Lit::Body);
        assert_eq!(hover_lit(true, true, plane_nearer, flat), Lit::Body);
    }
}

#[test]
fn the_plane_list_lights_a_nearer_plane_then_a_flat_face_and_never_a_curved_one() {
    assert_eq!(hover_lit(true, false, true, true), Lit::Plane);
    assert_eq!(hover_lit(true, false, true, false), Lit::Plane);
    assert_eq!(hover_lit(true, false, false, true), Lit::Face);
    assert_eq!(hover_lit(true, false, false, false), Lit::Nothing);
}
