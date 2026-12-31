//! The dock in a window of the whole shell, driven by commands, clicks and keys.

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::materials::mat_library;
use super::{tab_now, Tab};
use crate::shell::test_app;
use crate::viewport::material;
use crate::viewport::material_groups as groups;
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

/// A point in the top of a tile, which is in sight also where the library's edge cuts its picture.
fn tile_top(name: &'static str, cx: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
    let tile = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn"));
    tile.origin + gpui::point(gpui::px(20.), gpui::px(12.))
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
fn the_environment_tab_says_when_realtime_leaves_lights_out(app: &mut TestAppContext) {
    use crate::viewport::lights::{put, Kind, Light};
    use crate::viewport::studio_lamps::MAX;
    let Some((vp, cx)) = open(app) else { return };
    // Tall enough that the whole tab shows without scrolling.
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(2400.)));
    for (many, said) in [(MAX, false), (MAX + 1, true)] {
        let mut doc = crate::files::new_document();
        (0..many).for_each(|i| put(&mut doc, &Light::new(Kind::Point, &format!("light{i}"), "")));
        cx.update(|_, cx| {
            vp.update(cx, |v, cx| {
                v.open_doc(doc, cx).unwrap();
                v.ignore_builds();
            })
        });
        run("render-tab-environment", cx);
        assert_eq!(cx.debug_bounds("rd-section-items.folder.lights").is_some(), said, "{many}");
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
    let ids = |cx: &VisualTestContext| -> Vec<String> {
        cx.read(|cx| material::library(vp.read(cx).doc()).iter().filter_map(material::id_of).map(Into::into).collect())
    };
    let tile = |id: &str| -> &'static str { format!("rd-mat-{id}").leak() };
    let first = tile(&ids(cx)[2]);
    let tall = shown("rd-library", cx);
    let at = tile_top(first, cx);
    for click_count in [1, 2] {
        let (button, position, modifiers) = (gpui::MouseButton::Left, at, Modifiers::none());
        cx.simulate_event(gpui::MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
        cx.simulate_event(gpui::MouseUpEvent { button, position, modifiers, click_count });
        cx.run_until_parked();
        let picked = cx.read(|cx| mat_library::picks(cx).keys);
        assert_eq!(picked, [ids(cx)[2].clone()], "press {click_count}");
    }
    let (library, picked) = (shown("rd-library", cx), shown(first, cx));
    assert!(library.bottom() < tall.bottom(), "the fields take their room from the library");
    let picture = picked.top() + gpui::px(super::materials::mat_tiles::TILE_PICTURE);
    assert!(picked.top() >= library.top() && picture <= library.bottom(), "{picked:?} in {library:?}");
    let (details, apply) = (shown("rd-details", cx), shown("rd-apply", cx));
    assert!(details.top() >= library.top() && details.size.height > gpui::px(200.), "{details:?}");
    assert!(apply.top() >= details.bottom() && apply.bottom() < gpui::px(1000.), "{apply:?}");

    let old = ids(cx);
    let metals = cx.read(|cx| groups::members(&material::library(vp.read(cx).doc()), Some("metal")));
    let last = tile(metals.last().unwrap());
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
    let at = tile_top("rd-mat-m-c", cx);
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
fn a_typed_name_is_kept_as_one_step_however_the_field_is_left_and_esc_drops_it(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let mut doc = crate::files::new_document();
    let own = |id: &str| serde_json::json!({"id": id, "name": id, "color": "#336699"});
    doc.insert("materials".into(), serde_json::json!([own("m-a"), own("m-b")]));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    run("materials", cx);
    let names = |cx: &mut VisualTestContext| -> Vec<String> {
        redraw(cx);
        cx.read(|cx| material::library(vp.read(cx).doc()).iter().map(|m| material::name_of(m).to_string()).collect())
    };
    let ways = ["enter", "tab", "shift-tab", "rd-mat-m-b", "rd-mat-look", "rd-mat-search", "gone", "picked", "escape"];
    for way in ways {
        cx.update(|_, cx| mat_library::set_picks(mat_library::only("m-a"), cx));
        redraw(cx);
        click("rd-mat-name", cx);
        cx.simulate_keystrokes("end x");
        assert_eq!(names(cx), ["m-a", "m-b"], "{way}: nothing is written while typing");
        match way {
            "gone" => cx.update(|_, cx| mat_library::set_picks(Default::default(), cx)),
            "picked" => cx.update(|_, cx| mat_library::set_picks(mat_library::only("m-b"), cx)),
            _ if way.starts_with("rd-") => click(way, cx),
            _ => cx.simulate_keystrokes(way),
        }
        cx.run_until_parked();
        if way == "escape" {
            assert_eq!(names(cx), ["m-a", "m-b"]);
            let input = cx.read(|cx| mat_library::name_input("m-a", cx)).expect("the material is still picked");
            assert_eq!(cx.read(|cx| input.read(cx).value()), "m-a");
            assert!(cx.debug_bounds("rd-mat-name-shown").is_some(), "Esc leaves the field");
            continue;
        }
        assert_eq!(names(cx), ["m-ax", "m-b"], "{way}");
        run("undo", cx);
        assert_eq!(names(cx), ["m-a", "m-b"], "{way} is one step");
    }
    click("rd-mat-name", cx);
    cx.simulate_keystrokes("end backspace backspace backspace tab");
    assert_eq!(names(cx), ["m-a", "m-b"], "a blank name is not taken");
    let input = cx.read(|cx| mat_library::name_input("m-a", cx)).unwrap();
    assert_eq!(cx.read(|cx| input.read(cx).value()), "m-a");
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

#[gpui::test]
fn another_material_starts_its_fields_at_the_top(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let mut doc = crate::files::new_document();
    let own = |id: &str| serde_json::json!({"id": id, "name": id, "color": "#336699", "transmissionWeight": 0.6, "subsurfaceWeight": 0.4});
    doc.insert("materials".into(), serde_json::json!([own("m-a"), own("m-b")]));
    doc.insert("bodyMaterial".into(), serde_json::json!({"b1": "m-a", "b2": "m-b"}));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    run("materials", cx);
    let offset = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.debug_bounds("rd-fields").unwrap().top() - cx.debug_bounds("rd-details").unwrap().top()
    };
    let scroll = |cx: &mut VisualTestContext| {
        let at = cx.debug_bounds("rd-details").unwrap().center();
        cx.simulate_event(gpui::ScrollEvent {
            position: at,
            delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(-90.))),
            ..Default::default()
        });
    };
    let body = |b: &str, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            vp.update(cx, |v, cx| v.set_selection(vec![crate::selection::Pick::Body { body: b.into() }], cx))
        });
    };
    click("rd-mat-m-a", cx);
    let top = offset(cx);
    scroll(cx);
    assert!(offset(cx) < top, "the fields scroll");
    click("rd-mat-m-b", cx);
    assert_eq!(offset(cx), top, "picked in the library");
    scroll(cx);
    assert!(offset(cx) < top);
    click("rd-mat-m-b", cx);
    body("b1", cx);
    assert_eq!(offset(cx), top, "picked through a body");
    scroll(cx);
    let held = offset(cx);
    body("b2", cx);
    assert_eq!(offset(cx), top, "and through the next body, from {held:?}");
}

