use gpui::TestAppContext;
use serde_json::json;

use super::*;
use crate::shell::test_app::{open_shell, wait};

fn kept(steps: &[(&str, &str, i64)]) -> Vec<(String, String, Value)> {
    steps.iter().map(|(id, kind, d)| (id.to_string(), kind.to_string(), json!(d))).collect()
}

/// What the window shows as each step is met, one after the other.
fn story() -> Vec<(At, Facts)> {
    let none = Facts::default();
    let sketching = Facts { sketching: true, ..none.clone() };
    let flat = Facts { kept: kept(&[("f1", "sketch", 0)]), ..none.clone() };
    let solid = Facts { kept: kept(&[("f1", "sketch", 0), ("f2", "extrude", 25)]), bodies: 1, ..none.clone() };
    let with = |extra: &str, d: i64| {
        let mut steps = vec![("f1", "sketch", 0), ("f2", "extrude", d), ("f3", "fillet", 0)];
        steps.extend((extra == "hole").then_some(("f4", "hole", 0)));
        Facts { kept: kept(&steps), bodies: 1, ..Facts::default() }
    };
    vec![
        (At::Sketch, Facts { picking_plane: true, ..none.clone() }),
        (At::Plane, sketching.clone()),
        (At::Line, Facts { tool: "line".into(), ..sketching.clone() }),
        (At::Draw, Facts { lines: 6, regions: 1, ..sketching }),
        (At::Finish, flat.clone()),
        (At::Extrude, Facts { tool: "extrude".into(), ..flat }),
        (At::Depth, solid.clone()),
        (At::Fillet, Facts { tool: "fillet".into(), ..solid }),
        (At::Edge, with("", 25)),
        (At::Hole, Facts { tool: "hole".into(), ..with("", 25) }),
        (At::Place, with("hole", 25)),
        (At::Edit, with("hole", 30)),
        (At::Export, Facts { exporting: true, ..with("hole", 30) }),
    ]
}

#[test]
fn each_step_ends_on_its_own_condition_and_not_before() {
    let story = story();
    let was = json!(25);
    assert_eq!(story.iter().map(|(a, _)| *a).chain([At::Done]).collect::<Vec<_>>(), STEPS);
    let mut before = Facts::default();
    for (at, now) in story {
        assert!(!at.done(&before, Some(&was)), "{at:?} is still to do");
        assert!(at.done(&now, Some(&was)), "{at:?} is met");
        before = now;
    }
    assert!(!At::Done.done(&before, None), "the last step ends on Next");
}

fn at(cx: &App) -> Option<i64> {
    cx.try_global::<Guide>()?.tour.as_ref().map(|t| t.step.step)
}

#[gpui::test]
fn it_runs_in_a_document_of_its_own_and_ends_when_another_opens(app: &mut TestAppContext) {
    let Some((files, vp, shell, cx)) = open_shell(app, None) else { return };
    cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(1100.)));
    cx.update(|_, cx| install(cx));
    let run = |cx: &mut gpui::VisualTestContext, id: &'static str| {
        cx.update(|window, cx| crate::commands::run(id, window, cx));
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };

    let mut mine = crate::files::new_document();
    mine.insert("features".into(), json!([{"id": "f1", "type": "box", "length": 9, "width": 9, "height": 9}]));
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| {
            let whole = move |d: &mut fundacad_client::Doc| {
                *d = mine.clone();
                Ok(())
            };
            v.edit_step(None, None, whole, cx).unwrap()
        })
    });
    cx.run_until_parked();
    run(cx, "first-bracket");
    assert!(cx.update(|_, cx| overlay::asking(cx)).is_some(), "unsaved work is asked about first");
    cx.update(|window, cx| overlay::press(window, cx, "escape"));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| at(cx)), None);
    assert_eq!(cx.update(|_, cx| vp.read(cx).doc().unwrap()["features"].as_array().unwrap().len()), 1);

    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    cx.run_until_parked();
    cx.update(|_, cx| start(&vp, cx));
    run(cx, "fit");
    assert_eq!(cx.update(|_, cx| at(cx)), Some(1));
    run(cx, "sketch");
    wait("the plane step", cx, |cx| at(cx) == Some(2));
    cx.update(|_, cx| next(cx));
    run(cx, "fit");
    assert_eq!(cx.update(|_, cx| at(cx)), Some(3), "Next goes on without the step being done");

    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    run(cx, "fit");
    assert_eq!(cx.update(|_, cx| at(cx)), None);
    let said = cx.update(|_, cx| overlay::toasts(cx));
    assert!(said.iter().any(|s| *s == t("tour.bracket.opened")), "{said:?}");
    drop((files, shell));
}
