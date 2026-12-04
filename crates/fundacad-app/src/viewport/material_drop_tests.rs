use glam::Vec3;
use gpui::Modifiers;
use serde_json::json;

use super::{dress, drop_target, face_band, knows, scope_for, DropScope};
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