const LANGUAGES: [&str; 6] = ["en", "de", "es", "fr", "ja", "zh-CN"];

/// A document whose first material has every section open, worn by a body that is selected.
fn dressed(vp: &Entity<Viewport>, cx: &mut VisualTestContext) {
    let mut doc = crate::files::new_document();
    let full = serde_json::json!({
        "id": "m-a", "name": "Brushed anodised aluminium with a long name", "color": "#336699",
        "transmissionWeight": 0.6, "subsurfaceWeight": 0.4, "clearcoat": 0.5, "emissive": 0.3, "attenuationColor": "#88aacc", "attenuationDistance": 120.0,
        "wearAmount": 0.4, "dirtAmount": 0.3,
        "surfaceGraph": {"nodes": [
            {"id": "n", "type": "noise"},
            {"id": "bsdf", "type": "principled", "in": {"roughness": "n"}},
            {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
        ], "output": "out"}
    });
    doc.insert("materials".into(), serde_json::json!([full, {"id": "m-b", "name": "b", "color": "#336699"}]));
    doc.insert("bodyMaterial".into(), serde_json::json!({"b1": "m-a"}));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    run("materials", cx);
    click("rd-mat-m-a", cx);
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| v.set_selection(vec![crate::selection::Pick::Body { body: "b1".into() }], cx))
    });
    redraw(cx);
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// A key pressed and let go, a focused button acts on the release.
fn press(key: &'static str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse(key).unwrap() });
}

fn within(child: gpui::Bounds<gpui::Pixels>, parent: gpui::Bounds<gpui::Pixels>, why: &str) {
    let slack = gpui::px(0.6);
    assert!(
        child.left() >= parent.left() - slack && child.right() <= parent.right() + slack,
        "{why}: {child:?} {parent:?}"
    );
}

