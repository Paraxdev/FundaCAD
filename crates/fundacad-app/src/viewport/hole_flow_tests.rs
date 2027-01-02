use super::*;

/// The middle of the turned box's top, which is level, so X and Y run along the world's.
const TOP: DVec3 = DVec3::new(7.0, -4.0, 13.0);

fn points(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Vec<DVec3> {
    let id = running(v, cx).expect("a running hole").0;
    held(&step(v, cx, &id))
}

fn held(f: &Value) -> Vec<DVec3> {
    serde_json::from_value::<Vec<[f64; 3]>>(f["points"].clone()).unwrap().into_iter().map(DVec3::from_array).collect()
}

#[track_caller]
fn at(got: DVec3, want: DVec3) {
    assert!(got.distance(want) < 2e-3, "{got} is not {want}");
}

fn on_screen(v: &Entity<Viewport>, cx: &mut VisualTestContext, p: DVec3) -> Point<Pixels> {
    cx.update(|_, cx| v.read(cx).to_screen(p.as_vec3()).unwrap())
}

fn typed(v: &Entity<Viewport>, cx: &mut VisualTestContext, field: &'static str, value: &str) {
    chip(v, cx, field);
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input(value);
    keys(v, cx, "tab");
}

fn press(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
}

fn drag_to(cx: &mut VisualTestContext, at: Point<Pixels>, mods: Modifiers) {
    cx.simulate_mouse_move(at, Some(MouseButton::Left), mods);
}

fn release(v: &Entity<Viewport>, cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    settled(v, cx);
}

fn ok(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(true, cx)));
    settled(v, cx);
}

/// A Hole with one spot at `TOP` moved by `off`, its tool running.
fn begun(v: &Entity<Viewport>, cx: &mut VisualTestContext, off: DVec3) -> Value {
    load(v, cx, doc(&[]));
    let was = features(v, cx);
    start(v, cx, "hole");
    let p = on_screen(v, cx, TOP + off);
    click(v, cx, p);
    if points(v, cx).is_empty() {
        click(v, cx, p);
    }
    let got = points(v, cx);
    assert_eq!(got.len(), 1);
    assert!(got[0].distance(TOP + off) < 0.1, "{got:?}");
    was
}

#[gpui::test]
fn a_holes_place_is_typed_from_the_face_centre_and_centred(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let was = begun(&v, cx, DVec3::new(6.0, 2.0, 0.0));
    typed(&v, cx, "inspector-field:hole.x", "5");
    typed(&v, cx, "inspector-field:hole.y", "-3.5");
    at(points(&v, cx)[0], TOP + DVec3::new(5.0, -3.5, 0.0));

    // Tab went on past Y and may have scrolled X away.
    keys(&v, cx, "shift-tab shift-tab");
    // The button wins over a field that still has the focus and its old number.
    chip(&v, cx, "inspector-field:hole.x");
    chip(&v, cx, "hole-centre");
    at(points(&v, cx)[0], TOP);
    keys(&v, cx, "tab");
    at(points(&v, cx)[0], TOP);

    typed(&v, cx, "inspector-field:hole.x", "-4");
    let id = running(&v, cx).unwrap().0;
    ok(&v, cx);
    assert_eq!(running(&v, cx), None);
    at(held(&step(&v, cx, &id))[0], TOP - DVec3::X * 4.0);
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);

    begun(&v, cx, DVec3::new(6.0, 2.0, 0.0));
    chip(&v, cx, "hole-centre");
    keys(&v, cx, "escape");
    assert_eq!((running(&v, cx), features(&v, cx)), (None, was));

    begun(&v, cx, DVec3::new(6.0, 2.0, 0.0));
    chip(&v, cx, "hole-centre");
    other_document_ends_the_tool(&v, cx);
    assert!(cx.debug_bounds("hole-centre").is_none());
}

