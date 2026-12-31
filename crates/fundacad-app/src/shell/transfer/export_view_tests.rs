use fundacad_client::transfer::export::{BodyScope, ExportFormat, ExportSettings, Faceting, Refinement, FORMATS};
use gpui::{
    px, Bounds, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, Pixels, TestAppContext, VisualTestContext,
};
use serde_json::json;

use super::dialog_tests::{no_engine, open, shell};
use super::export_view::{cut, WIDTH};
use super::picker::SAVE_ASKS;
use super::{prefs, Modal};
use crate::selection::Pick;
use crate::shell::Shell;

fn show(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| shell.update(cx, |s, cx| s.open_export(window, cx)));
    settle(cx);
}

/// The fold's height is measured in one frame and drawn in the next, and eases between.
fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.executor().advance_clock(std::time::Duration::from_millis(400));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn at(id: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is drawn"))
}

fn click(id: &'static str, cx: &mut VisualTestContext) {
    let p = at(id, cx).center();
    cx.simulate_click(p, Modifiers::none());
    settle(cx);
}

fn settings(shell: &Entity<Shell>, cx: &VisualTestContext) -> (ExportSettings, BodyScope, bool) {
    cx.read(|cx| match &shell.read(cx).transfer.modal {
        Some(Modal::Export(d)) => (d.settings.clone(), d.scope.clone(), d.open),
        _ => panic!("Export is open"),
    })
}

const TILES: [&str; 8] = [
    "export-format-stl",
    "export-format-3mf",
    "export-format-3mf-project",
    "export-format-step",
    "export-format-glb",
    "export-format-obj",
    "export-format-dxf",
    "export-format-svg",
];

fn with_sketch(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let doc = json!({"bodyIds": {"a": "body1", "b": "body2"}, "bodyNames": {"body2": "Lid"}, "features": [
        {"id": "sk1", "type": "sketch", "name": "Plate", "plane": "XY", "entities": []},
        {"id": "ex1", "type": "sphere", "radius": 4.5},
    ]});
    cx.update(|_, cx| {
        let vp = shell.read(cx).viewport.clone();
        vp.update(cx, |v, cx| {
            v.open_doc(doc.as_object().unwrap().clone(), cx).unwrap();
            v.ignore_builds();
        })
    });
    cx.run_until_parked();
}

#[test]
fn a_tile_swaps_the_questions_for_its_formats_own() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    show(&shell, cx);
    assert!(cx.debug_bounds(TILES[6]).is_none(), "no sketch, no 2D tiles");
    cx.simulate_keystrokes("escape");
    with_sketch(&shell, cx);
    show(&shell, cx);
    let drawn = |cx: &mut VisualTestContext| {
        ["export-quality-note", "export-more", "export-summary"].map(|id| cx.debug_bounds(id).is_some())
    };
    for (tile, info) in TILES.into_iter().zip(&FORMATS) {
        click(tile, cx);
        let (s, _, open) = settings(&shell, cx);
        assert_eq!((s.format, open), (info.format, false), "{tile}");
        let step = info.format == ExportFormat::Step;
        assert_eq!(drawn(cx), [info.format.is_mesh(), !step, !step], "{tile}");
    }
}

#[test]
fn the_fold_opens_by_a_click_and_by_itself_on_a_changed_value() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    show(&shell, cx);
    assert!(!settings(&shell, cx).2 && cx.debug_bounds("export-unit").is_none());
    click("export-more", cx);
    assert!(settings(&shell, cx).2 && cx.debug_bounds("export-unit").is_some());
    assert!(cx.debug_bounds("export-summary").is_none(), "open, the values speak for themselves");
    click("export-more", cx);
    assert!(!settings(&shell, cx).2);
    cx.simulate_keystrokes("escape");

    let own = ExportSettings { format: ExportFormat::Step, unit: "in", ..Default::default() };
    prefs().export = own;
    show(&shell, cx);
    assert!(!settings(&shell, cx).2, "STEP has no unit");
    click(TILES[1], cx);
    assert!(settings(&shell, cx).2, "3MF does");
}

#[test]
fn settings_the_user_leaves_alone_go_out_as_they_were_saved() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    let faceting = Faceting { surface_deviation: 0.0375, normal_deviation: 7.25, max_edge_length: 3.5 };
    let saved = [
        ExportSettings::default(),
        ExportSettings { refinement: Refinement::Custom, faceting, tolerance: 0.0035, ..Default::default() },
        ExportSettings { unit: "ft", binary: false, show_advanced: true, ..Default::default() },
    ];
    for want in saved {
        prefs().export = want.clone();
        show(&shell, cx);
        cx.update(|_, cx| {
            shell.update(cx, |s, cx| assert_eq!(s.export_dialog().unwrap().read_inputs(cx), Ok(())));
        });
        assert_eq!(settings(&shell, cx).0, want);
        cx.simulate_keystrokes("escape");
    }
}

