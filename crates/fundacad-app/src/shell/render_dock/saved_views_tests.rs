use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

use crate::shell::test_app;
use crate::viewport::Projection;
use crate::viewport::Viewport;

fn open(app: &mut TestAppContext) -> Option<(Entity<Viewport>, &mut VisualTestContext)> {
    let (_files, vp, cx) = test_app::open(app, None)?;
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(1000.)));
    cx.update(|window, cx| crate::commands::run("render-tab-camera", window, cx));
    cx.run_until_parked();
    Some((vp, cx))
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn names(vp: &Entity<Viewport>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.read(|cx| vp.read(cx).saved_cameras().into_iter().map(|s| s.name).collect())
}

fn shown(vp: &Entity<Viewport>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.read(|cx| vp.read(cx).cameras_shown())
}

#[gpui::test]
fn a_view_is_saved_renamed_by_key_and_deleted_each_in_one_step(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    click("rd-view-save", cx);
    click("rd-view-save", cx);
    assert_eq!(names(&vp, cx), ["View 1", "View 2"]);
    click("rd-view-camera-2", cx);
    cx.simulate_keystrokes("f2");
    assert!(cx.debug_bounds("rd-view-name").is_some());
    cx.simulate_input("Hero");
    cx.simulate_keystrokes("enter");
    assert_eq!(names(&vp, cx), ["View 1", "Hero"]);
    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    assert_eq!(names(&vp, cx), ["View 1"]);
    let undo = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| crate::commands::run("undo", window, cx));
        cx.run_until_parked();
    };
    undo(cx);
    assert_eq!(names(&vp, cx), ["View 1", "Hero"]);
    undo(cx);
    assert_eq!(names(&vp, cx), ["View 1", "View 2"]);
    undo(cx);
    assert_eq!(names(&vp, cx), ["View 1"]);
}

#[gpui::test]
fn a_visit_lends_the_saved_lens_and_leaves_the_settings_alone(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let own = cx.read(|cx| vp.read(cx).display().projection);
    let fov = crate::viewport::stored_fov();
    let other = if own == Projection::Ortho { Projection::Persp } else { Projection::Ortho };
    let put = move |v: &mut Viewport, cx: &mut gpui::Context<Viewport>| {
        let view = serde_json::json!([{ "id": "camera-1", "name": "Low", "target": [1, 2, 3], "yaw": 1.0, "pitch": 0.2,
            "distance": 90.0, "fov": 30, "projection": other.id() }]);
        let edit = move |d: &mut crate::viewport::material::Doc| {
            d.insert("renderCameras".into(), view.clone());
            Ok(())
        };
        v.edit_step(None, None, edit, cx).unwrap();
    };
    cx.update(|_, cx| vp.update(cx, put));
    cx.run_until_parked();
    let changes = cx.read(|cx| vp.read(cx).changes());
    assert!(shown(&vp, cx).is_empty());
    click("rd-view-camera-1", cx);
    assert_eq!(shown(&vp, cx), ["camera-1"]);
    assert_eq!(cx.read(|cx| vp.read(cx).changes()), changes, "a visit is no edit");
    assert_eq!(cx.read(|cx| vp.read(cx).display().projection), other);
    let lens = crate::viewport::fov_y();
    cx.update(|_, cx| vp.update(cx, |v, _| drop(v.thumbnail())));
    assert_eq!(crate::viewport::fov_y(), lens, "a path traced view starts again at the slightest change");
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| {
            let mut d = v.display().clone();
            d.studio.brightness *= 0.5;
            v.set_display(d, cx);
        })
    });
    assert_eq!(crate::viewport::Display::load().projection, own, "the settings keep their own projection");
    assert_eq!(shown(&vp, cx), ["camera-1"]);
    cx.update(|window, cx| crate::commands::run("workspace-model", window, cx));
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| vp.read(cx).display().projection), own);
    assert_eq!(crate::viewport::stored_fov(), fov);
    assert!((crate::viewport::fov_y().to_degrees() - fov).abs() < 1e-3);
}