#[gpui::test]
fn only_the_first_hole_is_typed_and_a_reopened_one_measures_from_the_same_centre(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    begun(&v, cx, DVec3::new(6.0, 2.0, 0.0));
    let second = on_screen(&v, cx, TOP + DVec3::new(-6.0, -4.0, 0.0));
    click(&v, cx, second);
    let two = points(&v, cx);
    assert_eq!(two.len(), 2);
    typed(&v, cx, "inspector-field:hole.y", "4");
    let now = points(&v, cx);
    at(now[0], DVec3::new(two[0].x, TOP.y + 4.0, TOP.z));
    assert_eq!(now[1], two[1]);
    let id = running(&v, cx).unwrap().0;
    ok(&v, cx);
    let was = features(&v, cx);

    assert!(open_step(&v, cx, &id));
    typed(&v, cx, "inspector-field:hole.x", "3");
    at(points(&v, cx)[0], TOP + DVec3::new(3.0, 4.0, 0.0));
    ok(&v, cx);
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);
}

#[gpui::test]
fn a_spot_is_dragged_along_the_face_and_a_still_press_drops_it(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let was = begun(&v, cx, DVec3::new(6.0, 2.0, 0.0));
    chip(&v, cx, "hole-centre");
    let (from, to) = (on_screen(&v, cx, TOP), on_screen(&v, cx, TOP + DVec3::new(-7.03, 5.04, 0.0)));
    press(cx, from);
    assert!(points(&v, cx) == [TOP]);
    drag_to(cx, to, Modifiers::control());
    let free = points(&v, cx)[0];
    assert!(free.distance(TOP + DVec3::new(-7.03, 5.04, 0.0)) < 2e-2, "{free}");
    drag_to(cx, to, Modifiers::default());
    let snapped = points(&v, cx)[0];
    let grid = cx.update(|_, cx| {
        let wpp = v.read(cx).world_per_px(TOP.as_vec3()).unwrap();
        crate::viewport::gizmo::feel::step(crate::viewport::gizmo::Kind::Move, wpp, false)
    });
    for (got, want) in [(snapped.x - TOP.x, -7.03), (snapped.y - TOP.y, 5.04)] {
        assert!((got - want).abs() <= grid / 2.0 + 0.03 && (got / grid - (got / grid).round()).abs() < 1e-3, "{got}");
    }
    assert_eq!(snapped.z, TOP.z);
    release(&v, cx, to);
    assert_eq!(points(&v, cx), [snapped]);
    let id = running(&v, cx).unwrap().0;

    // Off the spot nothing is held: the drag boxes, and leaves the hole alone.
    let clear = on_screen(&v, cx, TOP + DVec3::new(9.0, -4.0, 0.0));
    press(cx, clear);
    drag_to(cx, to, Modifiers::default());
    assert_eq!(points(&v, cx), [snapped]);
    release(&v, cx, to);
    assert_eq!(points(&v, cx), [snapped]);

    ok(&v, cx);
    assert_eq!(held(&step(&v, cx, &id)), [snapped]);
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);

    begun(&v, cx, DVec3::new(6.0, 2.0, 0.0));
    let spot = points(&v, cx)[0];
    let on = on_screen(&v, cx, spot);
    click(&v, cx, on);
    assert_eq!(points(&v, cx), []);
}

