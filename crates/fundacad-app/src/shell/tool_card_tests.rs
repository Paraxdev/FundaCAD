use gpui::KeyContext;

use super::{item_picks, plane_picks, typed_elsewhere, typing};
use crate::selection::{Pick, Selection};

#[test]
fn a_dialog_or_a_field_keeps_enter_and_tab_from_the_running_tool() {
    let ctx = |s: &str| KeyContext::parse(s).unwrap();
    assert!(!typed_elsewhere(&[ctx("Workspace"), ctx("Viewport")]));
    assert!(typed_elsewhere(&[ctx("Workspace"), ctx("Modal")]));
    assert!(typed_elsewhere(&[ctx("Palette"), ctx("Input")]));
    assert!(typed_elsewhere(&[ctx("Workspace"), ctx("Home")]));
}

#[test]
fn a_page_over_the_model_keeps_its_keys_and_leaves_escape_to_the_menus() {
    let covered = [KeyContext::parse("Workspace Covered").unwrap()];
    assert!(typed_elsewhere(&covered));
    assert!(!typing(&covered));
}

#[test]
fn a_plane_tool_leaves_a_curved_selected_face_out_and_asks_for_a_pick() {
    let face = |f: u32| Pick::Face { body: "b0".into(), face: f, point: [0.0; 3], normal: [0.0, 0.0, 1.0] };
    let sel = Selection { picks: vec![face(1), face(2), Pick::Plane { id: "XY".into() }] };
    let flat = |p: &Pick| matches!(p, Pick::Face { face: 1, .. });
    assert_eq!(plane_picks("offset-plane", &sel, flat).picks, vec![face(1), Pick::Plane { id: "XY".into() }]);
    assert_eq!(plane_picks("datum-plane", &sel, flat).picks.len(), 2);
    assert_eq!(plane_picks("midplane", &sel, flat).picks, vec![face(1), Pick::Plane { id: "XY".into() }]);
    assert_eq!(plane_picks("axis-cylinder", &sel, flat).picks[0], face(2), "only a round face has an axis");
    assert_eq!(plane_picks("extrude", &sel, flat), sel);
}

#[test]
fn items_keys_map_to_bodies_planes_and_sketches() {
    let doc = serde_json::json!({ "features": [
        {"id": "s3", "type": "sketch"},
        {"id": "d2", "type": "datumPlane"},
        {"id": "e5", "type": "extrude"},
    ]})
    .as_object()
    .cloned()
    .unwrap();
    let keys: Vec<String> =
        ["b:b9", "o:YZ", "f:s3", "f:d2", "f:e5", "f:gone", "b9", "b:s3"].iter().map(|k| k.to_string()).collect();
    assert_eq!(
        item_picks(&doc, &keys),
        vec![
            Pick::Body { body: "b9".into() },
            Pick::Plane { id: "YZ".into() },
            Pick::Sketch { feature: "s3".into() },
            Pick::Plane { id: "d2".into() },
            Pick::Body { body: "s3".into() },
        ]
    );
    assert_eq!(item_picks(&doc, &[]), vec![]);
}

#[test]
fn a_tool_start_claims_commits_or_refuses_by_what_runs() {
    use super::{ambient_step, Step};
    assert_eq!(ambient_step(None, "move"), Step::Start);
    assert_eq!(ambient_step(None, "fillet"), Step::Start);
    assert_eq!(ambient_step(Some(("move", true)), "move"), Step::Claim);
    assert_eq!(ambient_step(Some(("move", true)), "fillet"), Step::CommitFirst);
    assert_eq!(ambient_step(Some(("move", true)), "boolean-union"), Step::CommitFirst);
    assert_eq!(ambient_step(Some(("move", false)), "move"), Step::Busy);
    assert_eq!(ambient_step(Some(("fillet", false)), "move"), Step::Busy);
    assert_eq!(ambient_step(Some(("fillet", false)), "fillet"), Step::Busy);
    assert_eq!(ambient_step(Some(("duplicate", true)), "move"), Step::CommitFirst);
    assert_eq!(ambient_step(Some(("duplicate", true)), "duplicate"), Step::CommitFirst);
}

#[test]
fn the_rows_of_a_tool_scroll_to_the_field_tab_reaches() {
    use crate::inspector::Row;
    let mut app = gpui::TestAppContext::single();
    let Some((v, shell, cx)) =
        crate::shell::regions::tests::with_bodies(&mut app, crate::files::new_document(), vec![])
    else {
        return;
    };
    cx.update(|_, cx| crate::ui::reach::init(cx));
    cx.update(|window, cx| crate::commands::run("primitive-box", window, cx));
    cx.run_until_parked();
    let fields: Vec<&'static str> = cx.read(|cx| {
        let doc = v.read(cx).doc().unwrap();
        let id = v.read(cx).running().unwrap().feature.clone();
        let rows = shell.read(cx).tool_rows(doc, &id, cx);
        rows.iter()
            .filter_map(|r| match r {
                Row::Number(n) => Some(&*format!("inspector-field:{}", n.field).leak()),
                _ => None,
            })
            .collect()
    });
    let hidden = |cx: &mut gpui::VisualTestContext, f: &'static str| {
        let (rows, at) = (cx.debug_bounds("tool-rows").unwrap(), cx.debug_bounds(f).unwrap());
        at.top() < rows.top() || at.bottom() > rows.bottom()
    };
    let crowded = [420., 380., 350., 330., 310., 290.].into_iter().any(|h| {
        cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(h)));
        cx.run_until_parked();
        fields.iter().any(|f| hidden(cx, f))
    });
    assert!(crowded, "every row fits, {fields:?}");
    let first = cx.debug_bounds(fields[0]).unwrap().center();
    cx.simulate_click(first, gpui::Modifiers::none());
    for keys in ["tab", "shift-tab"] {
        let mut met = 0;
        for _ in 0..fields.len() {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            if let Some(f) = fields.iter().find(|f| crate::ui::reach::focused_is(cx, f)) {
                assert!(!hidden(cx, f), "{keys} {f}");
                met += 1;
            }
        }
        assert!(met + 1 >= fields.len(), "{keys} met {met} of {fields:?}");
    }
}
