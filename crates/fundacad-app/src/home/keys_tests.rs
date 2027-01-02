use std::path::PathBuf;

use gpui::{Entity, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use crate::files::Files;
use crate::shell::test_app::{open, wait};
use crate::ui::reach::focused_is;
use crate::viewport::Viewport;

fn saved(dir: &str, name: &str, width: f64) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-{dir}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let version = fundacad_core::schema::DOCUMENT_VERSION;
    let doc =
        json!({"version": version, "parameters": {"width": width}, "paramDefs": {}, "features": [], "bodyIds": {}});
    std::fs::write(&path, doc.to_string()).unwrap();
    path
}

type Home<'a> = (Entity<Files>, Entity<Viewport>, PathBuf, PathBuf, &'a mut VisualTestContext);

/// Home over a new document, with Bracket opened last and Lid before it.
pub(super) fn home<'a>(app: &'a mut TestAppContext, dir: &str) -> Option<Home<'a>> {
    let (lid, bracket) = (saved(dir, "Lid.funda", 37.5), saved(dir, "Bracket.funda", -12.25));
    let (files, v, cx) = open(app, None)?;
    cx.update(|window, cx| {
        window.activate_window();
        crate::files::recent::note(cx, &lid);
        crate::files::recent::note(cx, &bracket);
        crate::home::set(cx, true);
    });
    settle(cx);
    Some((files, v, lid, bracket, cx))
}

pub(super) fn settle(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn key(cx: &mut VisualTestContext, name: &'static str) {
    cx.simulate_keystrokes(name);
    settle(cx);
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(name).unwrap() });
    settle(cx);
}

fn tab_to(cx: &mut VisualTestContext, name: &'static str, selector: &'static str) {
    assert!(
        (0..40).any(|_| {
            key(cx, name);
            focused_is(cx, selector)
        }),
        "{name} never reached {selector}"
    );
}

fn at(files: &Entity<Files>, v: &Entity<Viewport>, cx: &mut VisualTestContext) -> (Option<PathBuf>, Value, bool) {
    cx.update(|_, cx| {
        let width = v.read(cx).doc().map_or(Value::Null, |d| d["parameters"]["width"].clone());
        (files.read(cx).path().map(PathBuf::from), width, crate::home::is_shown(cx))
    })
}

#[gpui::test]
fn enter_in_the_search_opens_the_first_match(app: &mut TestAppContext) {
    let Some((files, v, lid, _, cx)) = home(app, "keys-enter") else { return };
    key(cx, "enter");
    assert_eq!(at(&files, &v, cx), (None, Value::Null, true), "an empty search opens nothing");
    cx.simulate_input("li");
    settle(cx);
    key(cx, "enter");
    wait("the file", cx, |cx| files.read(cx).path().is_some());
    assert_eq!(at(&files, &v, cx), (Some(lid), json!(37.5), false));
}

#[gpui::test]
fn tab_reaches_the_tiles_and_cards_and_enter_opens_one(app: &mut TestAppContext) {
    let Some((files, v, lid, _, cx)) = home(app, "keys-tab") else { return };
    tab_to(cx, "tab", "home-new");
    tab_to(cx, "tab", "home-open");
    tab_to(cx, "tab", "home-doc-0");
    tab_to(cx, "tab", "home-doc-1");
    tab_to(cx, "tab", "plate");
    tab_to(cx, "tab", "home-nav-recent");
    tab_to(cx, "shift-tab", "plate");
    tab_to(cx, "shift-tab", "home-doc-1");
    key(cx, "enter");
    wait("the file", cx, |cx| files.read(cx).path().is_some());
    assert_eq!(at(&files, &v, cx), (Some(lid), json!(37.5), false));
}

#[gpui::test]
fn the_search_field_reads_in_a_new_language_at_the_next_draw(app: &mut TestAppContext) {
    let Some((_, _, _, _, cx)) = home(app, "keys-language") else { return };
    let search = cx.update(|_, cx| cx.global::<super::State>().search.as_ref().unwrap().0.clone());
    cx.update(|window, cx| {
        search.update(cx, |s, cx| s.set_placeholder("Suchen", window, cx));
        cx.global_mut::<super::State>().search_language = "none".into();
    });
    settle(cx);
    let shown = cx.update(|_, cx| search.read(cx).presentation().placeholder().to_string());
    assert_eq!(shown, crate::i18n::t("home.search"));
}

