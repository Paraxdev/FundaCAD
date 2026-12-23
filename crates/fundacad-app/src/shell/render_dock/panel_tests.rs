//! The dock in a window of the whole shell, driven by commands, clicks and keys.

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::materials::mat_library;
use super::{tab_now, Tab};
use crate::shell::test_app;
use crate::viewport::material;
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

#[gpui::test]
fn a_picked_material_and_a_new_one_come_into_view(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    run("materials", cx);
    let shown = |name: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(name).unwrap();
    let library = shown("rd-library", cx);
    let ids = |cx: &VisualTestContext| -> Vec<String> {
        cx.read(|cx| material::library(vp.read(cx).doc()).iter().filter_map(material::id_of).map(Into::into).collect())
    };
    let tile = |id: &str| -> &'static str { format!("rd-mat-{id}").leak() };
    let first = tile(&ids(cx)[2]);
    let before = shown(first, cx);
    click(first, cx);
    assert_eq!(cx.read(|cx| mat_library::picks(cx).keys), [ids(cx)[2].clone()]);
    assert_eq!(shown(first, cx), before, "the tile stays under a double click");
    let (details, apply) = (shown("rd-details", cx), shown("rd-apply", cx));
    assert!(details.top() >= library.top() && details.size.height > gpui::px(200.), "{details:?}");
    assert!(apply.top() >= details.bottom() && apply.bottom() < gpui::px(1000.), "{apply:?}");

    let old = ids(cx);
    let last = tile(old.last().unwrap());
    assert!(shown(last, cx).top() > shown("rd-library", cx).bottom(), "the library's end is scrolled away");
    cx.update(|_, cx| mat_library::add_blank(&vp, cx));
    cx.run_until_parked();
    let new = ids(cx).last().unwrap().clone();
    assert!(!old.contains(&new));
    let (new, library) = (shown(tile(&new), cx), shown("rd-library", cx));
    assert!(new.top() >= library.top() && new.bottom() <= library.bottom(), "{new:?} in {library:?}");
}
