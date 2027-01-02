use glam::Vec3;
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use crate::shell::test_app::{open, wait};
use crate::viewport::{edges, Viewport};

/// A cup of creased sides without a lid, off the origin. Its walls meet at corners, so no patch leaves all four upright.
fn cup() -> Value {
    let corners = [[3, 4], [23, 4], [23, 14], [3, 14]];
    let points: Vec<[i32; 3]> = [0, 8].iter().flat_map(|z| corners.map(|[x, y]| [x, y, *z])).collect();
    let creases: Vec<[i32; 2]> =
        (0..4).flat_map(|k| [[k, (k + 1) % 4], [k + 4, (k + 1) % 4 + 4], [k, k + 4]]).collect();
    json!({"id": "cup", "type": "freeform", "points": points, "creases": creases, "result": "surface",
        "faces": [[3, 2, 1, 0], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]]})
}

fn settled(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    wait("the engine", cx, |cx| v.read(cx).shows_model() && !v.read(cx).building());
}

/// Where the marked edges have their middle and what each is called.
fn marked(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Vec<(Vec3, String)> {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let middle = |body: usize, edge: usize| edges::midpoint(&v.picking.lines()[body][edge]).unwrap();
        v.patch_misses().into_iter().map(|m| (middle(m.body, m.edge), m.label)).collect()
    })
}

#[gpui::test]
fn an_edge_the_patch_cannot_meet_is_marked_while_the_step_is_edited(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let rim = [[13, 4, 8], [23, 9, 8], [13, 14, 8], [3, 9, 8]]
        .map(|p| json!({"kind": "edge", "body": "body1", "by": "nearest", "point": p}));
    let patch = json!({"id": "p", "type": "fillSurface", "edges": rim, "continuity": "tangent", "touch": [rim[0]]});
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), json!([cup(), patch]));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    settled(&v, cx);

    let said = cx.update(|_, cx| v.read(cx).reported.misses.len());
    assert!(said > 0, "the walls ask for two directions at a corner");
    assert!(marked(&v, cx).is_empty() && cx.debug_bounds("patch-miss").is_none(), "nothing while no tool runs");
    let note = cx.update(|_, cx| v.read(cx).feature_issues()[0].message.clone());
    assert!(note.contains(&format!("{said} edge")), "{note}");

    assert!(cx.update(|window, cx| v.update(cx, |v, cx| v.open_step("p", window, cx))));
    settled(&v, cx);
    assert!(cx.update(|_, cx| v.read(cx).arm().is_some()), "the pick rolls the model back to before the patch");
    let marks = marked(&v, cx);
    assert_eq!(marks.len(), said);
    for (mid, label) in &marks {
        assert!(label.ends_with("° off tangent"), "{label}");
        assert!((mid.z - 8.0).abs() < 1e-3 && mid.y > 5.0, "{mid} is on the rim and not the edge set to Touch");
    }
    assert!(cx.debug_bounds("patch-miss").is_some());

    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.set_arm(None, cx);
            v.run_edit(|_, d| crate::inspector::set_option(d, "p", "continuity", &json!("touch")).unwrap(), cx)
        })
    });
    settled(&v, cx);
    wait("the marks go", cx, |cx| v.read(cx).patch_misses().is_empty());
}
