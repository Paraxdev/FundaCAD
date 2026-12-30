use serde_json::{json, Value};

use super::*;

fn face(body: &str, face: u32, point: [f32; 3], normal: [f32; 3]) -> Pick {
    Pick::Face { body: body.into(), face, point, normal }
}

fn sel(point: [f64; 3], body: &str) -> Value {
    json!({"kind": "face", "by": "nearest", "point": point, "body": body})
}

// A face slanted off every axis, its unit normal (0.6, 0, 0.8), pulled 2.5 mm out.
const N: [f32; 3] = [0.6, 0.0, 0.8];

fn push(face: Value) -> Value {
    json!({"id": "p7", "type": "press-pull", "face": face, "body": "b2", "distance": 2.5, "mode": "auto"})
}

#[test]
fn a_ctrl_click_adds_faces_of_the_same_body_to_the_one_distance() {
    let first = sel([12.4, -3.1, 7.2], "b2");
    let one = with_face(&push(first.clone()), &face("b2", 5, [20.5, 4.25, -1.5], [0.0, -1.0, 0.0])).unwrap();
    let second = sel([20.5, 4.25, -1.5], "b2");
    assert_eq!(one, push(json!([first, second])));
    let many = with_face(&one, &face("b2", 9, [-6.0, 8.5, 3.75], [-0.8, 0.0, 0.6])).unwrap();
    assert_eq!(many, push(json!([first, second, sel([-6.0, 8.5, 3.75], "b2")])));
}

#[test]
fn a_face_on_another_body_or_one_already_pushed_is_not_added() {
    let f = push(sel([12.4, -3.1, 7.2], "b2"));
    assert_eq!(with_face(&f, &face("b3", 5, [20.5, 4.25, -1.5], [0.0, -1.0, 0.0])), None);
    assert_eq!(with_face(&f, &Pick::Body { body: "b2".into() }), None);
    // The stored face stands 2.5 mm along its normal in the preview, here clicked 4 mm across it.
    let moved = [12.4 + 1.5 + 3.2, -3.1 + 2.0, 7.2 + 2.0 - 2.4];
    assert_eq!(with_face(&f, &face("b2", 1, moved, N)), None);
    // Just off that plane is another face, as is the stored face's plane where it began.
    let beside = [moved[0] + 0.6 * 0.002, moved[1], moved[2] + 0.8 * 0.002];
    assert!(with_face(&f, &face("b2", 1, beside, N)).is_some());
    assert!(with_face(&f, &face("b2", 4, [12.4 + 3.2, -1.1, 7.2 - 2.4], N)).is_some());
}

#[test]
fn at_depth_zero_a_click_on_the_stored_face_is_not_added_twice() {
    let mut f = push(sel([12.4, -3.1, 7.2], "b2"));
    f["distance"] = json!(0.0);
    assert_eq!(with_face(&f, &face("b2", 1, [12.4 + 3.2, -1.1, 7.2 - 2.4], N)), None);
}

// As pressPullTool.ts addFace and dropRound: the shaft's radial resize becomes one push along each face's normal.
#[test]
fn a_ctrl_click_while_a_round_face_is_pushed_adds_the_face() {
    let shaft = sel([7.25, 3.5, 4.0], "b3");
    let f = json!({"id": "pp2", "type": "press-pull", "face": shaft, "body": "b3", "distance": -0.75, "mode": "auto"});
    assert!(super::super::radial_drag::eligible(&f).is_some());
    let cap = face("b3", 4, [6.5, 4.25, 10.0], [0.0, 0.0, 1.0]);
    let mut two = f.clone();
    two["face"] = json!([shaft, sel([6.5, 4.25, 10.0], "b3")]);
    assert_eq!(ctrl_push(&f, Some(&cap)), Some(Some(two.clone())));
    assert_eq!(super::super::radial_drag::eligible(&two), None);
    let third = face("b3", 9, [-2.5, 8.75, 1.5], [-0.6, 0.0, -0.8]);
    let mut three = two.clone();
    three["face"].as_array_mut().unwrap().push(sel([-2.5, 8.75, 1.5], "b3"));
    assert_eq!(ctrl_push(&two, Some(&third)), Some(Some(three)));
}

#[test]
fn a_ctrl_click_is_taken_by_any_press_pull_and_adds_only_a_face_of_its_body() {
    let f = push(sel([12.4, -3.1, 7.2], "b2"));
    assert_eq!(ctrl_push(&f, None), Some(None));
    assert_eq!(ctrl_push(&f, Some(&face("b5", 3, [20.5, 4.25, -1.5], [0.0, -1.0, 0.0]))), Some(None));
    let mut extrude = f.clone();
    extrude["type"] = json!("extrude");
    assert_eq!(ctrl_push(&extrude, Some(&face("b2", 5, [20.5, 4.25, -1.5], [0.0, -1.0, 0.0]))), None);
}

/// Two square plates on one plane slanted like `N`, face 0 and face 1, and a wall under the first, face 2.
fn steps() -> Vec<Arc<Body>> {
    let (o, u, w, n) = (Vec3::new(12.0, -3.0, 7.0), Vec3::new(0.8, 0.0, -0.6), Vec3::Y, Vec3::from(N));
    let quads = [
        [o, o + u * 10.0, o + u * 10.0 + w * 10.0, o + w * 10.0],
        [o + u * 20.0, o + u * 30.0, o + u * 30.0 + w * 10.0, o + u * 20.0 + w * 10.0],
        [o - n * 8.0, o - n * 8.0 + u * 10.0, o + u * 10.0, o],
    ];
    let mut b = Body { id: "b2".into(), ..Default::default() };
    for (i, q) in quads.iter().enumerate() {
        let k = i as u32 * 4;
        b.positions.extend(q.iter().flat_map(|p| p.to_array()));
        b.indices.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
        b.face_ids.extend([i as u32; 2]);
    }
    vec![Arc::new(b)]
}