/// Whether Home shows, and whether its versions drawer does.
fn open_now(cx: &mut VisualTestContext) -> (bool, bool) {
    cx.update(|_, cx| {
        let s = cx.global::<super::State>();
        (s.shown, s.drawer.is_some())
    })
}

#[gpui::test]
fn escape_closes_a_drawer_opened_by_mouse_and_gives_the_keys_to_its_button(app: &mut TestAppContext) {
    let Some((_, _, _, _, cx)) = home(app, "keys-drawer-mouse") else { return };
    let at = cx.debug_bounds("home-doc-versions-1").expect("the button").center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert_eq!(open_now(cx), (true, true));
    key(cx, "escape");
    assert_eq!(open_now(cx), (true, false));
    assert!(focused_is(cx, "home-doc-versions-1"));
    key(cx, "escape");
    assert_eq!(open_now(cx), (false, false));
}

#[gpui::test]
fn a_drawer_opened_by_keyboard_closes_on_escape_and_opens_again_on_enter(app: &mut TestAppContext) {
    let Some((_, _, _, _, cx)) = home(app, "keys-drawer-tab") else { return };
    tab_to(cx, "tab", "home-doc-versions-1");
    for _ in 0..2 {
        key(cx, "enter");
        assert_eq!(open_now(cx), (true, true));
        key(cx, "escape");
        assert_eq!(open_now(cx), (true, false));
        assert!(focused_is(cx, "home-doc-versions-1"));
    }
}

#[gpui::test]
fn the_versions_drawer_opens_a_saved_copy_by_keyboard(app: &mut TestAppContext) {
    let lid = saved("keys-version-copy", "Lid.funda", 37.5);
    let mut doc: Value = serde_json::from_slice(&std::fs::read(&lid).unwrap()).unwrap();
    let mut version = doc.clone();
    version["parameters"]["width"] = json!(-12.25);
    doc["versions"] = json!({
        "objects": {"r1": version.to_string()},
        "versions": [{"id": "v1", "branch": "main", "message": "Narrow", "time": 100,
                      "tree": {"rest": "r1", "features": []}}],
        "branches": {"main": "v1"}, "current": "main"
    });
    std::fs::write(&lid, doc.to_string()).unwrap();
    let Some((files, v, cx)) = open(app, Some(lid.clone())) else { return };
    wait("the document", cx, |cx| v.read(cx).doc().is_some());
    cx.update(|_, cx| super::set(cx, true));
    settle(cx);
    tab_to(cx, "tab", "home-doc-versions-0");
    key(cx, "enter");
    tab_to(cx, "tab", "home-drawer-close");
    key(cx, "shift-tab");
    assert!(focused_is(cx, "home-version-copy-0"));
    key(cx, "escape");
    assert!(focused_is(cx, "home-doc-versions-0"));

    key(cx, "enter");
    tab_to(cx, "tab", "home-branch-0");
    tab_to(cx, "tab", "home-branch-open-0");
    tab_to(cx, "tab", "home-version-restore-0");
    tab_to(cx, "tab", "home-version-copy-0");
    key(cx, "enter");
    wait("the copy", cx, |cx| !super::is_shown(cx));
    assert_eq!(at(&files, &v, cx), (None, json!(-12.25), false));
    assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(lid).unwrap()).unwrap(), doc);
}

#[gpui::test]
fn a_drawer_closing_leaves_the_keys_in_the_search(app: &mut TestAppContext) {
    let Some((_, _, _, _, cx)) = home(app, "keys-drawer-search") else { return };
    tab_to(cx, "tab", "home-doc-versions-0");
    key(cx, "enter");
    cx.update(super::focus_search);
    settle(cx);
    key(cx, "escape");
    assert_eq!(open_now(cx), (true, false));
    assert!(cx.update(|window, cx| {
        let search = cx.global::<super::State>().search.as_ref().unwrap().0.clone();
        gpui::Focusable::focus_handle(&search, cx).is_focused(window)
    }));
}

