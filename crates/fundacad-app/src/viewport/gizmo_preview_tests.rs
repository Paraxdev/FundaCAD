use std::sync::Arc;

use glam::Vec3;
use gpui::{AppContext as _, TestAppContext};
use serde_json::{json, Value};

use super::Handle;
use crate::viewport::scene::tests::block;
use crate::viewport::scene::Body;
use crate::viewport::{ToolRun, Viewport};

fn mv(kind: &str, dx: f64) -> Value {
    json!({"id": "move3", "type": kind, "bodies": ["b2", "b7"], "dx": dx, "dy": -4.5, "dz": 1.5, "rz": 30.0})
}

/// No engine runs here, so every write a step tries leaves "open a document first" in `message`.
#[test]
fn a_body_move_drag_writes_nothing_until_release_and_its_move_field_follows() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let bodies: Vec<Arc<Body>> = [("b1", -30.0), ("b2", 5.0), ("b7", 42.0)]
                .map(|(id, x)| {
                    Arc::new(Body {
                        id: id.into(),
                        ..block(Vec3::new(x, 3.0, -2.0), Vec3::new(x + 12.5, 9.0, 4.0), "ex1")
                    })
                })
                .to_vec();
            v.show(&bodies);
            v.tool = Some(ToolRun::new(Default::default(), "Move".into(), "Add Move 3".into(), "move3".into(), vec![]));
            v.gizmo.last = Some(Handle::Arrow(0));
            let start = mv("move", 2.5);
            let changes = v.changes();
            assert_eq!(v.move_typed(), None);
            for i in 1..=6 {
                let next = mv("move", 2.5 + 7.25 * i as f64);
                v.gizmo_step(&start, &next, cx);
                assert_eq!((v.message.clone(), v.changes(), v.move_ticks()), (None, changes, i));
                // No Enter or release yet, so MOVE counts the whole move.
                assert_eq!(v.move_typed(), Some([2.5 + 7.25 * i as f64, 0.0, 1.0]));
                let (moved, m) = v.moved_bodies().unwrap();
                assert_eq!(moved, vec![false, true, true]);
                assert_eq!(m, crate::viewport::move_preview::carry(&start, &next));
            }
            v.move_preview_release(true, cx);
            assert!(v.message.take().is_some(), "the release writes once");
            assert_eq!((v.moved_bodies(), v.move_ticks()), (None, 0));
            v.gizmo_step(&start, &mv("move", 9.0), cx);
            v.move_preview_release(false, cx);
            assert_eq!((v.message.clone(), v.moved_bodies()), (None, None));
            v.gizmo_step(&mv("duplicate", 2.5), &mv("duplicate", 9.0), cx);
            assert!(v.message.is_some(), "a copy is written at once");
            assert_eq!(v.moved_bodies(), None);
        })
    });
}
