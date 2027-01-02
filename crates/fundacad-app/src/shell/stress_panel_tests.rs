use std::sync::Arc;

use fundacad_client::{Body, Doc};
use gpui::{AppContext as _, TestAppContext, VisualTestContext};
use serde_json::json;

use super::{field_live, same_setup, shown_num, typed_num, verdict, FaceSet, Key, Ran, Setup, StressPanel};
use crate::shell::regions::tests::with_bodies;
use crate::viewport::Viewport;

#[test]
fn a_number_field_reads_the_language_decimal_mark_and_refuses_the_rest() {
    assert_eq!(typed_num(" 1,5 ", ','), 1.5);
    assert_eq!(typed_num("-2.5", '.'), -2.5);
    assert!(typed_num("", '.').is_nan());
    assert!(typed_num("abc", '.').is_nan());
    assert!(typed_num("inf", '.').is_nan());
    assert_eq!(shown_num(0.35, ','), "0,35");
    assert_eq!(shown_num(f64::NAN, '.'), "");
}

#[test]
fn a_removed_load_takes_its_fields_with_it() {
    let mut s = Setup::new(Some("body1".into()));
    s.add_load();
    assert!(field_live(&Key::Force(2), &s));
    s.remove_load(2);
    assert!(!field_live(&Key::Force(2), &s));
    assert!(!field_live(&Key::Custom(2, 1), &s));
    assert!(field_live(&Key::Force(1), &s));
    assert!(field_live(&Key::E, &s));
}

#[test]
fn a_blank_field_the_run_did_not_need_is_no_change() {
    let mut a = Setup::new(Some("body1".into()));
    a.custom.e = f64::NAN;
    let mut b = a.clone();
    assert!(same_setup(&a, &b));
    b.loads[0].force = 50.;
    assert!(!same_setup(&a, &b));
}

/// A square plate whose one face looks along +Z, or away from it once its far edge is lifted by `rise`.
fn plate(rise: f32) -> Body {
    Body {
        id: "body1".into(),
        positions: vec![0., 0., 5., 10., 0., 5., 10., 10., 5. + rise, 0., 10., 5. + rise],
        indices: vec![0, 1, 2, 0, 2, 3],
        face_ids: vec![4, 4],
        ..Body::default()
    }
}

/// The load of the default direction on a face whose saved selector says nothing of how it faces.
fn studied() -> Doc {
    let mut s = Setup::new(Some("body1".into()));
    s.layers.on = false;
    s.supports[0].faces = FaceSet::of_selectors(vec![json!({"kind": "face", "by": "normal", "dir": [0, 0, -1]})]);
    s.loads[0].faces =
        FaceSet::of_selectors(vec![json!({"kind": "face", "by": "nearest", "point": [5, 5, 5], "body": "body1"})]);
    let mut d = crate::files::new_document();
    d.insert("stress".into(), s.to_study());
    d
}

#[test]
fn a_force_into_a_face_follows_the_face_as_built_from_the_study_read_back_to_a_changed_model() {
    let mut app = TestAppContext::single();
    let Some((v, _, cx)) = with_bodies(&mut app, studied(), vec![plate(0.)]) else { return };
    let p = cx.update(|w, cx| cx.new(|cx| StressPanel::new(v.clone(), w, cx)));
    let force = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| p.read(cx).setup.as_ref().unwrap().request().map(|r| r["loads"][0]["force"].clone()))
    };
    cx.update(|_, cx| p.update(cx, |p, cx| p.toggle(cx)));
    assert_eq!(force(cx), Ok(json!([0., 0., -100.])));

    cx.update(|_, cx| v.update(cx, |v, cx| v.put_bodies(vec![Arc::new(plate(10.))], cx)));
    cx.run_until_parked();
    let f = force(cx).unwrap();
    let side = 100. / 2_f64.sqrt();
    assert!((f[1].as_f64().unwrap() - side).abs() < 1e-6 && (f[2].as_f64().unwrap() + side).abs() < 1e-6, "{f}");
}

