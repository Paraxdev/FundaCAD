use fundacad_client::Body;
use glam::Vec3;
use gpui::{TestAppContext, VisualTestContext};
use serde_json::json;
use std::prelude::v1::test;

use super::describe;
use crate::commands::run;
use crate::selection::Pick;
use crate::shell::regions::tests::{bare, with_bodies, Opened};
use crate::viewport::scene::tests::block;

/// `block` with every face wound outward, as the engine winds them, so its volume is right.
fn solid(min: Vec3, max: Vec3) -> Body {
    let mut b = block(min, max, "ex1");
    for (tri, face) in b.indices.chunks_exact_mut(3).zip(&b.face_ids) {
        if face % 2 == 0 {
            tri.swap(1, 2);
        }
    }
    b
}

fn open(app: &mut TestAppContext) -> Option<Opened<'_>> {
    let mut doc = crate::files::new_document();
    doc.insert(
        "features".into(),
        json!([
            {"id": "sketch1", "type": "sketch", "name": "Rib", "plane": "XZ", "entities": [], "constraints": []},
            {"id": "sketch2", "type": "sketch", "name": "Web", "plane": "YZ", "entities": [], "constraints": []},
        ]),
    );
    doc.insert("rollback".into(), json!(1));
    doc.insert("bodyVisibility".into(), json!({"b": false}));
    let part = |id: &str, name: &str, min, max| Body { id: id.into(), name: name.into(), ..solid(min, max) };
    let bodies = vec![
        part("a", "Lid", Vec3::new(3.5, -7.25, 1.5), Vec3::new(9., 4., 2.5)),
        part("b", "Tray", Vec3::new(-21., 2.25, -4.), Vec3::new(-6.5, 5., 8.75)),
    ];
    with_bodies(app, doc, bodies)
}

fn run_id(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| run(id, window, cx));
    cx.run_until_parked();
}

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()))
}

const WORDS: &str = "Model description

Overview
- File: Bracket
- 2 bodies (1 hidden), 2 features
- Sizes are X by Y by Z in mm, Z points up

Bodies
- Lid: 5.5 × 11.25 × 1 mm, center at 6.25, -1.625, 2 mm, volume 61.875 mm³
- Tray: 14.5 × 2.75 × 12.75 mm, center at -13.75, 3.625, 2.375 mm, volume 508.41 mm³, hidden

Features
1. Rib
2. Web, rolled back

View
- Custom view, perspective
- Section off
- Selected: Lid, 1 face
";

#[test]
fn the_model_is_told_in_words_and_copied_as_text() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    let picks = vec![
        Pick::Body { body: "a".into() },
        Pick::Face { body: "a".into(), face: 3, point: [6., 4., 2.], normal: [0., 1., 0.] },
    ];
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(picks, cx)));
    assert_eq!(cx.read(|cx| describe(v.read(cx), "Bracket").text()), WORDS);

    run_id(cx, "describe-model");
    assert!(cx.read(|cx| shell.read(cx).described.is_some()));
    cx.simulate_keystrokes("ctrl-c");
    cx.run_until_parked();
    let copied = clipboard(cx).expect("Ctrl+C copies");
    assert!(copied.contains("- Lid: 5.5 × 11.25 × 1 mm"), "{copied}");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).described.is_none()));
    assert_eq!(cx.read(|cx| v.read(cx).selection().picks.len()), 2, "Esc closed the dialog alone");
}

