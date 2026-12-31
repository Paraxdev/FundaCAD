use gpui::{
    div, point, px, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window,
};

use super::{env_turn_row, exposure_row, save_as, use_saved};
use crate::prefs::render_mode::{self, RenderMode};
use crate::theme::ActiveTheme as _;
use crate::viewport::env_library;
use crate::viewport::panorama::{self, hold, DocEnv, Pano};
use crate::viewport::Viewport;

struct Row(Entity<Viewport>);

impl Render for Row {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let exposure = self.0.read(cx).doc_env().map_or(0.0, |e| e.exposure);
        let line = |name: &'static str| div().w(px(300.)).h(px(24.)).debug_selector(move || name.into());
        div()
            .child(line("turn-row").child(env_turn_row(&self.0, &t, cx)))
            .child(line("exposure-row").child(exposure_row(&self.0, &t, exposure)))
    }
}

fn drag(cx: &mut VisualTestContext, from: f32, to: f32) {
    drag_row("turn-row", cx, from, to);
}

fn drag_row(row: &'static str, cx: &mut VisualTestContext, from: f32, to: f32) {
    cx.run_until_parked();
    let b = cx.debug_bounds(row).expect("the row is drawn");
    let at = |f: f32| point(b.left() + b.size.width * f, b.center().y);
    cx.simulate_mouse_move(at(from), None, Modifiers::default());
    cx.simulate_mouse_down(at(from), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at((from + to) / 2.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(to), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at(to), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn row_window() -> (TestAppContext, Entity<Viewport>) {
    let app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), vec![], cx));
    let vp = app.update(|cx| cx.new(|_| Viewport::new()));
    (app, vp)
}

/// A document runs in the engine process, which the app's CI job does not build.
fn no_engine() -> bool {
    let missing = fundacad_client::WorkerCommand::locate().is_err();
    if missing {
        eprintln!("skipped: no fundacad-engine to open a document in");
    }
    missing
}

fn room_turn(vp: &Entity<Viewport>, cx: &VisualTestContext) -> f32 {
    cx.read(|cx| vp.read(cx).display().trace.turn)
}

fn doc_turn(vp: &Entity<Viewport>, cx: &VisualTestContext) -> Option<f32> {
    cx.read(|cx| vp.read(cx).doc_env().map(|e| e.turn))
}

/// A new document lit by a panorama of its own `id`.
fn light_with_a_panorama(vp: &Entity<Viewport>, id: &str, cx: &mut VisualTestContext) {
    let env =
        DocEnv { hash: id.repeat(2), name: "sky.hdr".into(), turn: 0.0, exposure: 0.0, saved: None, behind: None };
    hold(env.look().id, Pano { width: 2, height: 1, rgb: vec![[1.0; 3]; 2] });
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| {
            v.open_doc(crate::files::new_document(), cx).expect("the document opens");
            v.set_env(Some(env), None, None, cx).expect("the panorama lights it");
        })
    });
}

#[test]
fn dragging_rotation_turns_a_room_up_to_its_end_and_back() {
    let (mut app, vp) = row_window();
    let (_, cx) = app.add_window_view(|_, _| Row(vp.clone()));
    drag(cx, 0.5, 0.6);
    let first = room_turn(&vp, cx);
    assert!(first > 0.0 && first < 360.0, "{first}");
    drag(cx, 0.6, 0.7);
    let second = room_turn(&vp, cx);
    assert!(second > first, "{first} then {second}");
    drag(cx, 0.7, 1.3);
    assert_eq!(room_turn(&vp, cx), 360.0, "the right end stays where the hand left it");
    drag(cx, 0.7, 0.0);
    assert_eq!(room_turn(&vp, cx), 0.0);
}

#[test]
fn undo_takes_back_a_rotation_of_a_built_in_room() {
    if no_engine() {
        return;
    }
    let (mut app, vp) = row_window();
    let (_, cx) = app.add_window_view(|_, _| Row(vp.clone()));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    let start = room_turn(&vp, cx);
    drag(cx, 0.5, 0.6);
    let first = room_turn(&vp, cx);
    drag(cx, 0.6, 0.7);
    let second = room_turn(&vp, cx);
    assert!(second > first && first > start, "{start} then {first} then {second}");
    let mut step = |undo: bool| {
        cx.update(|_, cx| vp.update(cx, |v, cx| if undo { v.undo(cx) } else { v.redo(cx) }));
        cx.run_until_parked();
        room_turn(&vp, cx)
    };
    assert_eq!([step(true), step(true), step(true)], [first, start, start]);
    assert_eq!([step(false), step(false), step(false)], [first, second, second]);
}