/// The point `along` and `across` the first plate's corner, `up` off its plane.
fn on(along: f32, across: f32, up: f32) -> [f32; 3] {
    (Vec3::new(12.0, -3.0, 7.0) + Vec3::new(0.8, 0.0, -0.6) * along + Vec3::Y * across + Vec3::from(N) * up).to_array()
}

fn picked(at: [f32; 3], n: [f32; 3]) -> Value {
    face("b2", 0, at, n).selector().unwrap()
}

#[test]
fn a_moved_face_is_known_at_its_new_place_and_one_level_with_it_is_another() {
    let (first, wall) = (picked(on(3.0, 4.0, 0.0), N), picked(on(5.0, 0.0, -4.0), [0.0, -1.0, 0.0]));
    for (ty, key) in [("offsetFace", "distance"), ("thicken", "thickness")] {
        let f = |faces: Value| json!({"id": "t1", "type": ty, "faces": faces, key: 2.5, "body": "b2"});
        let tap = |f: &Value, at, n| tap_face(f, &steps(), Some(&face("b2", 7, at, n)), &HashSet::new());
        let one = f(json!([first]));
        let two = f(json!([first, wall]));
        assert_eq!(tap(&one, on(5.0, 0.0, -4.0), [0.0, -1.0, 0.0]), Some(Tap::Set(two.clone())), "{ty}");
        assert_eq!(tap(&two, on(8.0, 6.0, 2.5), N), Some(Tap::Set(f(json!([wall])))), "{ty}");
        assert_eq!(tap(&one, on(8.0, 6.0, 2.5), N), Some(Tap::Nothing), "{ty} keeps its last face");
        let level = f(json!([first, picked(on(24.0, 6.0, 0.0), N)]));
        assert_eq!(tap(&one, on(24.0, 6.0, 0.0), N), Some(Tap::Set(level)), "{ty}");
    }
}

#[test]
fn a_face_tool_takes_every_ctrl_click_and_press_pull_is_not_one() {
    let shell = json!({"type": "shell", "thickness": 2, "faces": [picked(on(3.0, 4.0, 0.0), N)]});
    assert_eq!(tap_face(&shell, &steps(), None, &HashSet::new()), Some(Tap::Nothing));
    let wall = face("b2", 9, on(5.0, 2.0, -4.0), [0.0, -1.0, 0.0]);
    assert_eq!(tap_face(&shell, &steps(), Some(&wall), &HashSet::new()), Some(Tap::Say("tool.offsetFace.inside")));
    let draft = json!({"type": "draft", "angle": 3, "axis": "Y", "faces": [picked(on(3.0, 4.0, 0.0), N)]});
    let other = face("b5", 0, on(5.0, 0.0, -4.0), [0.0, -1.0, 0.0]);
    let mut bodies = steps();
    bodies.push(Arc::new(Body { id: "b5".into(), ..(*bodies[0]).clone() }));
    assert_eq!(tap_face(&draft, &bodies, Some(&other), &HashSet::new()), Some(Tap::Say("tool.offsetFace.oneBody")));
    let mut both = shell.clone();
    both["faces"].as_array_mut().unwrap().extend(other.selector());
    assert_eq!(tap_face(&shell, &bodies, Some(&other), &HashSet::new()), Some(Tap::Set(both)));
    assert_eq!(tap_face(&push(sel([12.4, -3.1, 7.2], "b2")), &steps(), Some(&wall), &HashSet::new()), None);
}

#[test]
fn the_first_face_sets_what_the_starter_reads_off_a_picked_one() {
    let arm = tools::Target { field: "faces", kind: PickKind::Face, many: true };
    let took = |ty: &str| {
        let doc = |f: Value| json!({"features": [{"id": "b", "type": "box"}, f]}).as_object().unwrap().clone();
        let mut d = doc(json!({"id": "t", "type": ty, "faces": [], "axis": "Z"}));
        let mut r = tools::run::Run::new(d.clone(), String::new(), String::new(), "t".into(), vec![arm]);
        r.set_arm(&mut d, Some(arm));
        assert_eq!(awaits_first(&r, &d), FACE_TOOLS.contains(&ty));
        let pick = face("b2", 0, on(3.0, 4.0, 0.0), N);
        r.pick(&mut d, pick.selector().unwrap(), None).unwrap();
        assert!(!awaits_first(&r, &d), "a second face leaves the pick armed");
        first_face_picked(&mut r, &mut d, &pick);
        assert_eq!((r.arm, d.get("rollback")), (None, None));
        let f = tools::feature(&d, "t").unwrap();
        (f["body"].clone(), f["axis"].clone())
    };
    assert_eq!(took("offsetFace"), (json!("b2"), json!("Z")));
    assert_eq!(took("thicken"), (json!("b2"), json!("Z")));
    assert_eq!(took("draft"), (Value::Null, json!("Y")));
    assert_eq!(took("shell"), (Value::Null, json!("Z")));
}
