use super::*;

fn draw(v: &Entity<Viewport>, cx: &mut VisualTestContext, shape: Value) {
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.sketch_do(cx, |e| {
                e.entities.push(shape);
                e.resolve(false);
                Some("line".into())
            })
        })
    });
    settled(v, cx);
}

fn leave(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish_sketch(cx)));
    settled(v, cx);
}

fn faces(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> u32 {
    cx.update(|_, cx| v.read(cx).scene.bodies[0].source.face_ids.iter().max().map_or(0, |f| f + 1))
}

/// The types of the steps after the turned box.
fn steps(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Vec<String> {
    let fs = features(v, cx);
    fs.as_array().unwrap()[2..].iter().map(|f| f["type"].as_str().unwrap().to_string()).collect()
}

#[gpui::test]
fn a_line_across_a_face_divides_it_when_its_sketch_finishes(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let mut plain = doc(&[]);
    plain["features"].as_array_mut().unwrap().truncate(2);
    load(&v, cx, plain);
    let (_, face) = spot(&v, cx, top_of("body1"));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.set_selection(vec![face], cx);
            v.sketch_on_selection(cx);
        })
    });
    settled(&v, cx);
    let line = |id: &str, to: f64| json!({"id": id, "type": "line", "x1": -40.0, "y1": 0.0, "x2": to, "y2": 3.0});
    draw(&v, cx, line("short", -2.0));
    leave(&v, cx);
    assert_eq!((steps(&v, cx), faces(&v, cx)), (vec!["sketch".into()], 6), "ends inside the face");

    let id = cx.update(|_, cx| v.read(cx).doc().unwrap()["features"][2]["id"].as_str().unwrap().to_string());
    let edit = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| v.update(cx, |v, cx| v.edit_sketch(&id, cx)));
        settled(&v, cx);
    };
    edit(cx);
    leave(&v, cx);
    assert_eq!(steps(&v, cx), ["sketch"]);
    edit(cx);
    let before = features(&v, cx);
    draw(&v, cx, line("long", 45.0));
    leave(&v, cx);
    assert_eq!((steps(&v, cx), faces(&v, cx)), (vec!["sketch".into(), "imprint".into()], 7));

    undo(&v, cx);
    assert_eq!((features(&v, cx), faces(&v, cx)), (before, 6), "the line and its division go back together");
    cx.update(|_, cx| v.update(cx, |v, cx| v.redo(cx)));
    settled(&v, cx);
    assert_eq!((steps(&v, cx), faces(&v, cx)), (vec!["sketch".into(), "imprint".into()], 7));
    edit(cx);
    draw(&v, cx, json!({"id": "more", "type": "line", "x1": 1.0, "y1": -40.0, "x2": 1.0, "y2": 40.0}));
    leave(&v, cx);
    assert_eq!((steps(&v, cx), faces(&v, cx)), (vec!["sketch".into(), "imprint".into()], 9), "no second division");
}
