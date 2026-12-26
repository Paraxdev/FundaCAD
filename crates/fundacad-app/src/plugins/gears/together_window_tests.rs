//! The three tools' parts together in one document, through a saved file and back, with a real engine.

use gpui::TestAppContext;
use serde_json::{json, Value};

use super::window_tests::{built, doc, issue, open_file, put, run, steps, type_in};
use crate::shell::test_app::wait;

#[gpui::test]
fn a_gear_pair_a_pulley_and_a_bearing_outlast_a_save_and_take_a_new_tooth_count(app: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("funda-gears-together-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Drive.funda");
    crate::files::write(&path, &crate::files::new_document(), None).unwrap();
    let Some((files, vp, cx)) = open_file(app, Some(path.clone())) else { return };
    wait("the empty file", cx, |cx| vp.read(cx).doc().is_some() && files.read(cx).path().is_some());

    let parts = [
        ("gear", json!({"mate": true, "mateTeeth": 25, "bore": 5, "offsetX": -31.5, "angle": 15}), 2),
        ("belt-pulley", json!({"belt": "HTD3M", "bore": 5, "hubHeight": 6, "offsetY": 48.5, "lift": -2.25}), 3),
        ("printed-bearing", json!({"offsetY": -47.5, "lift": 3.25, "angle": 7}), 6),
    ];
    for (command, more, bodies) in parts {
        run(command, cx);
        put(&vp, more, cx);
        built(&vp, bodies, cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(cx.read(|cx| vp.read(cx).running().is_none()), "{command}");
        assert_eq!(cx.read(|cx| issue(&vp, cx)), None, "{command}");
    }
    let made = steps(&vp, cx);
    let types: Vec<&Value> = made.iter().map(|s| &s["type"]).collect();
    assert_eq!(types, ["gear", "beltPulley", "printedBearing"]);

    run("save", cx);
    wait("the save", cx, |cx| !files.read(cx).dirty());
    run("new", cx);
    wait("an empty document", cx, |cx| {
        let v = vp.read(cx);
        v.body_count() == 0 && v.doc().is_some_and(|d| d["features"] == json!([]))
    });
    cx.update(|window, cx| crate::files::open_recent(files.clone(), path.clone(), window, cx));
    wait("the file again", cx, |cx| vp.read(cx).body_count() == 6);
    built(&vp, 6, cx);
    assert_eq!(steps(&vp, cx), made);
    assert_eq!(cx.read(|cx| issue(&vp, cx)), None);

    let opened = doc(&vp, cx);
    let id = made[0]["id"].as_str().unwrap().to_owned();
    assert!(cx.update(|window, cx| vp.update(cx, |v, cx| v.open_step(&id, window, cx))));
    cx.run_until_parked();
    built(&vp, 6, cx);
    type_in("teeth", "31", cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(cx.read(|cx| vp.read(cx).running().is_none()));
    built(&vp, 6, cx);
    let mut want = made.clone();
    want[0]["teeth"] = json!(31);
    assert_eq!(steps(&vp, cx), want);
    assert_eq!(cx.read(|cx| issue(&vp, cx)), None);
    run("undo", cx);
    built(&vp, 6, cx);
    assert_eq!(doc(&vp, cx), opened);
    std::fs::remove_dir_all(&dir).unwrap();
}