#[test]
fn dragging_rotation_turns_a_panorama_one_undo_step_a_drag() {
    if no_engine() {
        return;
    }
    let (mut app, vp) = row_window();
    let (_, cx) = app.add_window_view(|_, _| Row(vp.clone()));
    drag(cx, 0.5, 0.6);
    let room = room_turn(&vp, cx);
    light_with_a_panorama(&vp, "5a11000000000201", cx);
    drag(cx, 0.45, 0.5);
    let first = doc_turn(&vp, cx);
    assert!(first.is_some_and(|t| t > 0.0 && t < 360.0), "{first:?}");
    drag(cx, 0.55, 1.3);
    assert_eq!(doc_turn(&vp, cx), Some(360.0));
    let mut undo = || {
        cx.update(|_, cx| vp.update(cx, |v, cx| v.undo(cx)));
        cx.run_until_parked();
        doc_turn(&vp, cx)
    };
    assert_eq!([undo(), undo()], [first, Some(0.0)]);
    assert_eq!(room_turn(&vp, cx), room, "the room keeps its own turn");
}

#[test]
fn dragging_exposure_is_one_undo_step_a_drag() {
    if no_engine() {
        return;
    }
    let (mut app, vp) = row_window();
    let (_, cx) = app.add_window_view(|_, _| Row(vp.clone()));
    light_with_a_panorama(&vp, "5a11000000000202", cx);
    let exposure = |cx: &VisualTestContext| cx.read(|cx| vp.read(cx).doc_env().map(|e| e.exposure));
    drag_row("exposure-row", cx, 0.6, 0.7);
    let first = exposure(cx);
    assert!(first.is_some_and(|e| e > 0.0 && e < 4.0), "{first:?}");
    drag_row("exposure-row", cx, 0.7, 1.3);
    assert_eq!(exposure(cx), Some(4.0));
    let mut undo = || {
        cx.update(|_, cx| vp.update(cx, |v, cx| v.undo(cx)));
        cx.run_until_parked();
        exposure(cx)
    };
    assert_eq!([undo(), undo()], [first, Some(0.0)]);
}

/// A document as FundaCAD 1 saved it, its panorama inline and shown behind the model.
fn fundacad_1_document() -> fundacad_client::Doc {
    use base64::Engine;
    use std::io::Write;
    let rgbe = panorama::encode(&Pano { width: 16, height: 8, rgb: vec![[0.5, 0.25, 1.0]; 128] }).unwrap();
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(&rgbe).unwrap();
    let data = base64::engine::general_purpose::STANDARD.encode(z.finish().unwrap());
    let sha = "5a11000000000203".repeat(4);
    let mut doc = crate::files::new_document();
    doc.insert(
        panorama::KEY.into(),
        serde_json::json!({
            "settings": {"environment": format!("hdr:{sha}"), "envRotation": -90, "envBackground": true},
            "hdr": {"name": "old.hdr", "width": 16, "height": 8, "encoding": "rgbe-deflate-base64", "sha256": sha,
                "data": data}
        }),
    );
    doc
}

