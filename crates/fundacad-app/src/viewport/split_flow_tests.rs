use super::*;
use crate::selection::Filter;
use crate::tools::cutters::CUTTERS;

fn arm(v: &Entity<Viewport>, cx: &mut VisualTestContext, on: bool) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_arm(on.then_some(CUTTERS), cx)));
    settled(v, cx);
}

fn solids(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| v.read(cx).scene.bodies.len())
}

#[gpui::test]
fn a_split_takes_faces_and_bodies_as_cutters_in_place_of_its_first_plane(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let beside = [
        json!({"id": "f3", "type": "box", "length": 12.0, "width": 10.0, "height": 6.0}),
        json!({"id": "f4", "type": "move", "bodies": ["body2"], "dx": 45.0, "dy": 3.0, "dz": 4.0, "rz": 20.0}),
    ];
    load(&v, cx, doc(&beside));
    let was = features(&v, cx);
    let (at, _) = spot(&v, cx, top_of("body1"));
    click(&v, cx, at);
    start(&v, cx, "split");
    let id = running(&v, cx).unwrap().0;
    assert_eq!(step(&v, cx, &id)["plane"], "XY");

    arm(&v, cx, true);
    let (at, _) = spot(&v, cx, top_of("body2"));
    click(&v, cx, at);
    let f = step(&v, cx, &id);
    assert_eq!((f.get("plane"), &f["cutters"][0]["face"]["body"]), (None, &json!("body2")));
    arm(&v, cx, false);
    assert_eq!(solids(&v, cx), 3, "the plane of the face parts the big box");

    cx.update(|_, cx| v.update(cx, |v, cx| v.set_filter(Filter::Bodies, cx)));
    arm(&v, cx, true);
    click(&v, cx, at);
    assert_eq!(step(&v, cx, &id)["cutters"][1], json!({"body": "body2"}));
    click(&v, cx, at);
    assert_eq!(
        step(&v, cx, &id)["cutters"].as_array().unwrap().len(),
        1,
        "a second click drops the body, not the face"
    );
    arm(&v, cx, false);
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(true, cx)));
    settled(&v, cx);
    assert_eq!((running(&v, cx), solids(&v, cx)), (None, 3));
    undo(&v, cx);
    assert_eq!((features(&v, cx), solids(&v, cx)), (was, 2));
}