#[test]
fn typed_values_show_in_the_quality_line_and_a_cleared_field_falls_back() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    show(&shell, cx);
    click("export-more", cx);
    let set = |text: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let field = shell.update(cx, |s, _| s.export_dialog().unwrap().surface.clone());
            field.update(cx, |i, cx| {
                i.set_value("", window, cx);
                i.focus(window, cx);
            });
        });
        cx.run_until_parked();
        cx.simulate_input(text);
        cx.run_until_parked();
        let s = settings(&shell, cx).0;
        (s.refinement, s.faceting.surface_deviation)
    };
    assert_eq!(set("0.3", cx), (Refinement::Custom, 0.3));
    cx.simulate_keystrokes("backspace backspace");
    assert_eq!(settings(&shell, cx).0.faceting.surface_deviation, 0.0);
    cx.simulate_keystrokes("backspace");
    let s = settings(&shell, cx).0;
    let back = (s.refinement, s.faceting.surface_deviation);
    assert_eq!(back, (Refinement::Medium, 0.02), "not the 0 left on the way");
    set("0.3", cx);
    cx.update(|window, cx| shell.update(cx, |s, cx| s.pick_refinement(Refinement::High, window, cx)));
    cx.run_until_parked();
    let s = settings(&shell, cx).0;
    assert_eq!((s.refinement, Some(s.faceting)), (Refinement::High, Refinement::High.preset()));
}

#[test]
fn space_picks_a_tile_tab_stays_inside_and_enter_on_a_tile_exports() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    show(&shell, cx);
    let inside = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| shell.read(cx).transfer.focus.clone().contains_focused(window, cx))
    };
    cx.simulate_keystrokes("tab tab");
    let space = Keystroke::parse("space").unwrap();
    cx.simulate_event(KeyDownEvent { keystroke: space.clone(), is_held: false, prefer_character_input: false });
    cx.simulate_event(KeyUpEvent { keystroke: space });
    settle(cx);
    assert_eq!(settings(&shell, cx).0.format, ExportFormat::ThreeMf);
    for i in 0..12 {
        cx.simulate_keystrokes("tab");
        assert!(inside(cx), "after {i} more");
    }
    for i in 0..12 {
        cx.simulate_keystrokes("shift-tab");
        assert!(inside(cx), "{i} back");
    }
    let before = SAVE_ASKS.get();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(SAVE_ASKS.get(), before + 1);
    assert!(cx.read(|cx| shell.read(cx).transfer.modal.is_none()));
    show(&shell, cx);
    cx.simulate_keystrokes("tab escape");
    assert!(cx.read(|cx| shell.read(cx).transfer.modal.is_none()));
}

#[test]
fn enter_on_more_options_opens_them_and_exports_nothing() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    show(&shell, cx);
    let is_open =
        |cx: &mut VisualTestContext| cx.update(|_, cx| shell.update(cx, |s, _| s.export_dialog().unwrap().open));
    assert!(!is_open(cx));
    let before = SAVE_ASKS.get();
    let stops = (1..20).find(|_| {
        cx.simulate_keystrokes("tab");
        crate::ui::reach::focused_is(cx, "export-more")
    });
    assert!(stops.is_some());
    let enter = Keystroke::parse("enter").unwrap();
    cx.simulate_event(KeyDownEvent { keystroke: enter.clone(), is_held: false, prefer_character_input: false });
    cx.simulate_event(KeyUpEvent { keystroke: enter });
    settle(cx);
    assert_eq!((is_open(cx), SAVE_ASKS.get()), (true, before));
}

#[test]
fn enter_on_cancel_closes_the_dialog_and_exports_nothing() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    show(&shell, cx);
    let before = SAVE_ASKS.get();
    // Export is the last stop, Cancel the one before.
    cx.simulate_keystrokes("shift-tab shift-tab");
    let enter = Keystroke::parse("enter").unwrap();
    cx.simulate_event(KeyDownEvent { keystroke: enter.clone(), is_held: false, prefer_character_input: false });
    cx.simulate_event(KeyUpEvent { keystroke: enter });
    settle(cx);
    assert_eq!((cx.read(|cx| shell.read(cx).transfer.modal.is_none()), SAVE_ASKS.get()), (true, before));
}

#[test]
fn the_foot_glides_to_its_new_place() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    open(&vp, cx);
    show(&shell, cx);
    let foot = |cx: &mut VisualTestContext| at("export-run", cx).origin.y;
    let before = foot(cx);
    let p = at(TILES[3], cx).center();
    cx.simulate_click(p, Modifiers::none());
    cx.run_until_parked();
    let first = foot(cx);
    cx.executor().advance_clock(std::time::Duration::from_millis(60));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let mid = foot(cx);
    settle(cx);
    let after = foot(cx);
    assert!((first - before).abs() < px(4.), "no jump: {before} to {first}");
    assert!(after < mid && mid < before, "{before} {mid} {after}");
}

#[test]
fn nothing_leaves_the_card_in_any_language() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    for picks in [&["body2"][..], &["body1", "body2"]] {
        let picks: Vec<_> = picks.iter().map(|b| Pick::Body { body: b.to_string() }).collect();
        cx.update(|_, cx| vp.update(cx, |v, cx| v.set_selection(picks, cx)));
        for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
            crate::i18n::speak(lang);
            show(&shell, cx);
            click("export-more", cx);
            let body = at("export-body", cx);
            assert!(body.size.width <= px(WIDTH));
            for id in ["export-quality-2", "export-bodies-1", "export-files-1", "export-encoding-1", "export-unit"] {
                if let Some(b) = cx.debug_bounds(id) {
                    assert!(b.right() <= body.right() && b.left() >= body.left(), "{lang} {id} {b:?} in {body:?}");
                } else {
                    assert!(
                        id == "export-files-1" && settings(&shell, cx).1 == BodyScope::Body("body2".into()),
                        "{id}"
                    );
                }
            }
            cx.simulate_keystrokes("escape");
        }
    }
}

#[test]
fn a_long_body_name_is_cut() {
    assert_eq!(cut("Lid"), "Lid");
    assert_eq!(cut("Gehäusedeckel oben links"), "Gehäusedeckel oben li…");
    assert_eq!(cut("1234567890123456789012"), "1234567890123456789012");
}
