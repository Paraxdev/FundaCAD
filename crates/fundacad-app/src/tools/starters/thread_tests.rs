use serde_json::json;

use super::*;
use crate::selection::Pick;
use crate::tools::{started, tool};

fn face(n: u32, point: [f32; 3]) -> Pick {
    Pick::Face { body: "b1".into(), face: n, point, normal: [1., 0., 0.] }
}

fn shank(radius: f64) -> Round {
    Round { radius, external: true, axis: [0., 0., 1.], length: 20. }
}

fn doc(v: Value) -> Doc {
    v.as_object().unwrap().clone()
}

#[test]
fn the_coarse_pitch_is_the_nearest_iso_size() {
    assert_eq!(coarse_pitch(6.0), 1.0);
    assert_eq!(coarse_pitch(5.9987), 1.0);
    assert_eq!(coarse_pitch(10.2), 1.5);
    assert_eq!(coarse_pitch(18.0), 2.5);
    assert_eq!(coarse_pitch(0.8), 0.175);
    assert_eq!(coarse_pitch(128.0), 12.0);
    assert_eq!(coarse_pitch(-1.0), 1.0);
}

#[test]
fn the_groove_is_narrower_than_its_pitch_and_refuses_a_thin_shank() {
    let g = groove(3.0, 1.0, true).unwrap();
    assert_eq!(g, vec![[-0.09201, -0.46977], [0.6134, -0.0625], [0.6134, 0.0625], [-0.09201, 0.46977]]);
    let width = g.iter().map(|p| p[1]).fold(f64::MIN, f64::max) - g.iter().map(|p| p[1]).fold(f64::MAX, f64::min);
    assert!(width < 1.0);
    assert!(groove(0.5, 1.0, true).is_none());
    assert!(groove(0.5, 1.0, false).is_some());
    assert!(groove(3.0, 0.0, true).is_none());
}

#[test]
fn a_fine_pitch_keeps_its_turns_apart() {
    for pitch in [0.075, 0.1, 0.125, 0.14] {
        let g = groove(1.0, pitch, true).unwrap();
        assert!(g[3][1] - g[0][1] < pitch, "{pitch}: {g:?}");
    }
}

#[test]
fn thread_takes_one_selected_face_and_otherwise_asks_for_it() {
    let d = doc(json!({"features": [{"id": "f1"}]}));
    let (id, s) = started(tool("thread").unwrap(), &d, &Selection { picks: vec![] }).unwrap();
    assert_eq!(id, "f2");
    assert_eq!(
        s.feature,
        json!({"id": "f2", "type": "thread", "pitch": 1, "starts": 1, "hand": "right", "operation": "cut", "profile": []})
    );
    assert_eq!(s.arm(), Some(FACE));
    let one = Selection { picks: vec![face(4, [3., 0., 5.])] };
    let (_, s) = started(tool("thread").unwrap(), &d, &one).unwrap();
    assert_eq!(s.feature["face"], json!({"kind": "face", "by": "nearest", "point": [3., 0., 5.], "body": "b1"}));
    assert_eq!(s.arm(), None);
    let two = Selection { picks: vec![face(4, [3., 0., 5.]), face(5, [0., 3., 5.])] };
    let (_, s) = started(tool("thread").unwrap(), &d, &two).unwrap();
    assert_eq!(s.arm(), Some(FACE));
}

#[test]
fn seating_sets_the_pitch_groove_and_axis_or_drops_a_face_that_is_not_round() {
    let mut f = json!({"type": "thread", "face": {"kind": "face"}, "pitch": 1, "profile": [], "length": 4});
    seat_or_drop(&mut f, Some(&shank(5.0)));
    assert_eq!(f["pitch"], json!(1.5));
    assert_eq!(f["profile"], json!(groove(5.0, 1.5, true).unwrap()));
    assert_eq!(f["axis"], json!([0., 0., 1.]));
    assert_eq!(f["spec"], json!({"tool": "thread", "radius": 5.0, "external": true, "faceLength": 20.0}));
    assert!(f.get("length").is_none());
    let mut g = json!({"type": "thread", "face": {"kind": "face"}, "pitch": 1, "profile": []});
    seat_or_drop(&mut g, None);
    assert!(g.get("face").is_none());
}

#[test]
fn a_click_on_a_face_that_is_not_round_is_refused() {
    let mut d = doc(json!({"features": [{"id": "f1", "type": "thread", "pitch": 1, "profile": []}]}));
    let why = picked(&mut d, "f1", None).unwrap_err();
    assert_eq!(why, "That face is not round. A thread needs a cylinder, a shank or a bore · Esc");
    picked(&mut d, "f1", Some(&shank(3.0))).unwrap();
    assert_eq!(d["features"][0]["pitch"], json!(1.0));
}

#[test]
fn a_new_pitch_regrooves_only_threads_this_tool_measured() {
    let mut f = json!({"id": "f1", "type": "thread", "pitch": 1, "profile": []});
    seat(f.as_object_mut().unwrap(), &shank(5.0)).unwrap();
    f["pitch"] = json!(2);
    let foreign = json!({"id": "f2", "type": "thread", "pitch": 2, "profile": [[0, 0], [1, 0], [0, 1]]});
    let bound = json!({"id": "f3", "type": "thread", "pitch": "p", "profile": [], "spec": f["spec"]});
    let mut d = doc(json!({"features": [f, foreign.clone(), bound.clone()]}));
    keep_groove(&mut d);
    assert_eq!(d["features"][0]["profile"], json!(groove(5.0, 2.0, true).unwrap()));
    assert_eq!(d["features"][1], foreign);
    assert_eq!(d["features"][2], bound);
}

#[test]
fn ok_waits_for_a_pitch_the_face_takes_and_one_whole_turn() {
    let mut f = json!({"type": "thread", "pitch": 1, "profile": []});
    seat(f.as_object_mut().unwrap(), &shank(1.0)).unwrap();
    assert_eq!(short(&f), None);
    f["pitch"] = json!(3);
    assert_eq!(short(&f).unwrap(), "That pitch is too coarse for this diameter, the groove would reach the axis.");
    f["pitch"] = json!(0.25);
    f["length"] = json!(0.2);
    assert_eq!(short(&f).unwrap(), "A thread needs at least one full turn, 0.25mm at this pitch · Esc");
}

#[test]
fn the_prompt_names_the_side_diameter_pitch_and_turns() {
    let mut f = json!({"type": "thread", "pitch": 1, "profile": []});
    seat(f.as_object_mut().unwrap(), &Round { radius: 4.0, external: false, axis: [0., 0., 1.], length: 12.5 })
        .unwrap();
    assert_eq!(
        prompt(&f).unwrap(),
        "Internal thread · ⌀8.00 × 1.25mm pitch · 10.0 turns · type · click to commit · Esc"
    );
}
