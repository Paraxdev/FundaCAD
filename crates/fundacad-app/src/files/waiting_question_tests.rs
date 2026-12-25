use gpui::{Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;

use crate::files;
use crate::overlay::asking;
use crate::shell::test_app;

fn shown(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| asking(cx)).map(|(q, _)| q.to_string())
}

fn click(i: usize, cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let at = cx.debug_bounds(["confirm-choice-0", "confirm-choice-1", "confirm-choice-2"][i]).expect("drawn").center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

/// Unsaved work, a quit that asks, then two files handed over from outside, then Cancel.
fn two_files_waiting_behind_quit(cx: &mut TestAppContext, first: usize) {
    let Some((files, viewport, cx)) = test_app::open(cx, None) else { return };
    cx.update(|_, cx| crate::shell::mac_menu::install(cx));
    let dir = std::env::temp_dir().join(format!("funda-waiting-{first}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (lid, cup) = (dir.join("Lid.funda"), dir.join("Cup.funda"));
    for p in [&lid, &cup] {
        files::write(p, &files::new_document(), None).unwrap();
    }
    cx.update(|_, cx| {
        let edit = |d: &mut fundacad_client::Doc| {
            d.insert("parameters".into(), json!({ "width": 12.5 }));
            Ok(())
        };
        viewport.update(cx, |v, cx| v.edit(edit, cx)).unwrap();
    });
    cx.run_until_parked();
    assert!(!cx.simulate_quit_request());
    cx.run_until_parked();
    for p in [&lid, &cup] {
        cx.update(|window, cx| files::drop::open_paths(vec![p.clone()], window, cx));
        cx.run_until_parked();
    }
    click(2, cx);
    assert!(shown(cx).unwrap().contains("Lid.funda"));
    click(first, cx);
    if first == 0 {
        assert_eq!(shown(cx), None, "nothing is unsaved, Cup opens without asking");
        assert!(cx.update(|_, cx| files.read(cx).is_at(&cup) && !files.read(cx).dirty()));
    } else {
        assert!(shown(cx).unwrap().contains("Cup.funda"), "still unsaved, so it still asks");
        click(1, cx);
        assert_eq!(shown(cx), None);
        assert!(cx.update(|_, cx| files.read(cx).dirty()));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[gpui::test]
fn a_waiting_discard_question_is_not_asked_once_nothing_is_unsaved(cx: &mut TestAppContext) {
    two_files_waiting_behind_quit(cx, 0);
}

#[gpui::test]
fn a_waiting_discard_question_is_still_asked_while_work_is_unsaved(cx: &mut TestAppContext) {
    two_files_waiting_behind_quit(cx, 1);
}