#[gpui::test]
fn every_part_of_the_material_tab_keeps_inside_the_dock(app: &mut TestAppContext) {
    // The language is one for the process, so the other tests must not see it change.
    const ALONE: &str = "FUNDA_TEST_LANGUAGES";
    if std::env::var_os(ALONE).is_none() {
        let name = "shell::render_dock::panel_tests::every_part_of_the_material_tab_keeps_inside_the_dock";
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name])
            .env(ALONE, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stdout).into_owned();
        assert!(ran.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&ran.stderr));
        return;
    }
    let Some((vp, cx)) = open(app) else { return };
    dressed(&vp, cx);
    for (language, height) in LANGUAGES.into_iter().flat_map(|l| [(l, 1000.), (l, 900.)]) {
        cx.update(|_, _| crate::i18n::set_language(language));
        cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(height)));
        redraw(cx);
        let at = |name: &'static str, cx: &mut VisualTestContext| {
            cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} in {language}"))
        };
        let why = |name: &str| format!("{name} in {language} at {height}");
        let (library, head) = (at("rd-mat-library", cx), at("rd-mat-head", cx));
        let (fields, foot, band) = (at("rd-details", cx), at("rd-apply", cx), at("rd-mat-divider", cx));
        assert!(library.bottom() <= band.top() && band.bottom() <= head.top(), "{}", why("divider"));
        assert!(head.bottom() <= fields.top() && fields.bottom() <= foot.top(), "{}", why("fields"));
        assert!(fields.size.height > gpui::px(110.) && foot.bottom() <= gpui::px(height), "{}", why("foot"));
        within(at("rd-mat-search", cx), library, &why("search"));
        within(at("rd-mat-new", cx), library, &why("new"));
        assert!(at("rd-mat-search", cx).right() <= at("rd-mat-new", cx).left(), "{}", why("search and new"));
        let (name, nodes) = (at("rd-mat-name", cx), at("rd-mat-edit-nodes", cx));
        within(nodes, at("rd-mat-look", cx), &why("nodes"));
        assert!(name.size.width > gpui::px(170.) && name.right() <= nodes.left(), "{}", why("name"));
        assert!(at("rd-mat-used", cx).right() < at("rd-mat-look", cx).right(), "{}", why("used on"));
        let (apply, clear, more) = (at("rd-mat-apply", cx), at("rd-mat-clear", cx), at("rd-mat-more", cx));
        assert_eq!((apply.top(), apply.bottom()), (clear.top(), clear.bottom()), "{}", why("one line"));
        assert_eq!((apply.top(), apply.bottom()), (more.top(), more.bottom()), "{}", why("one line"));
        assert!(apply.right() <= clear.left() && clear.right() <= more.left(), "{}", why("foot"));
        assert!(apply.size.width > gpui::px(90.), "{}", why("apply"));
        assert!((more.right() - head.right() + gpui::px(12.)).abs() < gpui::px(1.), "{}", why("more"));
        let right = at("rd-val-metallic", cx).right();
        for key in [
            "metallic",
            "ior",
            "dispersion",
            "tintDepth",
            "transmission",
            "subsurface",
            "coat",
            "emission",
            "wearAmount",
            "wearWidth",
            "wearBreakup",
            "wearMetalness",
            "wearRoughness",
            "dirtAmount",
        ] {
            let row = at(format!("rd-row-{key}").leak(), cx);
            let value = at(format!("rd-val-{key}").leak(), cx);
            assert_eq!(value.right(), right, "{}", why(key));
            within(value, row, &why(key));
            assert!(row.size.height < gpui::px(48.), "{} is {:?}", why(key), row.size);
        }
        for key in ["rd-unplug-roughness", "rd-mat-tint-clear"] {
            assert_eq!(at(key, cx).right(), right, "{}", why(key));
        }
        assert_eq!(at("rd-row-roughness-scale", cx).right(), right, "{}", why("a source's settings"));
        assert_eq!(at("rd-plug-roughness", cx).left(), at("rd-plug-metallic", cx).left(), "{}", why("sockets"));
    }
}