#[test]
fn a_fundacad_1_document_opens_with_its_panorama_behind_and_the_backdrop_chips_change_it() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        crate::prefs::install(cx);
        crate::commands::bind(cx);
    });
    let vp = app.update(|cx| cx.new(|_| Viewport::new()));
    let view = vp.clone();
    let (_, cx) = app.add_window_view(|window, cx| {
        crate::shell::Shell::new(view, crate::document::Document::named("old".into()), window, cx)
    });
    cx.simulate_resize(gpui::size(px(1440.), px(2400.)));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(fundacad_1_document(), cx).unwrap()));
    cx.update(|window, cx| crate::commands::run("render-tab-environment", window, cx));
    cx.run_until_parked();
    let behind = |cx: &VisualTestContext| cx.read(|cx| vp.read(cx).display().trace.behind);
    let click = |chip: &'static str, cx: &mut VisualTestContext| {
        let b = cx.debug_bounds(chip).expect("the chip is drawn");
        cx.simulate_click(b.center(), Modifiers::default());
        cx.run_until_parked();
    };
    assert_eq!(doc_turn(&vp, cx), Some(270.0));
    assert!(behind(cx), "it opens as it was saved");
    click("rd-bg-grey", cx);
    assert!(!behind(cx));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.undo(cx)));
    cx.run_until_parked();
    assert!(behind(cx), "the choice is one undo step");
    let setting = || crate::settings::read::<bool>("envBackground").unwrap_or(false);
    assert!(!setting(), "a panorama's document keeps the choice to itself");
    click("rd-env-studio", cx);
    assert!(cx.read(|cx| vp.read(cx).doc_env().is_none()));
    assert!(behind(cx) && setting(), "the room that takes over stays in view");
    click("rd-bg-light", cx);
    assert!(!behind(cx) && !setting());

    cx.update(|_, cx| render_mode::set(RenderMode::Potato, cx));
    click("rd-bg-environment", cx);
    assert!(!behind(cx), "the lightweight render cannot show it, so its chip is off");
    cx.update(|_, cx| render_mode::set(RenderMode::Performance, cx));
    click("rd-bg-environment", cx);
    assert!(behind(cx));
}

/// A library in a folder of this test's own, holding one look of the panorama `id`, gone with the guard.
struct Library(std::path::PathBuf);

impl Library {
    fn new(id: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fundacad-envlib-{id}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        env_library::use_test_dir(dir.clone());
        Self(dir)
    }

    fn names(&self) -> Vec<String> {
        env_library::read(&self.0).into_iter().map(|s| s.name).collect()
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn environment_tab(app: &mut TestAppContext) -> (Entity<Viewport>, &mut VisualTestContext) {
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        crate::prefs::install(cx);
        crate::commands::bind(cx);
    });
    let vp = app.update(|cx| cx.new(|_| Viewport::new()));
    let view = vp.clone();
    let (_, cx) = app.add_window_view(|window, cx| {
        crate::shell::Shell::new(view, crate::document::Document::named("env".into()), window, cx)
    });
    cx.simulate_resize(gpui::size(px(1440.), px(2400.)));
    (vp, cx)
}

fn press_chip(chip: &'static str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let b = cx.debug_bounds(chip).expect("the chip is drawn");
    cx.simulate_click(b.center(), Modifiers::default());
}

#[test]
fn delete_of_a_saved_environment_asks_first() {
    if no_engine() {
        return;
    }
    let lib = Library::new("5a11000000000204");
    let mut app = TestAppContext::single();
    let (vp, cx) = environment_tab(&mut app);
    light_with_a_panorama(&vp, "5a11000000000204", cx);
    let env = cx.read(|cx| vp.read(cx).doc_env()).unwrap();
    let saved = env_library::save(&lib.0, &env, b"rgbe", (1, 2)).unwrap();
    cx.update(|_, cx| vp.update(cx, |v, cx| v.set_env(Some(saved.env()), None, None, cx).unwrap()));
    cx.update(|window, cx| crate::commands::run("render-tab-environment", window, cx));
    let name = saved.name.clone();
    press_chip("rd-env-delete", cx);
    let (question, choices) = cx.read(crate::overlay::asking).expect("a question");
    assert!(question.contains(&name), "{question}");
    assert_eq!(choices.len(), 2);
    assert_eq!(lib.names(), std::slice::from_ref(&name), "nothing is gone before the answer");
    cx.update(|window, cx| crate::overlay::press(window, cx, "escape"));
    cx.run_until_parked();
    assert_eq!(lib.names(), std::slice::from_ref(&name));
    press_chip("rd-env-delete", cx);
    cx.run_until_parked();
    cx.update(|window, cx| {
        crate::overlay::press(window, cx, "left");
        crate::overlay::press(window, cx, "enter");
    });
    cx.run_until_parked();
    assert_eq!(lib.names(), Vec::<String>::new());
    assert_eq!(cx.read(|cx| vp.read(cx).doc_env().and_then(|e| e.saved)), None);
}

