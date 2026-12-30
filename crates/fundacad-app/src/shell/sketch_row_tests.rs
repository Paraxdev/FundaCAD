use gpui::{px, Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::super::test_app::{open_shell, wait};
use super::super::Shell;
use crate::viewport::Viewport;

struct Rig<'a> {
    v: Entity<Viewport>,
    s: Entity<Shell>,
    cx: &'a mut VisualTestContext,
}

/// A block with a round boss, its top 11 up, and a datum plane.
fn rig(app: &mut TestAppContext) -> Option<Rig<'_>> {
    let (_files, v, s, cx) = open_shell(app, None)?;
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut doc = crate::files::new_document();
    let features = json!([
        {"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0},
        {"id": "p2", "type": "datumPlane", "plane": "XZ", "offset": 4.5},
        {"id": "s3", "type": "sketch", "plane": "XY",
         "entities": [{"type": "circle", "id": "c1", "x": 1.0, "y": 2.0, "radius": 3.0}]},
        {"id": "f4", "type": "extrude", "sketch": "s3", "distance": 11.0, "operation": "join"}
    ]);
    doc.insert("features".into(), features);
    doc.insert("bodyIds".into(), json!({"f1:0": "body1"}));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let seen = v.clone();
    wait("the model", cx, |cx| {
        let v = seen.read(cx);
        v.shows_model() && !v.bodies().is_empty()
    });
    let mut r = Rig { v, s, cx };
    r.pick();
    Some(r)
}

impl Rig<'_> {
    fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    fn pick(&mut self) {
        self.cx.update(|_, cx| self.v.update(cx, |v, cx| v.wait_for_plane(cx)));
        self.redraw();
    }
    fn click(&mut self, selector: &'static str) {
        let at = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.cx.simulate_click(at, Modifiers::none());
        self.redraw();
    }
    /// The plane of the sketch now open, None while none is, or while the pick still waits.
    fn plane(&mut self) -> Option<Value> {
        self.cx.update(|_, cx| {
            let v = self.v.read(cx);
            let last = v.doc()?["features"].as_array()?.last()?.clone();
            (v.sketching() && !v.picking_plane()).then(|| last["plane"].clone())
        })
    }
    fn said(&mut self) -> String {
        self.cx.update(|_, cx| self.v.read(cx).step_said()).unwrap_or_default()
    }
}

#[gpui::test]
fn an_origin_plane_row_in_items_starts_the_waiting_sketch(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.click("row-b:body1");
    assert_eq!((r.plane(), r.said().as_str()), (None, "That row is a body, this step needs a plane or a flat face"));
    r.click("row-o:YZ");
    assert_eq!(r.plane(), Some(json!("YZ")));
    let picked = r.cx.update(|_, cx| r.v.read(cx).selection().picks.clone());
    assert!(picked.is_empty(), "{picked:?}");
}

#[gpui::test]
fn a_datum_plane_step_in_history_starts_the_waiting_sketch_on_it(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.click("step-s3");
    assert!(r.plane().is_none() && r.said().contains("a sketch"), "{}", r.said());
    assert!(r.cx.update(|_, cx| r.s.read(cx).timeline.rows.keys.is_empty()), "the pick took the click");
    r.click("step-p2");
    let plane = crate::sketch::Plane::from_spec(&r.plane().expect("a sketch")).unwrap();
    assert!((plane.origin.y.abs() - 4.5).abs() < 1e-6 && plane.n.y.abs() > 0.999, "{plane:?}");
}

#[gpui::test]
fn a_flat_face_row_starts_the_waiting_sketch_and_a_round_one_is_refused(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.cx.update(|_, cx| r.s.update(cx, |s, _| s.items_tab = 1));
    r.redraw();
    let (top, side) = r.cx.update(|_, cx| {
        let body = &r.v.read(cx).bodies()[0];
        let normals = body.normals.as_ref().unwrap();
        let up = |want: f32| {
            let v = (0..normals.len() / 3).find(|v| normals[v * 3 + 2] == want && body.positions[v * 3 + 2] == 11.0);
            let t = body.indices.chunks_exact(3).position(|t| t.contains(&(v.unwrap() as u32))).unwrap();
            &*format!("geo-f:body1:{}", body.face_ids[t]).leak()
        };
        (up(1.0), up(0.0))
    });
    r.click(side);
    assert_eq!((r.plane(), r.said().as_str()), (None, "That row is a face, this step needs a plane or a flat face"));
    r.click(top);
    let plane = r.plane().unwrap_or_else(|| panic!("no sketch, {}", r.said()));
    assert_eq!((plane["origin"][2].as_f64(), &plane["normal"]), (Some(11.0), &json!([0.0, 0.0, 1.0])), "{plane}");
}
