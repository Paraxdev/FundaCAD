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
    assert_eq!(shown("rd-library", cx), library, "so do the tiles at its lower edge");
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

#[gpui::test]
fn delete_takes_the_materials_picked_until_the_view_is_clicked(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let mut doc = crate::files::new_document();
    let light = serde_json::json!([{"id": "light1", "kind": "point", "position": [40.0, -25.0, 60.0]}]);
    doc.insert("renderLights".into(), light);
    let own = |id: &str| serde_json::json!({"id": id, "name": id, "color": "#336699"});
    doc.insert("materials".into(), serde_json::json!([own("m-a"), own("m-b"), own("m-c"), own("m-d")]));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    run("materials", cx);
    cx.update(|_, cx| vp.update(cx, |v, cx| v.select_light(Some("light1".into()), cx)));
    let left = |cx: &VisualTestContext| -> (Vec<String>, usize) {
        cx.read(|cx| {
            let d = vp.read(cx).doc().unwrap();
            let ids = material::library(Some(d)).iter().filter_map(material::id_of).map(Into::into).collect();
            (ids, d.get("renderLights").and_then(|l| l.as_array()).map_or(0, Vec::len))
        })
    };
    click("rd-mat-m-a", cx);
    let at = cx.debug_bounds("rd-mat-m-c").unwrap().center();
    cx.simulate_click(at, if cfg!(target_os = "macos") { Modifiers::command() } else { Modifiers::control() });
    cx.run_until_parked();
    for _ in 0..3 {
        cx.simulate_keystrokes("delete");
        cx.run_until_parked();
        assert_eq!(left(cx), (vec!["m-b".into(), "m-d".into()], 1), "the selected light stays, also from a held key");
    }
    let at = cx.debug_bounds("rd-mat-m-b").unwrap().center();
    cx.update(|window, cx| window.blur(cx));
    cx.simulate_mouse_down(at, gpui::MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, gpui::MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    assert_eq!(left(cx), (vec!["m-d".into()], 1));

    click("rd-mat-m-d", cx);
    let library = cx.debug_bounds("rd-library").unwrap();
    cx.simulate_click(library.origin - gpui::point(gpui::px(300.), gpui::px(-300.)), Modifiers::none());
    cx.update(|_, cx| vp.update(cx, |v, cx| v.select_light(Some("light1".into()), cx)));
    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    assert_eq!(left(cx), (vec!["m-d".into()], 0), "the light goes once the view has the keys");
}

#[gpui::test]
fn a_right_click_elsewhere_keeps_the_name_being_typed(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let mut doc = crate::files::new_document();
    let own = |id: &str| serde_json::json!({"id": id, "name": id, "color": "#336699"});
    doc.insert("materials".into(), serde_json::json!([own("m-a"), own("m-b")]));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    run("materials", cx);
    click("rd-mat-m-a", cx);
    let input = cx.read(|cx| mat_library::name_input("m-a", cx)).unwrap();
    cx.update(|window, cx| {
        input.update(cx, |s, cx| {
            s.focus(window, cx);
            s.set_value("Brushed steel", window, cx);
        })
    });
    let at = cx.debug_bounds("rd-mat-m-b").unwrap().center();
    cx.simulate_mouse_down(at, gpui::MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, gpui::MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    let names: Vec<String> =
        cx.read(|cx| material::library(vp.read(cx).doc()).iter().map(|m| material::name_of(m).to_string()).collect());
    assert_eq!(names, ["Brushed steel", "m-b"]);
}

#[gpui::test]
fn the_keys_come_back_when_the_library_leaves_with_the_focus(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    run("materials", cx);
    let first = material::library(None).first().and_then(material::id_of).map(|id| format!("rd-mat-{id}")).unwrap();
    click(first.leak(), cx);
    assert!(cx.update(|window, cx| mat_library::has_focus(window, cx)));
    run("render-tab-camera", cx);
    assert!(!cx.update(|window, cx| mat_library::has_focus(window, cx)));
    run("materials", cx);
    assert_eq!(cx.read(tab_now), Tab::Material);
}