#[test]
fn a_saved_look_still_being_read_or_written_stays_off_the_next_document() {
    if no_engine() {
        return;
    }
    let lib = Library::new("5a11000000000205");
    let mut app = TestAppContext::single();
    let (vp, cx) = environment_tab(&mut app);
    light_with_a_panorama(&vp, "5a11000000000205", cx);
    let env = cx.read(|cx| vp.read(cx).doc_env()).unwrap();
    let rgbe = panorama::encode(&Pano { width: 16, height: 8, rgb: vec![[0.5, 0.25, 1.0]; 128] }).unwrap();
    let saved = env_library::save(&lib.0, &env, &rgbe, (1, 2)).unwrap();
    let next = |cx: &mut gpui::App| {
        vp.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx).unwrap());
    };
    cx.update(|_, cx| {
        use_saved(&vp, saved.clone(), cx);
        next(cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| vp.read(cx).doc_env()), None);

    cx.update(|_, cx| {
        use_saved(&vp, saved.clone(), cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| vp.read(cx).doc_env().and_then(|e| e.saved)), Some(saved.name.clone()));
    // FundaCAD 1's inline panorama still saves after the document's blob folder is gone.
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(fundacad_1_document(), cx).unwrap()));
    cx.run_until_parked();
    cx.update(|_, cx| {
        save_as(&vp, cx);
        next(cx);
    });
    cx.run_until_parked();
    assert_eq!(lib.names().len(), 2, "the look itself is kept");
    assert_eq!(cx.read(|cx| vp.read(cx).doc_env()), None);
}

#[test]
fn f2_and_delete_on_a_saved_environments_tile_rename_and_remove_it() {
    if no_engine() {
        return;
    }
    let lib = Library::new("5a11000000000206");
    let mut app = TestAppContext::single();
    let (vp, cx) = environment_tab(&mut app);
    light_with_a_panorama(&vp, "5a11000000000206", cx);
    let env = cx.read(|cx| vp.read(cx).doc_env()).unwrap();
    let rgbe = panorama::encode(&Pano { width: 16, height: 8, rgb: vec![[0.5, 0.25, 1.0]; 128] }).unwrap();
    let env = DocEnv { hash: crate::refimage::store_blob(&lib.0, &rgbe).unwrap(), ..env };
    for _ in 0..2 {
        env_library::save(&lib.0, &env, &rgbe, (1, 2)).unwrap();
    }
    cx.update(|window, cx| crate::commands::run("render-tab-environment", window, cx));
    press_chip("rd-env-saved-0", cx);
    cx.run_until_parked();
    let lit = |cx: &VisualTestContext| cx.read(|cx| vp.read(cx).doc_env().and_then(|e| e.saved));
    assert_eq!(lit(cx).as_deref(), Some("sky"));

    let type_name = |name: &str, end: &str, cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("f2");
        cx.run_until_parked();
        assert!(cx.debug_bounds("rd-env-name").is_some(), "F2 opens the field");
        cx.simulate_keystrokes("ctrl-a backspace");
        cx.simulate_input(name);
        cx.simulate_keystrokes(end);
        cx.run_until_parked();
        assert!(cx.debug_bounds("rd-env-name").is_none());
    };
    type_name("Dawn", "escape", cx);
    type_name("  ", "enter", cx);
    assert_eq!(lib.names(), ["sky", "sky 2"], "Escape and an empty name change nothing");
    type_name("Dawn", "enter", cx);
    assert_eq!(lib.names(), ["Dawn", "sky 2"]);
    assert_eq!(lit(cx).as_deref(), Some("sky"), "the document is not changed");
    assert!(cx.debug_bounds("rd-env-delete").is_some(), "the renamed look is still the one that lights it");

    let delete = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("delete");
        cx.run_until_parked();
        let asked = cx.read(crate::overlay::asking).map(|(question, _)| question);
        cx.update(|window, cx| {
            crate::overlay::press(window, cx, "left");
            crate::overlay::press(window, cx, "enter");
        });
        cx.run_until_parked();
        asked.unwrap_or_default()
    };
    assert!(delete(cx).contains("Dawn"));
    assert_eq!((lib.names(), lit(cx)), (vec!["sky 2".to_string()], None));
    assert!(delete(cx).contains("sky 2"), "the keys go on to the tile beside it");
    assert_eq!(lib.names(), Vec::<String>::new());
}
