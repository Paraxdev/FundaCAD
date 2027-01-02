use glam::Vec3;
use gpui::Modifiers;
use serde_json::json;

use super::{dress, drop_target, face_band, keeps_own, knows, scope_for, whole_body, DropScope};
use crate::viewport::material;
use crate::viewport::pick::Hit;
use crate::viewport::renderer::WHOLE;

fn hit(body: usize, face: u32) -> Hit {
    Hit { body, face, point: Vec3::new(12.5, -3.25, 7.75), normal: Vec3::new(0.6, -0.48, 0.64) }
}

fn starter(i: usize) -> String {
    material::id_of(&material::library(None)[i]).unwrap().to_string()
}

#[test]
fn shift_or_alt_takes_the_whole_body_and_a_plain_drag_aims_at_the_face() {
    let m = |shift, alt, control, platform| Modifiers { shift, alt, control, platform, ..Modifiers::default() };
    let got = [
        scope_for(&m(false, false, false, false)),
        scope_for(&m(true, false, false, false)),
        scope_for(&m(false, true, false, false)),
        scope_for(&m(true, true, false, false)),
        scope_for(&m(false, false, true, false)),
        scope_for(&m(false, false, false, true)),
    ];
    use DropScope::{Body, Face};
    assert_eq!(got, [Face, Body, Body, Body, Face, Face]);
}

#[test]
fn a_drop_aims_at_the_face_or_the_whole_body_and_at_nothing_on_a_miss() {
    assert_eq!(drop_target(None, DropScope::Face), None);
    assert_eq!(drop_target(None, DropScope::Body), None);
    assert_eq!(drop_target(Some(&hit(3, 7)), DropScope::Face), Some((3, 7)));
    assert_eq!(drop_target(Some(&hit(3, 7)), DropScope::Body), Some((3, WHOLE)));
    assert_eq!(drop_target(Some(&hit(0, 0)), DropScope::Face), Some((0, 0)));
    assert_eq!(drop_target(Some(&hit(41, 2)), DropScope::Body), Some((41, WHOLE)));
}

#[test]
fn a_body_drop_dresses_only_the_body_it_lands_on() {
    let (a, b) = (starter(0), starter(1));
    let mut d = json!({}).as_object().unwrap().clone();
    material::assign(&mut d, &["b2".into()], Some(&b));
    assert!(dress(&mut d, "b1", None, &a));
    assert_eq!(material::body_material(&d, "b1"), Some(a.clone()));
    assert_eq!(material::body_material(&d, "b2"), Some(b.clone()));
    assert_eq!(material::body_material(&d, "b3"), None);
    assert!(dress(&mut d, "b2", None, &a));
    assert_eq!([material::body_material(&d, "b1"), material::body_material(&d, "b2")], [Some(a.clone()), Some(a)]);
    assert!(d.get(material::FACE_KEY).is_none());
}

#[test]
fn a_face_drop_dresses_that_face_and_leaves_the_body_and_its_other_faces() {
    let (a, b) = (starter(3), starter(5));
    let mut d = json!({}).as_object().unwrap().clone();
    material::assign(&mut d, &["b4".into()], Some(&b));
    assert!(dress(&mut d, "b4", Some(&[6]), &a));
    assert_eq!(material::face_material(&d, "b4", 6), Some(a.clone()));
    assert_eq!(material::face_material(&d, "b4", 7), None);
    assert_eq!(material::face_material(&d, "b9", 6), None);
    assert_eq!(material::body_material(&d, "b4"), Some(b.clone()));
    assert!(dress(&mut d, "b4", None, &a));
    assert_eq!(material::face_material(&d, "b4", 6), Some(a), "a body drop keeps the face's own material");
}