#[test]
fn a_meshs_new_facing_alone_is_no_change_of_the_setup() {
    let mut a = Setup::new(Some("body1".into()));
    a.loads[0].faces = FaceSet { selectors: vec![json!({"by": "nearest"})], facings: vec![Some(([0., 0., 1.], 1.))] };
    let mut b = a.clone();
    b.loads[0].faces.facings = vec![Some(([0., 0., 1.01], 1.01))];
    assert!(same_setup(&a, &b));
}

#[gpui::test]
fn a_window_closed_right_after_a_change_of_the_study_asks_to_save(app: &mut TestAppContext) {
    let Some((files, _, cx)) = crate::shell::test_app::open(app, None) else { return };
    cx.update(|_, cx| {
        super::with_panel(cx, |p, cx| {
            p.toggle(cx);
            p.edit(|s| s.gravity.on = !s.gravity.on, cx);
        })
    });
    assert!(!cx.update(|window, cx| crate::files::should_close(&files, window, cx)));
    cx.run_until_parked();
    assert!(cx.update(|_, cx| crate::overlay::asking(cx)).is_some());
}

#[test]
fn what_the_engine_says_of_a_load_names_the_row_it_has_in_the_panel() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    let p = cx.update(|w, cx| cx.new(|cx| StressPanel::new(v, w, cx)));
    let mut s = Setup::new(Some("body1".into()));
    s.gravity.on = true;
    s.add_load();
    s.loads[1].force = 50.;
    let ran = || Ran { setup: s.clone(), model: json!(null) };
    let said = "load 1 (loads[0]) is only on fixed faces, it does nothing";
    cx.update(|_, cx| {
        p.update(cx, |p, cx| {
            p.answered(Ok(json!({"warnings": [said]}).as_object().unwrap().clone()), ran(), &[], cx);
            let shown = verdict::plain_warning(&p.result.as_ref().unwrap().warnings[0], true);
            assert!(shown.starts_with("Load 2 is only on fixed faces"), "{shown}");
            let error = json!({"error": {"message": "spot 1 of load 1 (loads[0]) touches nothing"}});
            p.answered(Ok(error.as_object().unwrap().clone()), ran(), &[], cx);
            assert_eq!(p.error.as_deref(), Some("Spot 1 of Load 2 touches nothing."));
        })
    });
}

#[test]
fn a_part_too_thin_for_the_usual_mesh_offers_one_run_with_finer_detail() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    let p = cx.update(|w, cx| cx.new(|cx| StressPanel::new(v, w, cx)));
    let refused = |finer: serde_json::Value| {
        let message = "the body could not be meshed, the part is thinner than 0.5 mm, the thinnest wall is about 0.45 mm thick, near (1, 2, 3) mm";
        json!({"error": {"message": message, "finer": finer}}).as_object().unwrap().clone()
    };
    let setup = Setup::new(Some("body1".into()));
    let ran = || Ran { setup: setup.clone(), model: json!(null) };
    cx.update(|_, cx| {
        p.update(cx, |p, cx| {
            p.setup = Some(setup.clone());
            p.answered(Ok(refused(json!(null))), ran(), &[], cx);
            let without = p.error.clone().unwrap();
            assert_eq!(p.finer, None);
            p.answered(Ok(refused(json!({"elements": 90000, "seconds": 120}))), ran(), &[], cx);
            assert_eq!(p.finer, Some(120.));
            assert_ne!(p.error.as_ref(), Some(&without), "the button is the fix, not a thicker wall");
            p.edit(|s| s.gravity.on = true, cx);
            assert_eq!((p.finer, p.error.as_ref()), (None, None), "its time was for the setup that ran");
        })
    });
    assert_eq!(
        [2., 83., 90., 155.].map(super::finer_label),
        [
            "Run with finer detail (about 10 seconds)",
            "Run with finer detail (about 85 seconds)",
            "Run with finer detail (about 2 min)",
            "Run with finer detail (about 3 min)"
        ]
    );
}
