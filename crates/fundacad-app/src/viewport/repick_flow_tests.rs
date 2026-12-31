use super::*;

const CENTRE: [f64; 3] = [7.0, -4.0, 3.0];

fn repick(v: &Entity<Viewport>, cx: &mut VisualTestContext, id: &str) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.repick(id, cx)));
    settled(v, cx);
}

fn failed(v: &Entity<Viewport>, cx: &mut VisualTestContext, id: &str) -> bool {
    cx.update(|_, cx| v.read(cx).feature_issues().iter().any(|i| i.feature_id == id && !i.warning))
}

fn shell(faces: Value) -> Value {
    json!({"id": "f3", "type": "shell", "thickness": 1.5, "faces": faces})
}

/// As far from the top as from the bottom of the turned box, so the engine cannot tell which one is meant.
#[gpui::test]
fn an_ambiguous_face_is_picked_again_as_one_step(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let kept = json!({"kind": "face", "by": "nearest", "point": [22.0, -1.0, 3.0], "body": "body1"});
    let lost = json!({"kind": "face", "by": "nearest", "point": CENTRE, "body": "body1"});
    load(&v, cx, doc(&[shell(json!([kept, lost]))]));
    let was = features(&v, cx);
    assert!(failed(&v, cx, "f3"));
    assert_eq!(cx.update(|_, cx| v.read(cx).lost_reference("f2").cloned()), None);

    repick(&v, cx, "f3");
    let (faces, prompt) = cx.update(|_, cx| {
        let v = v.read(cx);
        (
            v.scene.bodies[0].source.face_ids.iter().max().map(|f| f + 1),
            crate::viewport::repick::prompt(v.running().unwrap()),
        )
    });
    assert_eq!(faces, Some(6), "the box as the shell finds it");
    assert_eq!(prompt.as_deref(), Some("Pick the face to use · Esc"));
    let (at, face) = spot(&v, cx, top_of("body1"));
    click(&v, cx, at);
    settled(&v, cx);
    assert!(cx.update(|_, cx| v.read(cx).running().is_none()), "one click is all it takes");
    let now = step(&v, cx, "f3");
    assert_eq!((&now["faces"][0], &now["faces"][1]), (&kept, &face.selector().unwrap()));
    assert!(!failed(&v, cx, "f3"));
    assert_eq!(cx.update(|_, cx| v.read(cx).lost_reference("f3").cloned()), None);
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);
}

#[gpui::test]
fn a_cancelled_or_late_repick_leaves_the_document(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let lost = json!({"kind": "edge", "by": "nearest", "point": CENTRE, "body": "body1"});
    let fillet = json!({"id": "f3", "type": "fillet", "radius": 1.5, "edges": [lost]});
    load(&v, cx, doc(&[fillet]));
    let was = features(&v, cx);
    assert!(cx.update(|_, cx| v.read(cx).lost_reference("f3").is_some_and(|l| l.edge)));
    repick(&v, cx, "f3");
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(false, cx)));
    settled(&v, cx);
    assert_eq!(features(&v, cx), was);
    assert_eq!(cx.update(|_, cx| v.read(cx).doc().unwrap().get("rollback").cloned()), None);
    repick(&v, cx, "f1");
    assert_eq!(
        cx.update(|_, cx| (v.read(cx).running().is_none(), v.read(cx).news())),
        (true, Some("That reference has already changed, nothing to re-pick".into()))
    );
}