#[test]
fn a_face_drop_takes_the_whole_band_the_face_is_in() {
    let fields = json!({"faceCount": 12, "faceBands": [[9, 3, 7], [1, 2]]});
    let fields = fields.as_object().unwrap();
    assert_eq!(face_band(fields, 7), [3, 7, 9]);
    assert_eq!(face_band(fields, 2), [1, 2]);
    assert_eq!(face_band(fields, 5), [5], "a face in no band is taken alone");
    let a = starter(4);
    let mut d = json!({}).as_object().unwrap().clone();
    assert!(dress(&mut d, "b6", Some(&face_band(fields, 3)), &a));
    assert_eq!(d[material::FACE_KEY], json!({"b6#3": a, "b6#7": a, "b6#9": a}));
}

#[test]
fn a_band_reaching_past_the_body_or_of_one_face_is_ignored() {
    let past = json!({"faceCount": 8, "faceBands": [[2, 8], [4]]});
    assert_eq!(face_band(past.as_object().unwrap(), 2), [2]);
    assert_eq!(face_band(past.as_object().unwrap(), 4), [4]);
    let inside = json!({"faceCount": 9, "faceBands": [[2, 8]]});
    assert_eq!(face_band(inside.as_object().unwrap(), 8), [2, 8]);
    assert_eq!(face_band(json!({}).as_object().unwrap(), 6), [6]);
}

#[test]
fn a_material_missing_from_the_library_writes_nothing() {
    let a = starter(2);
    let mut d = json!({}).as_object().unwrap().clone();
    material::assign(&mut d, &["b1".into()], Some(&a));
    let before = d.clone();
    assert!(!knows(&d, "m-gone"));
    assert!(knows(&d, &a));
    assert!(!dress(&mut d, "b1", None, "m-gone"));
    assert!(!dress(&mut d, "b7", None, ""));
    assert!(!dress(&mut d, "b1", Some(&[4]), "m-gone"));
    assert_eq!(d, before);
}

mod window {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{
        div, point, px, AppContext as _, Context, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
        ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, TestAppContext, VisualTestContext,
        Window,
    };

    use super::super::{ghost, in_flight, install, MaterialCarried};
    use crate::viewport::Viewport;

    type Got = Rc<RefCell<Vec<String>>>;

    struct Bench(Got);

    struct Other;

