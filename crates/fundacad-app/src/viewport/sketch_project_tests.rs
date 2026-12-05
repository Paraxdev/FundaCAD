use gpui::{point, px, size, Bounds};

use serde_json::json;

use super::{chips_at, projected_curves, ProjectUi, Valve, STREAK};

fn tripped(ui: &mut ProjectUi, changes: u64) {
    for _ in 0..STREAK {
        assert_eq!(ui.valve(changes, true), Valve::Apply);
        ui.streak += 1;
    }
    assert_eq!(ui.valve(changes, true), Valve::Paused);
    assert_eq!(ui.valve(changes, true), Valve::Skip);
}

#[test]
fn a_flapping_projection_pauses_once_and_a_persons_edit_rearms_it() {
    let mut ui = ProjectUi::default();
    tripped(&mut ui, 0);
    assert_eq!(ui.valve(1, true), Valve::Apply);
    tripped(&mut ui, 1);
}

#[test]
fn a_quiet_rebuild_rearms_the_valve() {
    let mut ui = ProjectUi::default();
    tripped(&mut ui, 0);
    assert_eq!(ui.valve(0, false), Valve::Skip);
    assert_eq!(ui.valve(0, true), Valve::Apply);
}

#[test]
fn the_chips_centre_on_the_view_by_their_own_width() {
    let view = Bounds::new(point(px(100.), px(40.)), size(px(800.), px(600.)));
    assert_eq!(chips_at(view, 300.), point(px(350.), px(50.)));
    assert_eq!(chips_at(view, 420.), point(px(290.), px(50.)));
}

#[test]
fn each_asked_edge_gets_its_own_curves_and_one_failure_fails_the_offset() {
    let ok =
        |x: f64| json!({"ok": true, "curves": [{"curve": {"kind": "line", "x1": x, "y1": 0, "x2": x + 1.0, "y2": 0}}]});
    let m = json!({"results": [ok(0.0), ok(5.0)]}).as_object().cloned().unwrap();
    let got = projected_curves(Ok(m), 2).unwrap();
    assert_eq!(got.len(), 2);
    assert_eq!(got[1][0]["curve"]["x1"], 5.0);
    let bad = json!({"results": [ok(0.0), {"ok": false, "error": {"message": "no edge there"}}]});
    assert_eq!(projected_curves(Ok(bad.as_object().cloned().unwrap()), 2), Err("no edge there".to_string()));
    assert_eq!(projected_curves(Err("gone".into()), 1), Err("gone".to_string()));
}
