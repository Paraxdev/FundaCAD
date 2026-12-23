//! The dock in a window of the whole shell, driven by commands, clicks and keys.

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::{tab_now, Tab};
use crate::shell::test_app;
use crate::viewport::panorama::{self, DocEnv, Pano};
use crate::viewport::studio::Workspace;
use crate::viewport::Viewport;

fn open(app: &mut TestAppContext) -> Option<(Entity<Viewport>, &mut VisualTestContext)> {
    let (_files, vp, cx) = test_app::open(app, None)?;
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(1000.)));
    Some((vp, cx))
}

fn run(command: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::commands::run(command, window, cx));
    cx.run_until_parked();
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn materials_lands_on_the_material_tab_from_any_other(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    for before in ["workspace-model", "render-tab-camera"] {
        run(before, cx);
        run("materials", cx);
        assert_eq!(cx.read(tab_now), Tab::Material);
        assert_eq!(cx.read(|cx| vp.read(cx).display().workspace), Workspace::Render);
    }
}

#[gpui::test]
fn an_imported_panorama_ends_the_aim_and_takes_its_controls_away(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    // Tall enough that the whole tab shows without scrolling.
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(2400.)));
    run("render-tab-environment", cx);
    click("rd-key-aim", cx);
    assert!(cx.read(|cx| vp.read(cx).key_aiming()));
    let hash = "5a11".repeat(16);
    panorama::hold(panorama::id_of(&hash), Pano { width: 2, height: 1, rgb: vec![[0.7, 0.8, 0.9]; 2] });
    let env = DocEnv { hash, name: "sky.hdr".into(), turn: 40.0, exposure: 0.5, saved: None, behind: None };
    let light = |env: Option<DocEnv>, cx: &mut VisualTestContext| {
        cx.update(|_, cx| vp.update(cx, |v, cx| v.set_env(env, Some((2, 1)), None, cx)).unwrap());
        // Twice, the dock is drawn before the view takes the panorama in.
        for _ in 0..2 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
    };
    light(Some(env), cx);
    assert!(cx.read(|cx| vp.read(cx).lit_by_panorama()));
    assert!(!cx.read(|cx| vp.read(cx).key_aiming()));
    assert!(cx.debug_bounds("rd-key-aim").is_none());
    let shadows = cx.read(|cx| vp.read(cx).display().studio.shadows);
    click("rd-shadows", cx);
    assert_eq!(cx.read(|cx| vp.read(cx).display().studio.shadows), !shadows, "Shadows stays usable");
    light(None, cx);
    assert!(cx.debug_bounds("rd-key-aim").is_some());
}