    impl Render for Other {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size(px(10.))
        }
    }

    impl Render for Bench {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let got = self.0.clone();
            let carried = MaterialCarried { id: "m-brass".into(), name: "Brass".into(), color: 0xb5a642 };
            div()
                .size_full()
                .child(
                    div()
                        .id("tile")
                        .absolute()
                        .left(px(20.))
                        .top(px(30.))
                        .size(px(60.))
                        .on_drag(carried, |c, _, _, cx| ghost(c, cx)),
                )
                .child(
                    div()
                        .id("other")
                        .absolute()
                        .left(px(20.))
                        .top(px(130.))
                        .size(px(60.))
                        .on_drag(Other, |_, _, _, cx| cx.new(|_| Other)),
                )
                .child(
                    div()
                        .id("view")
                        .absolute()
                        .left(px(200.))
                        .top(px(40.))
                        .w(px(300.))
                        .h(px(220.))
                        .on_drop(move |c: &MaterialCarried, _, _| got.borrow_mut().push(c.id.clone())),
                )
        }
    }

    fn bench(app: &mut TestAppContext) -> (Got, &mut VisualTestContext) {
        app.update(|cx| crate::theme::init(crate::theme::Settings::default(), vec![], cx));
        let got = Got::default();
        let b = got.clone();
        let (_view, cx) = app.add_window_view(move |_, _| Bench(b));
        cx.update(|_, cx| {
            let v = cx.new(|_| Viewport::new());
            install(&v, cx);
        });
        cx.run_until_parked();
        (got, cx)
    }

    fn lift(cx: &mut VisualTestContext) {
        let none = Modifiers::default();
        cx.simulate_mouse_down(point(px(43.), px(57.)), MouseButton::Left, none);
        cx.simulate_mouse_move(point(px(120.), px(88.)), MouseButton::Left, none);
        cx.simulate_mouse_move(point(px(311.), px(147.)), MouseButton::Left, none);
    }

    #[test]
    fn a_tile_dropped_on_the_view_hands_it_the_material() {
        let mut app = TestAppContext::single();
        let (got, cx) = bench(&mut app);
        lift(cx);
        assert!(cx.update(|_, cx| cx.has_active_drag()));
        cx.simulate_mouse_up(point(px(311.), px(147.)), MouseButton::Left, Modifiers::default());
        assert_eq!(*got.borrow(), ["m-brass"]);
        assert!(!cx.update(|_, cx| cx.has_active_drag()));
        assert!(!in_flight());
    }

    #[test]
    fn a_press_that_does_not_move_starts_no_drag() {
        let mut app = TestAppContext::single();
        let (got, cx) = bench(&mut app);
        let none = Modifiers::default();
        cx.simulate_mouse_down(point(px(43.), px(57.)), MouseButton::Left, none);
        cx.simulate_mouse_move(point(px(44.), px(58.)), MouseButton::Left, none);
        assert!(!cx.update(|_, cx| cx.has_active_drag()));
        cx.simulate_mouse_up(point(px(44.), px(58.)), MouseButton::Left, none);
        assert!(got.borrow().is_empty());
    }

    #[test]
    fn a_drop_outside_the_view_hands_over_nothing() {
        let mut app = TestAppContext::single();
        let (got, cx) = bench(&mut app);
        lift(cx);
        let none = Modifiers::default();
        cx.simulate_mouse_move(point(px(140.), px(290.)), MouseButton::Left, none);
        cx.simulate_mouse_up(point(px(140.), px(290.)), MouseButton::Left, none);
        assert!(got.borrow().is_empty());
        assert!(!cx.update(|_, cx| cx.has_active_drag()));
    }

    #[test]
    fn escape_drops_the_drag_and_a_later_release_on_the_view_does_nothing() {
        let mut app = TestAppContext::single();
        let (got, cx) = bench(&mut app);
        lift(cx);
        assert!(in_flight());
        cx.simulate_keystrokes("escape");
        assert!(!cx.update(|_, cx| cx.has_active_drag()));
        cx.simulate_mouse_up(point(px(311.), px(147.)), MouseButton::Left, Modifiers::default());
        assert!(got.borrow().is_empty());
    }

    #[test]
    fn escape_leaves_a_drag_that_carries_no_material_running() {
        let mut app = TestAppContext::single();
        let (_, cx) = bench(&mut app);
        let none = Modifiers::default();
        cx.simulate_mouse_down(point(px(47.), px(161.)), MouseButton::Left, none);
        cx.simulate_mouse_move(point(px(133.), px(173.)), MouseButton::Left, none);
        cx.simulate_mouse_move(point(px(260.), px(187.)), MouseButton::Left, none);
        assert!(cx.update(|_, cx| cx.has_active_drag()));
        assert!(!in_flight());
        cx.simulate_keystrokes("escape");
        assert!(cx.update(|_, cx| cx.has_active_drag()));
        cx.simulate_mouse_up(point(px(260.), px(187.)), MouseButton::Left, none);
    }
}

#[test]
fn the_whole_body_takes_the_material_and_loses_its_faces_own_ones() {
    let (a, b) = (starter(3), starter(5));
    let mut d = json!({}).as_object().unwrap().clone();
    material::assign_faces(&mut d, &[("b4".into(), 6), ("b4".into(), 2), ("b9".into(), 6)], Some(&b));
    whole_body(&mut d, &["b4".into()], "m-gone");
    assert_eq!(material::body_material(&d, "b4"), None);
    assert_eq!(material::face_material(&d, "b4", 6), Some(b.clone()));
    whole_body(&mut d, &["b4".into()], &a);
    assert_eq!(material::body_material(&d, "b4"), Some(a));
    assert_eq!(d[material::FACE_KEY], json!({"b9#6": b}));
}