#[gpui::test]
fn hiding_the_news_or_the_welcome_keeps_the_keys_on_home(app: &mut TestAppContext) {
    let Some((_, _, _, _, cx)) = home(app, "keys-hide") else { return };
    cx.update(|_, cx| cx.global_mut::<super::State>().news = true);
    tab_to(cx, "tab", "home-news-hide");
    key(cx, "enter");
    assert!(!cx.update(|_, cx| cx.global::<super::State>().news));
    key(cx, "escape");
    assert_eq!(open_now(cx), (false, false));

    cx.update(|_, cx| {
        crate::files::recent::clear(cx);
        cx.global_mut::<super::State>().welcome_hidden = false;
        super::set(cx, true);
    });
    settle(cx);
    tab_to(cx, "tab", "home-welcome-hide");
    key(cx, "enter");
    assert!(cx.update(|_, cx| cx.global::<super::State>().welcome_hidden));
    key(cx, "escape");
    assert_eq!(open_now(cx), (false, false));
}

#[gpui::test]
fn enter_in_the_search_opens_nothing_beneath_the_drawer(app: &mut TestAppContext) {
    let Some((files, v, lid, _, cx)) = home(app, "keys-under") else { return };
    cx.simulate_input("li");
    settle(cx);
    cx.update(|_, cx| super::drawer::show(cx, lid.clone(), "Lid".into()));
    settle(cx);
    // Not Ctrl+F, simulated keys also type Enter over the text it selects.
    cx.update(|window, cx| {
        let search = cx.global::<super::State>().search.as_ref().unwrap().0.clone();
        search.update(cx, |s, cx| s.focus(window, cx));
    });
    settle(cx);
    key(cx, "enter");
    for _ in 0..50 {
        cx.executor().advance_clock(std::time::Duration::from_millis(120));
        settle(cx);
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    assert_eq!(at(&files, &v, cx).0, None);
    assert_eq!(open_now(cx), (true, true));

    key(cx, "escape");
    key(cx, "enter");
    wait("the file", cx, |cx| files.read(cx).path().is_some());
    assert_eq!(at(&files, &v, cx), (Some(lid), json!(37.5), false));
}

#[gpui::test]
fn undo_and_redo_wait_while_home_covers_the_document(app: &mut TestAppContext) {
    let Some((_, v, _, _, cx)) = home(app, "keys-undo") else { return };
    wait("the document", cx, |cx| v.read(cx).doc().is_some());
    for width in [-12.25, 37.5] {
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                v.edit(
                    move |d| {
                        d.insert("parameters".into(), json!({"width": width}));
                        Ok(())
                    },
                    cx,
                )
            })
            .unwrap();
        });
    }
    settle(cx);
    let width = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| v.read(cx).doc().map_or(Value::Null, |d| d["parameters"]["width"].clone()))
    };
    tab_to(cx, "tab", "home-new");
    key(cx, crate::primary!("z"));
    assert_eq!(width(cx), json!(37.5));

    cx.update(|_, cx| super::set(cx, false));
    settle(cx);
    key(cx, crate::primary!("z"));
    assert_eq!(width(cx), json!(-12.25), "with Home closed the key undoes");

    cx.update(|_, cx| super::set(cx, true));
    settle(cx);
    tab_to(cx, "tab", "home-new");
    key(cx, crate::primary!("y"));
    assert_eq!(width(cx), json!(-12.25));
}

#[gpui::test]
fn a_finger_opens_an_example_while_the_search_has_the_focus(app: &mut TestAppContext) {
    let Some((files, v, _, _, cx)) = home(app, "keys-finger") else { return };
    let at = cx.debug_bounds("plate").map(|b| b.center());
    let at = at.expect("the example is on the page");
    crate::viewport::finger_tests::Hand::new().tap(cx, at);
    settle(cx);
    assert!(!self::at(&files, &v, cx).2, "Home closes over the example");
}
