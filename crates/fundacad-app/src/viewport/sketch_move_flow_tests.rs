use super::*;

/// The window points a drag of the X arrow goes from and to.
fn x_arrow(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> (Point<Pixels>, Point<Pixels>) {
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            let (kind, f, at) = v.gizmo_target().expect("the handles");
            let shapes = v.gizmo_shapes(kind, &f, at).unwrap();
            assert!(!shapes.iter().any(|(h, _)| matches!(h, Handle::Cube(_))), "a sketch takes no resize");
            let arrow = &shapes.iter().find(|(h, _)| *h == Handle::Arrow(0)).unwrap().1;
            let (from, to) = (arrow[0], *arrow.last().unwrap());
            let on = |t: f32| from.lerp(to, t);
            let grab = (0..=20)
                .map(|i| on(i as f32 / 20.0))
                .find(|p| v.gizmo_hit(kind, &shapes, at, point(px(p.x), px(p.y))) == Some(Handle::Arrow(0)))
                .expect("a grab");
            let end = grab + (to - from);
            (point(px(grab.x), px(grab.y)), point(px(end.x), px(end.y)))
        })
    })
}

fn drag(v: &Entity<Viewport>, cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_move(from, None, Modifiers::default());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for i in 1..=4 {
        cx.simulate_mouse_move(from + (to - from) * (i as f32 / 4.0), MouseButton::Left, Modifiers::default());
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settled(v, cx);
}

fn move_sketch(v: &Entity<Viewport>, cx: &mut VisualTestContext, id: &str) {
    let picks = vec![Pick::Sketch { feature: id.into() }];
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(picks, cx)));
    start(v, cx, "move");
}

fn lowest(v: &Entity<Viewport>, cx: &mut VisualTestContext, body: &str) -> Vec3 {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let b = v.scene.bodies.iter().find(|b| b.source.id == body).expect("the body");
        b.source.positions.chunks_exact(3).map(|p| Vec3::new(p[0], p[1], p[2])).reduce(Vec3::min).unwrap()
    })
}

#[gpui::test]
fn a_dragged_sketch_takes_the_body_on_it_along_as_one_step(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let pad = json!({"id": "pad", "type": "extrude", "sketch": "s1", "distance": 6.0, "operation": "new",
        "regions": [[22.0, -17.6, 31.8]]});
    load(&v, cx, doc(&[pad]));
    let (was, low) = (features(&v, cx), lowest(&v, cx, "body2"));
    move_sketch(&v, cx, "s1");
    let (from, to) = x_arrow(&v, cx);
    drag(&v, cx, from, to);
    let by = step(&v, cx, "s1")["plane"]["origin"][0].as_f64().unwrap() - ORIGIN[0];
    assert!(by > 1.0, "moved by {by}");
    let now = lowest(&v, cx, "body2");
    assert!((now - low - Vec3::X * by as f32).length() < 1e-2, "{low} to {now} by {by}");
    assert!((step(&v, cx, "pad")["regions"][0][0].as_f64().unwrap() - 22.0 - by).abs() < 1e-5);

    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(true, cx)));
    settled(&v, cx);
    let kept = features(&v, cx);
    assert_eq!(kept.as_array().unwrap().len(), was.as_array().unwrap().len(), "no move step stays");
    assert_eq!(cx.update(|_, cx| v.read(cx).doc().unwrap().get("suppressed").cloned()), None);
    assert_eq!(lowest(&v, cx, "body2"), now);
    undo(&v, cx);
    assert_eq!(features(&v, cx), was, "one step back");

    move_sketch(&v, cx, "s1");
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(false, cx)));
    settled(&v, cx);
    assert_eq!(features(&v, cx), was, "Cancel leaves nothing");
}

#[gpui::test]
fn a_sketch_moved_off_its_face_says_so(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let on = json!({"id": "s2", "type": "sketch", "plane": {"origin": [0.0, 0.0, 13.0], "normal": [0.0, 0.0, 1.0],
        "xdir": [1.0, 0.0, 0.0]}, "face": {"kind": "face", "by": "tracked", "body": "body1", "point": [7.0, -4.0, 13.0],
        "normal": [0.0, 0.0, 1.0]}, "entities": [{"id": "c", "type": "circle", "x": 7.0, "y": -4.0, "radius": 3.0}]});
    load(&v, cx, doc(&[on]));
    move_sketch(&v, cx, "s2");
    let line = cx.update(|_, cx| v.read(cx).gizmo_prompt().unwrap());
    assert!(line.contains("stops following"), "{line}");
    let (from, to) = x_arrow(&v, cx);
    drag(&v, cx, from, to);
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(true, cx)));
    settled(&v, cx);
    let s2 = step(&v, cx, "s2");
    assert_eq!(s2.get("face"), None);
    assert!(s2["plane"]["origin"][0].as_f64().unwrap() > 1.0, "{s2}");
    let said = cx.update(|_, cx| v.read(cx).said.clone().unwrap_or_default());
    assert!(said.contains("no longer follows"), "{said}");
}