#[gpui::test]
fn esc_in_a_drag_puts_the_spot_back_and_another_document_lets_it_go(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let was = begun(&v, cx, DVec3::new(6.0, 2.0, 0.0));
    let spot = points(&v, cx);
    let (from, to) = (on_screen(&v, cx, spot[0]), on_screen(&v, cx, TOP + DVec3::new(-5.0, 1.0, 0.0)));
    press(cx, from);
    drag_to(cx, to, Modifiers::default());
    assert_ne!(points(&v, cx), spot);
    keys(&v, cx, "escape");
    assert_eq!(points(&v, cx), spot);
    drag_to(cx, from + point(px(30.), px(0.)), Modifiers::default());
    release(&v, cx, to);
    assert_eq!(points(&v, cx), spot);
    keys(&v, cx, "escape");
    assert_eq!((running(&v, cx), features(&v, cx)), (None, was.clone()));

    begun(&v, cx, DVec3::new(6.0, 2.0, 0.0));
    press(cx, from);
    drag_to(cx, to, Modifiers::default());
    undo(&v, cx);
    assert_eq!((running(&v, cx), features(&v, cx)), (None, was));
    release(&v, cx, to);

    begun(&v, cx, DVec3::new(6.0, 2.0, 0.0));
    press(cx, from);
    drag_to(cx, to, Modifiers::default());
    other_document_ends_the_tool(&v, cx);
    drag_to(cx, from, Modifiers::default());
    cx.simulate_mouse_up(from, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(features(&v, cx), json!([]));
}

#[gpui::test]
fn an_export_while_an_early_step_is_reopened_holds_every_step(app: &mut TestAppContext) {
    use fundacad_client::transfer::export::{export_fields, BodyScope, ExportSettings, ExportStart};
    let Some((_files, v, cx)) = open(app, None) else { return };
    let hole = json!({"id": "f3", "type": "hole", "diameter": 5.0, "extent": "through", "holeType": "simple", "standard": "custom",
        "face": {"kind": "face", "by": "nearest", "body": "body1", "point": [7.0, -4.0, 13.0]},
        "points": [[7.0, -4.0, 13.0]]});
    let later = json!({"id": "f4", "type": "box", "length": 3.0, "width": 3.0, "height": 60.0});
    load(&v, cx, doc(&[hole, later]));
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-hole-export", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let export = |name: &str, cx: &mut VisualTestContext| {
        let path = dir.join(name);
        let start = ExportStart { scope: BodyScope::All, selected: Vec::new(), base: "part".into() };
        let settings = ExportSettings::default();
        let mut fields = export_fields(&settings, &start.scope, &start, None, &path.to_string_lossy(), None);
        let client = cx.update(|_, cx| {
            let v = v.read(cx);
            v.export_whole(&mut fields);
            v.session_link(None).unwrap().client
        });
        client.export(fields).map_err(|e| e.message).unwrap();
        std::fs::metadata(path).unwrap().len()
    };
    let whole = export("whole.stl", cx);
    assert!(open_step(&v, cx, "f3"));
    assert_eq!(cx.update(|_, cx| v.read(cx).doc().unwrap()["rollback"].clone()), json!(3), "the pick is armed");
    assert_eq!(export("reopened.stl", cx), whole);
    std::fs::remove_dir_all(&dir).unwrap();
}

fn rod() -> crate::tools::Doc {
    let mut round = crate::files::new_document();
    round.insert("features".into(), json!([{"id": "c1", "type": "cylinder", "radius": 14.0, "height": 40.0}]));
    round
}

fn side(p: &Pick) -> bool {
    matches!(p, Pick::Face { normal, .. } if normal[2].abs() < 0.05)
}

#[gpui::test]
fn a_hole_goes_into_a_round_face_and_slides_round_it(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    load(&v, cx, rod());
    let was = features(&v, cx);
    let (on, _) = spot(&v, cx, side);
    start(&v, cx, "hole");
    let id = running(&v, cx).expect("a running hole").0;
    click(&v, cx, on);
    if points(&v, cx).is_empty() {
        click(&v, cx, on);
    }
    let first = points(&v, cx);
    assert_eq!(first.len(), 1);
    assert!((first[0].truncate().length() - 14.0).abs() < 0.1, "{first:?}");
    assert_eq!(v.read_with(cx, |v, _| v.hole_offset()), None, "a round face has no middle to measure from");
    let frame = v.read_with(cx, |v, _| v.hole.round.borrow().1.clone());
    press(cx, on);
    let to = on + point(px(0.), px(30.));
    drag_to(cx, to, Modifiers::default());
    drag_to(cx, to, Modifiers::default());
    let moved = points(&v, cx)[0];
    assert!(moved.distance(first[0]) > 0.5 && (moved.truncate().length() - 14.0).abs() < 0.1, "{moved}");
    drag_to(cx, point(px(3.), px(3.)), Modifiers::default());
    assert_eq!(points(&v, cx), [moved], "off the face it stays at its last spot");
    release(&v, cx, to);
    assert!(frame.iter().all(|(p, _, f)| f.normal.dot(p.truncate().extend(0.0).normalize()) > 0.95), "{frame:?}");
    ok(&v, cx);
    assert!(v.read_with(cx, |v, _| v.issues.is_empty()));
    assert_eq!(held(&step(&v, cx, &id)), [moved]);
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);
}