#[test]
fn keys_scroll_a_description_longer_than_the_dialog() {
    let mut app = TestAppContext::single();
    let mut doc = crate::files::new_document();
    let steps: Vec<_> = (0..60)
        .map(|i| {
            json!({"id": format!("s{i}"), "type": "sketch", "name": format!("Rib {i}"), "plane": "XZ", "entities": [], "constraints": []})
        })
        .collect();
    doc.insert("features".into(), json!(steps));
    let Some((_, shell, cx)) = with_bodies(&mut app, doc, vec![]) else { return };
    run_id(cx, "describe-model");
    let after = |cx: &mut VisualTestContext, keys: &str| {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        cx.read(|cx| shell.read(cx).described.as_ref().unwrap().scroll.offset().y.as_f32())
    };
    let (end, page) = cx.read(|cx| {
        let scroll = &shell.read(cx).described.as_ref().unwrap().scroll;
        (scroll.max_offset().y.as_f32(), scroll.bounds().size.height.as_f32() - 40.)
    });
    assert!(end > 2. * page && page > 300., "{end} {page}");
    assert_eq!(after(cx, "up"), 0., "already at the top");
    assert_eq!(after(cx, "down down down up"), -80.);
    assert_eq!(after(cx, "pagedown"), -80. - page);
    assert_eq!(after(cx, "pageup"), -80.);
    assert_eq!(after(cx, "end"), -end);
    assert_eq!(after(cx, "down"), -end, "already at the end");
    assert_eq!(after(cx, "ctrl-up"), -end, "a chord is not a scroll");
    assert_eq!(after(cx, "home"), 0.);
}

#[test]
fn an_empty_model_says_there_is_nothing() {
    let mut app = TestAppContext::single();
    let (v, _, cx) = bare(&mut app);
    let text = cx.read(|cx| describe(v.read(cx), "Bracket").text());
    assert!(text.contains("- No bodies, no features\n"), "{text}");
    assert!(text.contains("Bodies\n- No bodies\n\nFeatures\n- No features\n"), "{text}");
    run_id(cx, "describe-selection");
    assert_eq!(cx.read(crate::overlay::toasts), ["Nothing selected"]);
}

#[test]
fn the_selection_is_told_with_sizes_and_centers() {
    let mut app = TestAppContext::single();
    let Some((v, _, cx)) = open(&mut app) else { return };
    let face = |body: &str, face| Pick::Face { body: body.into(), face, point: [0.; 3], normal: [0., 0., 1.] };
    let said = |picks: Vec<Pick>, cx: &mut VisualTestContext| {
        cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(picks, cx)));
        cx.read(|cx| super::describe_selection(v.read(cx)))
    };
    assert_eq!(
        said(vec![Pick::Body { body: "b".into() }, face("a", 0), face("a", 1)], cx),
        "Tray, 14.5 by 2.75 by 12.75 millimeters, center at minus 13.75, 3.625, 2.375 millimeters. \
         2 faces on Lid, 5.5 by 11.25 by 1 millimeters, center at 6.25, minus 1.625, 2 millimeters"
    );
    assert!(said(vec![face("a", 0), face("b", 1)], cx).starts_with("2 faces, "));
}

#[test]
fn the_last_message_comes_back_without_its_button() {
    use crate::overlay::{toast, toasts, Toast};
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    run_id(cx, "show-last-message");
    run_id(cx, "show-last-message");
    assert_eq!(cx.read(toasts).last().unwrap(), "No messages yet");
    cx.update(|_, cx| toast(cx, Toast::info("Lid moved").with_action("undo", "Undo", |_, _| {})));
    cx.executor().advance_clock(std::time::Duration::from_secs(60));
    cx.run_until_parked();
    run_id(cx, "show-last-message");
    assert_eq!(cx.read(toasts).last().unwrap(), "Lid moved");
}

#[test]
fn projection_and_selection_mode_go_round() {
    use crate::selection::Filter;
    use crate::viewport::Projection;
    let mut app = TestAppContext::single();
    let (v, _, cx) = bare(&mut app);
    let start = cx.read(|cx| (v.read(cx).display().projection, v.read(cx).filter()));
    let mut seen = vec![];
    for _ in 0..3 {
        run_id(cx, "persp");
        run_id(cx, "selmode");
        seen.push(cx.read(|cx| (v.read(cx).display().projection, v.read(cx).filter())));
    }
    assert_eq!(seen[2], start);
    for p in Projection::ALL {
        assert!(seen.iter().any(|s| s.0 == p), "{p:?}");
    }
    for f in [Filter::Auto, Filter::Faces, Filter::Bodies] {
        assert!(seen.iter().any(|s| s.1 == f), "{f:?}");
    }
}