#[test]
fn a_face_keeps_its_own_only_when_it_differs_from_what_the_body_gets() {
    let (a, b) = (starter(3), starter(5));
    let mut d = json!({}).as_object().unwrap().clone();
    let bodies = ["b4".to_string()];
    let keeps_own = |d: &_, bodies: &[String], id: &str| keeps_own(d, bodies, id, |_, f| f < 7);
    assert!(!keeps_own(&d, &bodies, &a));
    material::assign_faces(&mut d, &[("b4".into(), 6)], Some(&a));
    material::assign_faces(&mut d, &[("b9".into(), 1)], Some(&b));
    assert!(!keeps_own(&d, &bodies, &a));
    assert!(keeps_own(&d, &bodies, &b));
    assert!(keeps_own(&d, &["b9".into()], &a));
    material::assign_faces(&mut d, &[("b2".into(), 7)], Some(&b));
    assert!(!keeps_own(&d, &["b2".into()], &a), "a face the body lost");
}

mod shell {
    use gpui::{
        point, px, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, TestAppContext,
        VisualTestContext,
    };
    use serde_json::{json, Value};

    use super::super::MaterialCarried;
    use super::starter;
    use crate::selection::Pick;
    use crate::shell::test_app::{open, wait};
    use crate::viewport::material;
    use crate::viewport::renderer::WHOLE;
    use crate::viewport::Viewport;
    use fundacad_client::Doc;

    fn show(v: &Entity<Viewport>, feature: Value, cx: &mut VisualTestContext) {
        let mut doc = crate::files::new_document();
        doc.insert(
            "features".into(),
            json!([feature, {"id": "f2", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0,
                             "rx": 10.0, "ry": 20.0, "rz": 35.0}]),
        );
        cx.simulate_resize(gpui::size(px(1440.), px(1000.)));
        cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
        wait("the body", cx, |cx| v.read(cx).shows_model() && v.read(cx).message.is_none());
    }