#[gpui::test]
fn tab_walks_the_fields_and_enter_opens_them(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    dressed(&vp, cx);
    let metallic = |cx: &VisualTestContext| {
        let lib = cx.read(|cx| material::library(vp.read(cx).doc()));
        lib.iter()
            .find(|m| material::id_of(m) == Some("m-a"))
            .unwrap()
            .get("metalness")
            .and_then(|v| v.as_f64())
            .unwrap_or_default()
    };
    click("rd-val-metallic", cx);
    cx.simulate_keystrokes("0 . 2 5 tab");
    cx.run_until_parked();
    assert!((metallic(cx) - 0.25).abs() < 1e-6, "Tab sets the value");
    assert!(cx.read(|cx| super::value_field::active(cx).is_none()));

    cx.simulate_keystrokes("shift-tab");
    press("enter", cx);
    cx.run_until_parked();
    assert!(cx.read(|cx| super::value_field::active(cx).is_some()), "the field left has the focus again and opens");
    cx.simulate_keystrokes("0 . 5 enter");
    cx.run_until_parked();
    assert!((metallic(cx) - 0.5).abs() < 1e-6);

    // From a section's title to the next stop inside it, and back to fold it.
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(2600.)));
    redraw(cx);
    click("rd-sec-coat", cx);
    redraw(cx);
    assert!(cx.debug_bounds("rd-row-coat").is_none(), "folded by a click");
    press("space", cx);
    redraw(cx);
    assert!(cx.debug_bounds("rd-row-coat").is_some(), "opened by a key");
}

#[gpui::test]
fn a_folded_section_stays_as_it_was_left_and_a_plain_material_shows_only_its_surface(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    dressed(&vp, cx);
    assert!(cx.debug_bounds("rd-row-ior").is_some());
    click("rd-mat-m-b", cx);
    redraw(cx);
    assert!(cx.debug_bounds("rd-row-baseColor").is_some());
    for key in ["rd-row-transmission", "rd-row-subsurface", "rd-row-coat", "rd-row-emission"] {
        assert!(cx.debug_bounds(key).is_none(), "{key} at 0 is folded");
    }
    click("rd-sec-glass", cx);
    redraw(cx);
    assert!(cx.debug_bounds("rd-row-ior").is_some());
}

#[gpui::test]
fn the_divider_gives_the_library_more_room_and_a_double_click_takes_it_back(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    dressed(&vp, cx);
    let height = |cx: &mut VisualTestContext| cx.debug_bounds("rd-mat-library").unwrap().size.height;
    let (from, before) = (cx.debug_bounds("rd-mat-divider").unwrap().center(), height(cx));
    let to = from + gpui::point(gpui::px(0.), gpui::px(60.));
    cx.simulate_mouse_down(from, gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, gpui::MouseButton::Left, Modifiers::none());
    redraw(cx);
    assert!((height(cx) - before - gpui::px(60.)).abs() < gpui::px(1.6), "{before:?} to {:?}", height(cx));
    let kept: serde_json::Value = cx.read(|cx| crate::settings::get(cx, "materialPanel")).unwrap();
    assert!((kept["library"].as_f64().unwrap() as f32 - f32::from(height(cx))).abs() < 1.6);
}

#[gpui::test]
fn the_foots_menu_acts_on_the_picked_material(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    dressed(&vp, cx);
    let names = |cx: &VisualTestContext| cx.read(|cx| material::library(vp.read(cx).doc()).len());
    assert_eq!(names(cx), 2);
    click("rd-mat-more", cx);
    click("menu-Duplicate", cx);
    assert_eq!(names(cx), 3);
    click("rd-mat-more", cx);
    for row in ["menu-Import\u{2026}", "menu-Export library\u{2026}", "menu-Delete"] {
        assert!(cx.debug_bounds(row).is_some(), "{row}");
    }
}

#[gpui::test]
fn the_printed_look_stands_with_the_environment(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(2600.)));
    run("materials", cx);
    assert!(cx.debug_bounds("rd-printed").is_none());
    run("render-tab-environment", cx);
    redraw(cx);
    let before = cx.read(|cx| vp.read(cx).display().studio.printed);
    click("rd-printed", cx);
    assert_eq!(cx.read(|cx| vp.read(cx).display().studio.printed), !before);
}

fn body(b: &str, vp: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| v.set_selection(vec![crate::selection::Pick::Body { body: b.into() }], cx))
    });
    redraw(cx);
}

