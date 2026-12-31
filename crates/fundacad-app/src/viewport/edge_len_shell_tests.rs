//! Real keys and clicks through the whole shell, to the typed length and back.

use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use crate::selection::Pick;
use crate::shell::test_app::{open, wait};
use crate::viewport::inspecting::Card;
use crate::viewport::Viewport;

struct Rig<'a> {
    v: Entity<Viewport>,
    cx: &'a mut VisualTestContext,
}

fn features() -> Value {
    json!([
        {"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0},
        {"id": "f2", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0,
         "rx": 0.0, "ry": 0.0, "rz": 0.0}
    ])
}

fn rig(app: &mut TestAppContext) -> Option<Rig<'_>> {
    let (_files, v, cx) = open(app, None)?;
    cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(1100.)));
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), features());
    doc.insert("bodyIds".into(), json!({"f1:0": "body1"}));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let mut r = Rig { v, cx };
    r.built();
    Some(r)
}

impl Rig<'_> {
    fn act<T>(&mut self, f: impl FnOnce(&mut Viewport, &mut gpui::Context<Viewport>) -> T) -> T {
        self.cx.update(|_, cx| self.v.update(cx, f))
    }
    fn built(&mut self) {
        let v = self.v.clone();
        wait("the build", self.cx, |cx| v.read(cx).shows_model() && !v.read(cx).len_unbuilt());
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    fn click(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        self.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    /// The middle of a visible edge `long` mm long.
    fn edge(&mut self, long: f32) -> Point<Pixels> {
        self.act(|v, _| {
            v.scene.bodies[0].warm_sharpness();
            let mid = |l: &Vec<glam::Vec3>| {
                let (a, b) = (l[0], l[l.len() - 1]);
                let at = a.lerp(b, 0.45);
                ((a.distance(b) - long).abs() < 1e-2 && v.sees(at)).then(|| v.to_screen(at)).flatten()
            };
            v.picking.lines()[0].iter().find_map(mid).expect("an edge in view")
        })
    }
    fn feature(&mut self, i: usize) -> Value {
        self.act(|v, _| v.doc().unwrap()["features"][i].clone())
    }
    fn text(&mut self) -> Option<String> {
        self.act(|v, _| v.len_readout().map(|r| r.text))
    }
}

#[gpui::test]
fn typed_keys_set_the_length_of_a_clicked_edge(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let at = r.edge(30.0);
    r.click(at);
    assert!(matches!(r.act(|v, _| v.selection().picks.clone())[..], [Pick::Edge { .. }]));
    r.cx.simulate_keystrokes("2 5 . 5");
    assert_eq!(r.text().as_deref(), Some("25.5|"));
    r.cx.simulate_keystrokes("escape");
    assert_eq!((r.text(), r.feature(0)["length"].as_f64()), (None, Some(30.0)));
    r.cx.simulate_keystrokes("5 enter");
    r.built();
    assert_eq!(r.feature(0)["length"].as_f64(), Some(5.0));
    r.cx.simulate_keystrokes("ctrl-z");
    r.built();
    assert_eq!(r.act(|v, _| v.doc().unwrap()["features"].clone()), features());

    crate::settings::write("unit", &"in");
    let at = r.edge(18.0);
    r.click(at);
    r.cx.simulate_keystrokes("1 enter");
    r.built();
    crate::settings::write("unit", &"mm");
    assert!((r.feature(0)["width"].as_f64().unwrap() - 25.4).abs() < 1e-9, "{}", r.feature(0));
}

#[gpui::test]
fn the_length_in_the_measure_card_opens_the_same_box(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.act(|v, cx| v.open_card(Some(Card::Measure), cx));
    let at = r.edge(18.0);
    r.click(at);
    r.cx.simulate_keystrokes("7");
    assert_eq!(r.text(), None, "Measure keeps its keys");
    let row = r.cx.debug_bounds("measure:size").expect("the length can be clicked").center();
    r.click(row);
    assert_eq!(r.text().as_deref(), Some("18"));
    r.cx.simulate_keystrokes("7 enter");
    r.built();
    assert_eq!(r.feature(0)["width"].as_f64(), Some(7.0));
}