#[gpui::test]
fn a_hole_on_top_of_a_rod_stays_there_when_the_rod_grows(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    for picked_first in [false, true] {
        let mut low = rod();
        low["features"][0]["height"] = json!(10.0);
        load(&v, cx, low);
        let (on, pick) = spot(
            &v,
            cx,
            |p| matches!(p, Pick::Face { point, normal, .. } if normal[2] > 0.99 && point[0].hypot(point[1]) < 11.0),
        );
        if picked_first {
            cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(vec![pick], cx)));
        }
        start(&v, cx, "hole");
        let id = running(&v, cx).expect("a running hole").0;
        if !picked_first {
            click(&v, cx, on);
        }
        ok(&v, cx);
        let made = step(&v, cx, &id);
        assert_eq!(made["face"]["by"], "tracked");
        assert_eq!(made["face"]["normal"], json!([0.0, 0.0, 1.0]));
        let mut tall = rod();
        tall["features"].as_array_mut().unwrap().push(made);
        load(&v, cx, tall);
        assert!(v.read_with(cx, |v, _| v.issues.is_empty()));
        let rim = v.read_with(cx, |v, _| {
            let mut at = v.scene.bodies[0].vertices.iter().map(|p| p.position());
            at.any(|p| p.z > 19.99 && p.truncate().length() < 13.9)
        });
        assert!(rim, "the hole opens on the top");
    }
}

#[gpui::test]
fn a_reopened_hole_in_a_round_face_lies_flat_on_it(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let at = DVec3::new(14.0 * 0.6, -14.0 * 0.8, 3.0);
    // The drilled mesh has the bottom of the shallow hole nearest the spot, and the wall of the deep one.
    for depth in [1.0, 8.0] {
        let hole = json!({"id": "h1", "type": "hole", "diameter": 5.0, "extent": "blind", "depth": depth,
            "holeType": "simple", "standard": "custom", "points": [at.to_array()],
            "face": {"kind": "face", "by": "nearest", "body": "body1", "point": at.to_array()}});
        let mut drilled = rod();
        drilled["features"].as_array_mut().unwrap().push(hole);
        load(&v, cx, drilled);
        assert!(v.read_with(cx, |v, _| v.issues.is_empty()));
        assert!(open_step(&v, cx, "h1"));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let frames = v.read_with(cx, |v, _| v.hole.round.borrow().1.clone());
        let [(p, _, frame)] = frames[..] else { panic!("{depth}: {frames:?}") };
        assert_eq!(p, at);
        assert!(frame.normal.dot(at.with_z(0.0).normalize()) > 0.99, "{depth}: {frame:?}");
        ok(&v, cx);
        v.read_with(cx, |v, _| assert_eq!(v.hole.round.borrow().1, frames));
    }
}

#[gpui::test]
fn a_datum_plane_touches_a_round_face_where_it_is_clicked(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    for picked_first in [false, true] {
        load(&v, cx, rod());
        let was = features(&v, cx);
        let (on, pick) = spot(&v, cx, side);
        let Pick::Face { point: at, .. } = pick.clone() else { unreachable!() };
        if picked_first {
            cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(vec![pick], cx)));
        }
        start(&v, cx, "datum-plane");
        let id = running(&v, cx).expect("a running plane").0;
        if !picked_first {
            click(&v, cx, on);
        }
        ok(&v, cx);
        assert_eq!(step(&v, cx, &id)["tangent"], json!(true));
        assert!(v.read_with(cx, |v, _| v.issues.is_empty()), "no warning");
        let plane = v.read_with(cx, |v, _| v.plane_of(&id)).expect("a plane");
        let out = DVec3::from(at.map(f64::from)).with_z(0.0).normalize();
        assert!(plane.n.dot(out) > 1.0 - 1e-4, "{} {out}", plane.n);
        assert!((plane.origin.dot(plane.n) - 14.0).abs() < 1e-3, "{}", plane.origin);
        undo(&v, cx);
        assert_eq!(features(&v, cx), was);
    }
}