#[gpui::test]
fn the_library_keeps_its_height_and_a_whole_row_of_tiles_whatever_is_used(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    let ids = ["m-a", "m-b", "m-c", "m-d", "m-e", "m-f", "m-g"];
    let own = |id: &str| serde_json::json!({"id": id, "name": format!("Material {id}"), "color": "#336699"});
    for height in [900., 1000.] {
        cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(height)));
        let mut first = None;
        for used in 0..=ids.len() {
            let mut doc = crate::files::new_document();
            doc.insert("materials".into(), ids.map(own).to_vec().into());
            let worn: serde_json::Map<String, serde_json::Value> =
                (0..used).map(|i| (format!("b1#{i}"), ids[i].into())).collect();
            doc.insert("faceMaterials".into(), worn.into());
            cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
            run("materials", cx);
            cx.update(|_, cx| mat_library::set_picks(mat_library::only("m-b"), cx));
            redraw(cx);
            redraw(cx);
            let (band, pane) = (cx.debug_bounds("rd-mat-divider").unwrap(), cx.debug_bounds("rd-library").unwrap());
            let tile = cx.debug_bounds("rd-mat-m-a").unwrap();
            let why = format!("{used} used at {height}: {tile:?} in {pane:?}");
            assert_eq!(*first.get_or_insert((band, tile)), (band, tile), "{why}");
            assert!(tile.top() >= pane.top() && tile.bottom() <= pane.bottom(), "{why}");
            assert_eq!(cx.debug_bounds("rd-used-m-a").is_some(), used > 0, "{why}");
        }
        let (next, pane) = (cx.debug_bounds("rd-mat-m-c").unwrap(), cx.debug_bounds("rd-library").unwrap());
        let clear = f32::from(pane.bottom() - next.top()) - super::materials::mat_tiles::LIBRARY_FADE;
        assert!((14.0..60.0).contains(&clear), "{clear} px of the next row show over the fade at {height}");
        click("rd-mat-search", cx);
        cx.simulate_keystrokes("z z");
        redraw(cx);
        assert!(cx.debug_bounds("rd-used-m-a").is_none() && cx.debug_bounds("rd-mat-m-a").is_none());
        assert_eq!(cx.debug_bounds("rd-mat-divider"), first.map(|f| f.0), "a search at {height}");
        cx.simulate_keystrokes("backspace backspace");
        redraw(cx);
        assert_eq!(cx.debug_bounds("rd-mat-m-a"), first.map(|f| f.1));
    }
}

#[gpui::test]
fn esc_closes_a_colour_picker_opened_by_a_key_and_keeps_the_selection(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    dressed(&vp, cx);
    click("rd-val-metallic", cx);
    press("escape", cx);
    cx.simulate_keystrokes("shift-tab shift-tab");
    press("space", cx);
    redraw(cx);
    let state = |cx: &mut VisualTestContext| {
        (cx.read(crate::ui::colour_picker::any_open), cx.read(|cx| vp.read(cx).selection().picks.len()))
    };
    assert_eq!(state(cx), (true, 1));
    press("escape", cx);
    redraw(cx);
    assert_eq!(state(cx), (false, 1));
    press("escape", cx);
    assert_eq!(state(cx), (false, 0), "the next Esc is the selection's");
}

#[gpui::test]
fn a_long_name_ends_in_dots_until_it_is_typed_in(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    dressed(&vp, cx);
    assert_eq!(cx.debug_bounds("rd-mat-name-shown"), cx.debug_bounds("rd-mat-name"));
    click("rd-mat-name", cx);
    assert!(cx.debug_bounds("rd-mat-name-shown").is_none(), "a click gives the caret to the name under it");
    cx.simulate_keystrokes("end x enter");
    cx.run_until_parked();
    let named =
        |cx: &VisualTestContext| cx.read(|cx| material::name_of(&material::library(vp.read(cx).doc())[0]).to_string());
    assert_eq!(named(cx), "Brushed anodised aluminium with a long namex");
    click("rd-mat-m-b", cx);
    redraw(cx);
    assert!(cx.debug_bounds("rd-mat-name-shown").is_some());
}

#[gpui::test]
fn a_picked_tile_stays_through_a_body_pick_and_apply_puts_it_there(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    dressed(&vp, cx);
    let worn = |b: &str, cx: &VisualTestContext| cx.read(|cx| material::body_material(vp.read(cx).doc().unwrap(), b));
    click("rd-mat-m-b", cx);
    body("b1", &vp, cx);
    assert_eq!(worn("b1", cx).as_deref(), Some("m-a"));
    assert!(cx.read(|cx| mat_library::name_input("m-b", cx)).is_some());
    click("rd-mat-apply", cx);
    assert_eq!(worn("b1", cx).as_deref(), Some("m-b"));
}