    fn slanted_box() -> Value {
        json!({"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0})
    }

    fn drop_on(v: &Entity<Viewport>, face: u32, id: &str, cx: &mut VisualTestContext) {
        let carried = MaterialCarried { id: id.into(), name: id.to_string().into(), color: 0x336699 };
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                v.material_aim = Some((0, face));
                v.material_drop(&carried, cx);
            })
        });
        cx.run_until_parked();
    }

    fn toasts(cx: &mut VisualTestContext) -> Vec<String> {
        cx.update(|_, cx| crate::overlay::toasts(cx)).iter().map(ToString::to_string).collect()
    }

    fn name(id: &str) -> String {
        material::name_of(&material::entry(None, id).unwrap()).to_string()
    }

    /// The body's own material and the faces' own ones.
    fn wears(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> (Option<String>, Value) {
        cx.update(|_, cx| {
            let d = v.read(cx).doc().unwrap();
            let faces = d.get(material::FACE_KEY).cloned().unwrap_or_else(|| json!({}));
            (material::body_material(d, "body1"), faces)
        })
    }

    fn click(selector: &'static str, cx: &mut VisualTestContext) {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is drawn")).center();
        cx.simulate_click(at, Modifiers::none());
        cx.run_until_parked();
    }

    fn double_click(at: Point<Pixels>, cx: &mut VisualTestContext) {
        let (button, modifiers) = (MouseButton::Left, Modifiers::none());
        for click_count in [1, 2] {
            cx.simulate_event(MouseDownEvent { position: at, modifiers, button, click_count, first_mouse: false });
            cx.simulate_event(MouseUpEvent { position: at, modifiers, button, click_count });
            cx.run_until_parked();
        }
    }

    fn undo(cx: &mut VisualTestContext) {
        cx.update(|window, cx| crate::commands::run("undo", window, cx));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_face_drop_says_so_and_whole_body_is_one_undo_step(app: &mut TestAppContext) {
        let Some((_files, v, cx)) = open(app, None) else { return };
        show(&v, slanted_box(), cx);
        let (a, b) = (starter(3), starter(5));
        drop_on(&v, 4, &b, cx);
        drop_on(&v, 2, &a, cx);
        assert_eq!(toasts(cx).last().unwrap(), &format!("{} went on one face", name(&a)));
        let dropped = (None, json!({"body1#2": a, "body1#4": b}));
        assert_eq!(wears(&v, cx), dropped);
        cx.update(|_, cx| crate::overlay::toast(cx, crate::overlay::Toast::info("x")));
        click("toast-action", cx);
        assert_eq!(wears(&v, cx), (Some(a.clone()), json!({})));
        undo(cx);
        assert_eq!(wears(&v, cx), dropped);
    }

    #[gpui::test]
    fn a_body_drop_over_own_faces_offers_to_clear_them(app: &mut TestAppContext) {
        let Some((_files, v, cx)) = open(app, None) else { return };
        show(&v, slanted_box(), cx);
        let (a, b) = (starter(3), starter(5));
        drop_on(&v, WHOLE, &a, cx);
        assert!(toasts(cx).iter().all(|t| !t.contains("faces")), "nothing to say on a clean body");
        drop_on(&v, 2, &b, cx);
        drop_on(&v, WHOLE, &a, cx);
        assert_eq!(toasts(cx).last().unwrap(), "Some faces keep their own material");
        assert_eq!(wears(&v, cx), (Some(a.clone()), json!({"body1#2": b})));
        cx.update(|_, cx| {
            let o = crate::overlay::toasts(cx);
            assert_eq!(o.len(), 2);
        });
        // The newest toast's button is the one drawn last.
        click("toast-action", cx);
        assert_eq!(wears(&v, cx), (Some(a.clone()), json!({})));
        undo(cx);
        assert_eq!(wears(&v, cx), (Some(a), json!({"body1#2": b})));
    }

    fn stale_toast(app: &mut TestAppContext, clear: bool) {
        let Some((_files, v, cx)) = open(app, None) else { return };
        show(&v, slanted_box(), cx);
        let (a, b) = (starter(3), starter(5));
        drop_on(&v, 2, &b, cx);
        if clear {
            drop_on(&v, WHOLE, &a, cx);
        }
        let before = wears(&v, cx);
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                let replace = |d: &mut Doc| {
                    d["features"][0]["length"] = json!(23.5);
                    Ok(())
                };
                v.replace_doc("lid", "Open".into(), replace, cx).unwrap().unwrap();
            });
        });
        wait("the other body", cx, |cx| v.read(cx).has_face("body1", 2) && v.read(cx).message.is_none());
        click("toast-action", cx);
        assert_eq!(wears(&v, cx), before);
    }

    #[gpui::test]
    fn whole_body_from_a_toast_stops_at_a_live_replacement(app: &mut TestAppContext) {
        stale_toast(app, false);
    }

    #[gpui::test]
    fn clearing_faces_from_a_toast_stops_at_a_live_replacement(app: &mut TestAppContext) {
        stale_toast(app, true);
    }

    #[gpui::test]
    fn a_body_of_one_face_says_nothing(app: &mut TestAppContext) {
        let Some((_files, v, cx)) = open(app, None) else { return };
        show(&v, json!({"id": "f1", "type": "sphere", "radius": 11.0}), cx);
        let a = starter(3);
        drop_on(&v, 0, &a, cx);
        assert_eq!(wears(&v, cx), (None, json!({"body1#0": a})));
        assert_eq!(toasts(cx), Vec::<String>::new());
    }

    fn pick_face(v: &Entity<Viewport>, face: u32, cx: &mut VisualTestContext) {
        let pick = Pick::Face { body: "body1".into(), face, point: [0.0; 3], normal: [0.0, 0.0, 1.0] };
        cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(vec![pick], cx)));
        cx.run_until_parked();
    }

    fn apply_tile(id: &str, cx: &mut VisualTestContext) {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let at = cx.debug_bounds(format!("rd-mat-{id}").leak()).expect("the tile").center();
        double_click(at, cx);
    }

    #[gpui::test]
    fn picked_faces_are_told_once_and_the_line_switches_to_the_body(app: &mut TestAppContext) {
        let Some((_files, v, cx)) = open(app, None) else { return };
        show(&v, slanted_box(), cx);
        // Tall, so the tiles stay in sight as "In this document" grows over them.
        cx.simulate_resize(gpui::size(px(1440.), px(2400.)));
        cx.update(|window, cx| crate::commands::run("materials", window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("rd-mat-target").is_none(), "nothing picked, no line");
        let (a, b, c) = (starter(0), starter(1), starter(2));
        pick_face(&v, 2, cx);
        apply_tile(&a, cx);
        assert_eq!(wears(&v, cx), (None, json!({"body1#2": a})));
        let once = vec![format!("{} went on one face", name(&a))];
        assert_eq!(toasts(cx), once);
        apply_tile(&b, cx);
        assert_eq!(toasts(cx), once, "once for the selection");
        pick_face(&v, 4, cx);
        apply_tile(&c, cx);
        assert_eq!(toasts(cx).last().unwrap(), &format!("{} went on one face", name(&c)));

        click("rd-mat-to-body", cx);
        assert!(cx.debug_bounds("rd-mat-to-faces").is_some());
        apply_tile(&a, cx);
        assert_eq!(wears(&v, cx), (Some(a.clone()), json!({"body1#2": b, "body1#4": c})));
        assert_eq!(toasts(cx).last().unwrap(), "Some faces keep their own material");

        click("rd-mat-to-faces", cx);
        apply_tile(&b, cx);
        assert_eq!(wears(&v, cx), (Some(a.clone()), json!({"body1#2": b, "body1#4": b})));
        click("rd-mat-to-body", cx);
        pick_face(&v, 3, cx);
        apply_tile(&c, cx);
        assert_eq!(wears(&v, cx), (Some(a), json!({"body1#2": b, "body1#3": c, "body1#4": b})), "a new pick is faces");
    }

    fn write(v: &Entity<Viewport>, f: impl Fn(&mut Doc) + Send + Sync + 'static, cx: &mut VisualTestContext) {
        let write = move |d: &mut Doc| {
            f(d);
            Ok(())
        };
        cx.update(|_, cx| v.update(cx, |v, cx| v.edit(write, cx).unwrap()));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn after_an_undo_whole_body_still_puts_on_the_material_the_message_names(app: &mut TestAppContext) {
        let Some((_files, v, cx)) = open(app, None) else { return };
        let (a, b) = (starter(3), starter(5));
        for on_face in [true, false] {
            show(&v, slanted_box(), cx);
            let own = b.clone();
            write(
                &v,
                move |d| match on_face {
                    true => material::assign_faces(d, &[("body1".into(), 2)], Some(&own)),
                    false => material::assign(d, &["body1".into()], Some(&own)),
                },
                cx,
            );
            let before = wears(&v, cx);
            drop_on(&v, 2, &a, cx);
            undo(cx);
            assert_eq!(wears(&v, cx), before);
            click("toast-action", cx);
            assert_eq!(wears(&v, cx), (Some(a.clone()), json!({})), "older one on the face: {on_face}");
        }
    }

    #[gpui::test]
    fn whole_body_writes_nothing_once_the_body_is_gone(app: &mut TestAppContext) {
        let Some((_files, v, cx)) = open(app, None) else { return };
        show(&v, slanted_box(), cx);
        let a = starter(3);
        drop_on(&v, 2, &a, cx);
        write(&v, |d| drop(d.insert("features".into(), json!([]))), cx);
        wait("no body", cx, |cx| v.read(cx).bodies().is_empty());
        click("toast-action", cx);
        assert_eq!(wears(&v, cx), (None, json!({"body1#2": a})));
        undo(cx);
        wait("the body", cx, |cx| !v.read(cx).bodies().is_empty());
    }

    #[gpui::test]
    fn a_face_the_body_no_longer_has_keeps_nothing(app: &mut TestAppContext) {
        let Some((_files, v, cx)) = open(app, None) else { return };
        show(&v, slanted_box(), cx);
        let (a, b) = (starter(3), starter(5));
        let far = b.clone();
        write(&v, move |d| material::assign_faces(d, &[("body1".into(), 6)], Some(&far)), cx);
        drop_on(&v, WHOLE, &a, cx);
        assert_eq!(toasts(cx), Vec::<String>::new());
        write(&v, move |d| material::assign_faces(d, &[("body1".into(), 5)], Some(&b)), cx);
        drop_on(&v, WHOLE, &a, cx);
        assert_eq!(toasts(cx), ["Some faces keep their own material"]);
    }

    #[gpui::test]
    fn the_fields_say_what_else_wears_the_material_they_change(app: &mut TestAppContext) {
        let Some((_files, v, cx)) = open(app, None) else { return };
        show(&v, slanted_box(), cx);
        cx.simulate_resize(gpui::size(px(1440.), px(2400.)));
        cx.update(|window, cx| crate::commands::run("materials", window, cx));
        let a = starter(3);
        let on = a.clone();
        write(&v, move |d| material::assign(d, &["body1".into()], Some(&on)), cx);
        pick_face(&v, 2, cx);
        let shown = |s: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            cx.debug_bounds(s).is_some()
        };
        assert!(shown("rd-mat-to-body", cx), "the line says Face");
        assert!(shown("rd-mat-reach-1-0", cx), "the fields say the body changes");

        let entry = |cx: &mut VisualTestContext| cx.update(|_, cx| material::entry(v.read(cx).doc(), &a));
        let before = entry(cx);
        let r = cx.debug_bounds("rd-details").unwrap();
        let mut y = r.top() + px(40.);
        while y < r.bottom() && entry(cx) == before {
            cx.simulate_click(point(r.left() + r.size.width * 0.55, y), Modifiers::none());
            cx.run_until_parked();
            y += px(6.);
        }
        assert_ne!(entry(cx), before, "a slider was hit");
        assert_eq!(wears(&v, cx), (Some(a.clone()), json!({})), "the shared material changed, not the face");

        click("rd-mat-to-body", cx);
        assert!(!shown("rd-mat-reach-1-0", cx), "the whole body is the target and nothing else wears it");

        click("rd-mat-to-faces", cx);
        let (on, own) = (starter(5), a.clone());
        write(
            &v,
            move |d| {
                material::assign(d, &["body1".into()], Some(&on));
                material::assign_faces(d, &[("body1".into(), 2)], Some(&own));
            },
            cx,
        );
        assert!(!shown("rd-mat-reach-0-1", cx), "only the picked face wears it");
        let own = a.clone();
        write(&v, move |d| material::assign_faces(d, &[("body1".into(), 4)], Some(&own)), cx);
        assert!(shown("rd-mat-reach-0-2", cx), "another face wears it too");
    }

    #[gpui::test]
    fn the_ghost_and_the_aim_follow_shift_with_the_pointer_at_rest(app: &mut TestAppContext) {
        let Some((_files, v, cx)) = open(app, None) else { return };
        show(&v, slanted_box(), cx);
        cx.update(|window, cx| crate::commands::run("materials", window, cx));
        cx.run_until_parked();
        let tile = cx.debug_bounds(format!("rd-mat-{}", starter(0)).leak()).expect("the tile").center();
        let view = cx.update(|_, cx| v.read(cx).win.bounds);
        let over = view.center();
        let held = |cx: &mut VisualTestContext| {
            for _ in 0..3 {
                cx.executor().advance_clock(std::time::Duration::from_millis(50));
                cx.run_until_parked();
            }
            let aim = cx.update(|_, cx| v.read(cx).material_aim.map(|a| a.1 == WHOLE));
            let chip = [cx.debug_bounds("material-ghost-face"), cx.debug_bounds("material-ghost-body")];
            (aim, chip.map(|c| c.is_some()))
        };
        let none = Modifiers::none();
        cx.simulate_mouse_down(tile, MouseButton::Left, none);
        cx.simulate_mouse_move(tile + point(px(-40.), px(0.)), MouseButton::Left, none);
        cx.simulate_mouse_move(over, MouseButton::Left, none);
        cx.simulate_mouse_move(over + point(px(1.), px(1.)), MouseButton::Left, none);
        assert_eq!(held(cx), (Some(false), [true, false]));
        cx.simulate_modifiers_change(Modifiers::shift());
        assert_eq!(held(cx), (Some(true), [false, true]));
        cx.simulate_modifiers_change(none);
        assert_eq!(held(cx), (Some(false), [true, false]));
        cx.simulate_mouse_up(over, MouseButton::Left, none);
    }
}
