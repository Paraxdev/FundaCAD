//! The node editor and its gradient bar driven by pointer and key events in a window of the whole shell.

use gpui::{
    point, px, AppContext as _, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
};
use serde_json::json;

use super::{field_id, graph_of, to_window, Drag, Editor};
use crate::shell::render_dock::materials::mat_library;
use crate::viewport::finger_tests::Hand;
use crate::viewport::material::{Doc, LIBRARY_KEY};
use crate::viewport::shader_curve;
use crate::viewport::shader_graph::{self, layout, Edit, Graph, LIBRARY};
use crate::viewport::shader_ramp::Stops;
use crate::viewport::Viewport;

pub const MATERIAL: &str = "m-a";

/// A noise feeding a gradient feeding the material, and a math node wired to nothing.
fn doc() -> Doc {
    let mut d = crate::files::new_document();
    d.insert(LIBRARY_KEY.into(), json!([{"id": MATERIAL, "name": "A", "color": "#808080"}]));
    for (kind, pos) in [("noise", (-700.0, 35.0)), ("colorramp", (-350.0, 0.0)), ("math", (-690.0, 420.0))] {
        shader_graph::apply(&mut d, MATERIAL, &Edit::Add { kind: kind.into(), pos }).unwrap();
    }
    let g = shader_graph::of_doc(Some(&d), MATERIAL).unwrap();
    let id = |k: &str| g.nodes.iter().find(|n| n.kind == k).unwrap().id.clone();
    let links =
        [(id("noise"), id("colorramp"), "t"), (id("colorramp"), g.principled().unwrap().id.clone(), "baseColor")];
    for (from, to, input) in links {
        shader_graph::apply(&mut d, MATERIAL, &Edit::Link { from, to, input: input.into() }).unwrap();
    }
    d
}

pub struct Rig<'a> {
    pub cx: &'a mut VisualTestContext,
    pub vp: Entity<Viewport>,
}

/// None where there is no engine to open a document in.
pub fn rig(app: &mut TestAppContext) -> Option<Rig<'_>> {
    if super::tests::no_engine() {
        return None;
    }
    // The engine's replies wake the app from a thread of their own.
    app.executor().allow_parking();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::settings::init(cx);
        crate::i18n::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        crate::prefs::install(cx);
        crate::commands::bind(cx);
        crate::diag::init(cx);
        crate::home::init(cx, false);
        crate::files::set_startup(cx, Vec::new());
        // No pictures over the cards, so no test asks for a GPU device.
        cx.set_global(Editor { hide_previews: true, ..Editor::default() });
    });
    let vp = app.new(|_| Viewport::new());
    let shown = vp.clone();
    let (_, cx) = app.add_window_view(|window, cx| {
        crate::shell::Shell::new(shown, crate::document::Document::named("nodes".into()), window, cx)
    });
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut r = Rig { cx, vp };
    r.open(doc());
    r.show_editor();
    Some(r)
}

impl Rig<'_> {
    pub fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    pub fn run(&mut self, command: &str) {
        self.cx.update(|window, cx| crate::commands::run(command, window, cx));
        self.redraw();
    }
    pub fn open(&mut self, d: Doc) {
        let vp = self.vp.clone();
        self.cx.update(|_, cx| {
            vp.update(cx, |v, cx| {
                v.open_doc(d, cx).unwrap();
                v.ignore_builds();
            })
        });
        self.redraw();
    }
    /// The Render workspace with the material in the editor, which opening a document leaves.
    pub fn show_editor(&mut self) {
        self.run("workspace-render");
        self.cx.update(|_, cx| super::open(MATERIAL.into(), cx));
        self.redraw();
        self.redraw();
    }
    pub fn show_panel(&mut self) {
        self.run("render-tab-material");
        self.cx.update(|_, cx| mat_library::set_picks(mat_library::only(MATERIAL), cx));
        self.redraw();
        self.redraw();
    }
    pub fn picker(&mut self) -> bool {
        self.cx.update(|_, cx| super::source_picker::is_open(cx))
    }
    pub fn ed(&mut self) -> Editor {
        self.cx.update(|_, cx| cx.global::<Editor>().clone())
    }
    pub fn graph(&mut self) -> Graph {
        let vp = self.vp.clone();
        self.cx.update(|_, cx| graph_of(&vp, MATERIAL, cx).unwrap().0)
    }
    pub fn doc(&mut self) -> Doc {
        let vp = self.vp.clone();
        self.cx.update(|_, cx| vp.read(cx).doc().cloned().unwrap())
    }
    pub fn undo(&mut self) {
        let vp = self.vp.clone();
        self.cx.update(|_, cx| vp.update(cx, |v, cx| v.undo(cx)));
        self.redraw();
    }
    pub fn id(&mut self, kind: &str) -> String {
        self.graph().nodes.iter().find(|n| n.kind == kind).unwrap().id.clone()
    }
    pub fn has(&mut self, kind: &str) -> bool {
        self.graph().nodes.iter().any(|n| n.kind == kind)
    }
    pub fn at(&mut self, p: (f32, f32)) -> Point<Pixels> {
        let e = self.ed();
        to_window(&e, e.area.origin, p)
    }
    pub fn header(&mut self, kind: &str) -> Point<Pixels> {
        let id = self.id(kind);
        let g = self.graph();
        let n = g.node(&id).unwrap();
        let (x, y, w, _) = layout::rect(n);
        self.at((x + w / 3.0, y + layout::top(n) + layout::HEADER / 2.0))
    }
    pub fn output(&mut self, kind: &str) -> Point<Pixels> {
        let id = self.id(kind);
        let a = layout::output_socket(self.graph().node(&id).unwrap()).unwrap();
        self.at(a)
    }
    /// How far, in graph units, the math node is from lying with its middle on the wire into the gradient.
    pub fn off_wire(&mut self) -> (f32, f32) {
        let g = self.graph();
        let (noise, ramp, math) = (self.id("noise"), self.id("colorramp"), self.id("math"));
        let a = layout::output_socket(g.node(&noise).unwrap()).unwrap();
        let b = layout::input_socket(g.node(&ramp).unwrap(), "t").unwrap();
        let mid = layout::curve(a, b, 2)[1];
        let (x, y, w, h) = layout::rect(g.node(&math).unwrap());
        (mid.0 - x - w / 2.0, mid.1 - y - h / 2.0)
    }
    /// A press on the math node dragged onto the wire and still held.
    pub fn over_wire(&mut self) -> Point<Pixels> {
        let (from, (dx, dy), z) = (self.header("math"), self.off_wire(), self.ed().zoom);
        let to = from + point(px(dx * z), px(dy * z));
        self.down(from);
        self.held(to);
        assert!(self.ed().into.is_some(), "the wire under the node is lit");
        to
    }
    /// A wire pulled from the math node's output and still held.
    pub fn pull(&mut self) -> Point<Pixels> {
        let from = self.output("math");
        let to = from + point(px(60.), px(-37.));
        self.down(from);
        self.held(to);
        assert!(matches!(self.ed().drag, Drag::Link { .. }));
        to
    }
    pub fn down(&mut self, p: Point<Pixels>) {
        self.bare(p);
        self.cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
        self.redraw();
    }
    pub fn held(&mut self, p: Point<Pixels>) {
        self.cx.simulate_mouse_move(p, MouseButton::Left, Modifiers::default());
        self.redraw();
    }
    pub fn bare(&mut self, p: Point<Pixels>) {
        self.cx.simulate_mouse_move(p, None, Modifiers::default());
        self.redraw();
    }
    pub fn up(&mut self, p: Point<Pixels>) {
        self.cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::default());
        self.redraw();
    }
    pub fn click(&mut self, p: Point<Pixels>) {
        self.down(p);
        self.up(p);
    }
    pub fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        self.down(from);
        self.held(to);
        self.up(to);
    }
    pub fn keys(&mut self, k: &str) {
        self.cx.simulate_keystrokes(k);
        self.redraw();
    }
    /// The id of the gradient's control in the node.
    pub fn node_control(&mut self) -> String {
        field_id(&self.id("colorramp"), "stops")
    }
    /// The point `f` along the gradient control's `part`, its bar, its row or its remove button.
    pub fn on(&mut self, control: &str, part: &str, f: f32) -> Point<Pixels> {
        let name: &'static str = format!("{control}-{part}").leak();
        let b = self.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} drawn"));
        point(b.origin.x + b.size.width * f, b.center().y)
    }
    pub fn stops(&mut self) -> Stops {
        let id = self.id("colorramp");
        shader_graph::stops(self.graph().node(&id).unwrap().text("stops"))
    }
    /// The stops' places in hundredths.
    pub fn places(&mut self) -> Vec<i32> {
        self.stops().iter().map(|s| (s.0 * 100.0).round() as i32).collect()
    }
}

const PANEL: &str = "rd-sub-baseColor-stops";

#[gpui::test]
fn a_node_let_go_over_a_wire_is_spliced_in_one_step_and_esc_leaves_the_graph(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let before = r.doc();
    let to = r.over_wire();
    r.keys("escape");
    assert_eq!((r.ed().drag, r.ed().into), (Drag::None, None));
    r.up(to);
    assert_eq!(r.doc(), before);
    let to = r.over_wire();
    r.up(to);
    let (ramp, math) = (r.id("colorramp"), r.id("math"));
    assert_eq!(r.graph().node(&ramp).unwrap().links.get("t"), Some(&math));
    r.undo();
    assert_eq!(r.doc(), before);
}

#[gpui::test]
fn a_pulled_wire_ends_on_release_on_esc_and_on_a_lost_mouse_up(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let before = r.doc();
    let to = r.pull();
    r.up(to);
    assert_eq!((r.ed().drag, r.picker()), (Drag::None, true));
    r.keys("escape");
    let to = r.pull();
    r.keys("escape");
    assert_eq!(r.ed().drag, Drag::None);
    r.up(to);
    let to = r.pull();
    r.bare(to + point(px(5.), px(0.)));
    assert_eq!(r.ed().drag, Drag::None, "the release was lost");
    assert_eq!(r.doc(), before);
}

#[gpui::test]
fn a_wire_pulled_off_its_input_is_back_after_a_lost_mouse_up(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let before = r.doc();
    let ramp = r.id("colorramp");
    let b = layout::input_socket(r.graph().node(&ramp).unwrap(), "t").unwrap();
    let from = r.at(b);
    r.down(from);
    r.held(from + point(px(-40.), px(50.)));
    assert_ne!(r.doc(), before, "the wire is off its input");
    r.bare(from + point(px(-45.), px(50.)));
    assert_eq!(r.ed().drag, Drag::None);
    assert_eq!(r.doc(), before);
}

#[gpui::test]
fn a_node_whose_mouse_up_was_lost_stays_where_it_was_dragged_without_a_splice(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let (links, before, math) = (r.graph().links(), r.doc(), r.id("math"));
    let to = r.over_wire();
    let at = r.graph().node(&math).unwrap().pos;
    r.bare(to + point(px(90.), px(70.)));
    let e = r.ed();
    assert_eq!((e.drag, e.into, e.live), (Drag::None, None, vec![]));
    let g = r.graph();
    let now = g.node(&math).unwrap().pos;
    assert!((now.0 - at.0).abs() < 1.0 && (now.1 - at.1).abs() < 1.0, "{now:?} is where it was let go, {at:?}");
    assert_eq!(g.links(), links);
    r.undo();
    assert_eq!(r.doc(), before);
}

#[gpui::test]
fn esc_ends_a_drag_whose_pointer_left_the_editor(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let before = r.doc();
    let from = r.output("math");
    r.down(from);
    r.held(point(from.x, px(100.)));
    assert!(!r.ed().hovered);
    r.keys("escape");
    assert_eq!(r.ed().drag, Drag::None);
    r.up(point(from.x, px(100.)));
    assert_eq!(r.doc(), before);
}

#[gpui::test]
fn a_click_that_jitters_on_a_node_over_a_wire_only_picks_it(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let (math, by, vp) = (r.id("math"), r.off_wire(), r.vp.clone());
    let pos = r.graph().node(&math).unwrap().pos;
    let put = Edit::Place(vec![(math.clone(), (pos.0 + by.0, pos.1 + by.1))]);
    r.cx.update(|_, cx| super::edit(&vp, MATERIAL, put, None, cx));
    r.redraw();
    let before = r.doc();
    let h = r.header("math");
    r.drag(h, h + point(px(1.), px(-1.)));
    assert_eq!(r.doc(), before);
    assert_eq!(r.ed().selected, vec![math]);
    r.drag(h, h + point(px(6.), px(-2.)));
    assert_ne!(r.doc(), before, "a real drag still moves it");
}

#[gpui::test]
fn stops_are_added_dragged_and_removed_on_the_node_each_as_one_step(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let c = r.node_control();
    let bar = |r: &mut Rig, f| r.on(&c, "bar", f);
    let (half, right) = (bar(&mut r, 0.5), bar(&mut r, 0.7));
    r.click(half);
    assert_eq!(r.places(), [0, 50, 100]);
    r.undo();
    assert_eq!(r.places(), [0, 100]);
    r.click(half);
    r.drag(half, right);
    assert_eq!(r.places(), [0, 70, 100]);
    r.undo();
    assert_eq!(r.places(), [0, 50, 100]);
    r.down(half);
    r.held(right);
    r.keys("escape");
    r.up(right);
    assert_eq!(r.places(), [0, 50, 100], "Esc takes the drag back");
    r.click(half);
    r.keys("delete");
    assert_eq!(r.places(), [0, 100]);
    r.keys("delete");
    assert_eq!(r.places(), [0, 100], "the last two stay");
    assert!(r.has("colorramp"));
}

#[gpui::test]
fn a_stop_drag_follows_the_bar_it_was_pressed_on_while_both_are_shown(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.show_panel();
    for control in [PANEL.to_string(), r.node_control()] {
        let half = r.on(&control, "bar", 0.5);
        r.click(half);
        let left = r.on(&control, "bar", 0.3);
        r.drag(half, left);
        assert_eq!(r.places(), [0, 30, 100], "{control}");
        r.keys("delete");
        assert_eq!(r.places(), [0, 100], "{control}");
    }
}

#[gpui::test]
fn delete_after_a_press_in_the_stop_row_removes_the_stop_and_keeps_the_node(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.show_panel();
    for control in [r.node_control(), PANEL.to_string()] {
        // The label, then the swatch, whose picker closes with Esc.
        for (f, esc) in [(0.4, false), (0.05, true)] {
            let half = r.on(&control, "bar", 0.5);
            r.click(half);
            assert_eq!(r.places(), [0, 50, 100]);
            let row = r.on(&control, "row", f);
            r.click(row);
            assert_eq!(r.cx.update(|_, cx| crate::ui::colour_picker::any_open(cx)), esc);
            if esc {
                r.cx.update(|_, cx| crate::ui::colour_picker::close_open(cx));
                r.redraw();
            }
            // Over the editor, where a Delete of its own would take the picked node.
            let over = r.header("math");
            r.bare(over);
            r.keys("delete");
            assert!(r.has("colorramp"), "{control} at {f}");
            assert_eq!(r.places(), [0, 100], "{control} at {f}");
        }
    }
}

#[gpui::test]
fn the_remove_button_takes_the_picked_stop_and_delete_after_it_spares_the_node(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let c = r.node_control();
    let half = r.on(&c, "bar", 0.5);
    r.click(half);
    let remove = r.on(&c, "remove", 0.5);
    r.click(remove);
    assert_eq!(r.places(), [0, 100]);
    r.keys("delete");
    assert!(r.has("colorramp"));
    r.undo();
    assert_eq!(r.places(), [0, 50, 100]);
}

#[gpui::test]
fn keys_typed_in_the_add_menu_never_reach_the_picked_stop(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let c = r.node_control();
    let half = r.on(&c, "bar", 0.5);
    r.click(half);
    for k in ["shift-a", "m", "a", "backspace"] {
        r.keys(k);
    }
    assert_eq!((r.picker(), r.places()), (true, vec![0, 50, 100]));
    r.keys("escape");
    assert!(!r.picker());
    r.keys("backspace");
    assert_eq!((r.has("colorramp"), r.places()), (true, vec![0, 100]), "the stop has the keys again");
}

#[gpui::test]
fn delete_while_a_stop_is_dragged_does_nothing(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let c = r.node_control();
    let half = r.on(&c, "bar", 0.5);
    r.click(half);
    let right = r.on(&c, "bar", 0.7);
    for k in ["delete", "backspace"] {
        r.down(half);
        r.held(right);
        r.keys(k);
        assert_eq!((r.has("colorramp"), r.stops().len()), (true, 3), "{k}");
        r.up(right);
        assert_eq!((r.has("colorramp"), r.places()), (true, vec![0, 70, 100]), "{k}, let go");
        r.undo();
        assert_eq!(r.places(), [0, 50, 100], "{k}, the drag is one step");
    }
}

#[gpui::test]
fn esc_takes_the_keys_from_a_picked_stop(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let c = r.node_control();
    let half = r.on(&c, "bar", 0.5);
    r.click(half);
    let wants = |r: &mut Rig| r.cx.update(|_, cx| super::super::ramp_editor::wants_keys(cx));
    assert!(wants(&mut r));
    r.keys("escape");
    assert!(!wants(&mut r));
    assert_eq!((r.has("colorramp"), r.places()), (true, vec![0, 50, 100]));
}

#[gpui::test]
fn delete_goes_back_to_the_nodes_after_a_press_on_another_one(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let c = r.node_control();
    let half = r.on(&c, "bar", 0.5);
    r.click(half);
    let math = r.header("math");
    r.click(math);
    r.keys("delete");
    assert!(!r.has("math") && r.has("colorramp"));
    assert_eq!(r.places(), [0, 50, 100]);
}

#[gpui::test]
fn another_document_opened_in_the_middle_of_a_drag_is_left_alone(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let c = r.node_control();
    for what in 0..3 {
        let to = match what {
            0 => r.over_wire(),
            1 => r.pull(),
            _ => {
                let (from, to) = (r.on(&c, "bar", 0.0), r.on(&c, "bar", 0.8));
                r.down(from);
                r.held(to);
                to
            }
        };
        r.open(doc());
        let fresh = r.doc();
        r.bare(to);
        r.up(to);
        assert_eq!(r.doc(), fresh, "drag {what}");
        r.show_editor();
        assert_eq!((r.ed().drag, r.doc()), (Drag::None, fresh), "drag {what}");
    }
}

impl Rig<'_> {
    /// A stop added in the middle of the node's bar and picked.
    pub fn pick_half(&mut self) -> (String, Point<Pixels>) {
        let c = self.node_control();
        let half = self.on(&c, "bar", 0.5);
        self.click(half);
        assert_eq!(self.places(), [0, 50, 100]);
        (c, half)
    }
    pub fn dialog_open(&mut self) -> bool {
        self.cx.update(|window, _| window.context_stack().iter().any(|c| c.contains(crate::commands::MODAL)))
    }
}

#[gpui::test]
fn no_plain_key_reaches_the_node_while_a_stop_is_dragged(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let (c, half) = r.pick_half();
    let right = r.on(&c, "bar", 0.7);
    for k in ["x", "m", "shift-a"] {
        let before = r.doc();
        r.down(half);
        r.held(right);
        r.keys(k);
        assert!(r.has("colorramp") && !r.picker(), "{k}");
        r.up(right);
        assert_eq!(r.places(), [0, 70, 100], "{k}, let go");
        r.undo();
        assert_eq!(r.doc(), before, "{k}, the drag is one step");
    }
}

#[gpui::test]
fn x_removes_the_picked_stop_as_delete_does(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.pick_half();
    r.keys("x");
    assert!(r.has("colorramp"));
    assert_eq!(r.places(), [0, 100]);
}

#[gpui::test]
fn delete_and_x_leave_the_graph_alone_while_a_colour_picker_is_open(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let (c, _) = r.pick_half();
    let swatch = r.on(&c, "row", 0.05);
    r.click(swatch);
    let before = r.doc();
    for keys in [true, false] {
        for k in ["delete", "x", "backspace"] {
            r.keys(k);
            assert!(r.cx.update(|_, cx| crate::ui::colour_picker::any_open(cx)), "{k}");
            assert!(r.ed().hovered && r.doc() == before, "{k}, the stop has the keys: {keys}");
        }
        r.cx.update(|_, cx| super::super::ramp_editor::let_go(cx));
    }
}

#[gpui::test]
fn delete_after_a_node_was_added_by_keyboard_takes_that_node(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.pick_half();
    let before = r.doc();
    let count = r.graph().nodes.len();
    for k in ["shift-a", "m", "a", "t", "h", "enter"] {
        r.keys(k);
    }
    assert_eq!(r.graph().nodes.len(), count + 1);
    r.keys("delete");
    assert_eq!(r.doc(), before);
}

#[gpui::test]
fn an_undo_during_a_stop_drag_ends_the_drag(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    // With the drag's last write in the document already, then with it still waiting for the next frame.
    for (landed, places) in [(true, vec![0, 50, 100]), (false, vec![0, 100])] {
        let (c, half) = r.pick_half();
        let right = r.on(&c, "bar", 0.7);
        r.down(half);
        r.held(right);
        if landed {
            r.cx.update(|_, cx| super::flush(cx));
            assert_eq!(r.places(), [0, 70, 100]);
        }
        r.keys("ctrl-z");
        assert_eq!(r.places(), places);
        let undone = r.doc();
        r.held(right + point(px(3.), px(0.)));
        r.held(right + point(px(-20.), px(0.)));
        r.up(right);
        assert_eq!(r.doc(), undone);
        if landed {
            r.undo();
        }
    }
}

#[gpui::test]
fn a_dialog_keeps_its_keys_from_the_picked_stop(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.pick_half();
    r.run("export");
    assert!(r.dialog_open());
    for k in ["delete", "x"] {
        r.keys(k);
        assert_eq!((r.has("colorramp"), r.places()), (true, vec![0, 50, 100]), "{k}");
    }
    r.keys("escape");
    assert!(!r.dialog_open());
}

#[gpui::test]
fn every_socket_sits_at_its_rows_middle_and_on_the_cards_edge_at_every_zoom(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    for zoom in [0.5, 1.0, 2.0] {
        r.cx.update(|_, cx| {
            let e = cx.global_mut::<Editor>();
            (e.zoom, e.pan) = (zoom, (431.3, 57.7));
        });
        r.redraw();
        let g = r.graph();
        let mut seen = 0;
        for n in &g.nodes {
            let card = r.at(n.pos);
            for (k, row) in layout::rows(n).into_iter().enumerate() {
                let (x, y) = match row {
                    layout::Row::Output(key) => layout::output_at(n, key).unwrap(),
                    layout::Row::Input(key) => layout::input_socket(n, key).unwrap(),
                    _ => continue,
                };
                let name = format!("{}-{k}", n.id);
                let dot = r.cx.debug_bounds(format!("sh-dot-{name}").leak()).expect("a socket").center();
                let line = r.cx.debug_bounds(format!("sh-row-{name}").leak()).expect("a row").center();
                let wire = r.at((x, y));
                assert!((dot.y - line.y).abs() <= px(0.5), "{name} at {zoom}: {dot:?} beside {line:?}");
                assert!((dot.x - wire.x).abs() <= px(1.0), "{name} at {zoom}: {dot:?}, its wire ends at {wire:?}");
                assert!((dot.y - wire.y).abs() <= px(1.0), "{name} at {zoom}: {dot:?}, its wire ends at {wire:?}");
                seen += 1;
            }
            let last = layout::rows(n).len() - 1;
            let foot = r.cx.debug_bounds(format!("sh-row-{}-{last}", n.id).leak()).unwrap().bottom();
            let end = card.y + px(layout::height(n) * zoom);
            assert!(end - foot >= px(8.0 * zoom), "{} at {zoom} leaves {:?} under its last row", n.id, end - foot);
        }
        assert!(seen > 12, "{seen}");
    }
}

#[gpui::test]
fn a_dropped_picture_past_the_largest_texture_says_so_and_a_small_one_does_not(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-wide-drop", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let note = crate::i18n::t("shader.picture.smallerNote");
    for (name, w, told) in [("small.png", 37, false), ("wide.png", 4097, true)] {
        let path = dir.join(name);
        image::RgbaImage::from_pixel(w, 5, image::Rgba([9, 80, 200, 255])).save(&path).unwrap();
        let a = r.ed().area;
        let position = point(a.origin.x + a.size.width * 0.5, a.origin.y + a.size.height - px(120.));
        let mut paths = gpui::ExternalPaths::default();
        paths.0.push(path);
        r.cx.simulate_event(gpui::FileDropEvent::Entered { position, paths });
        r.redraw();
        r.cx.simulate_event(gpui::FileDropEvent::Submit { position });
        r.redraw();
        r.redraw();
        let named = r.graph().nodes.iter().any(|n| n.text("name") == Some(name));
        assert!(named, "{name} is a node");
        let said = r.cx.update(|_, cx| crate::overlay::toasts(cx)).iter().any(|m| m.contains(&note));
        assert_eq!(said, told, "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The gradient goes through a curve into the material.
fn curved() -> Doc {
    let mut d = doc();
    let kind = "curve".into();
    shader_graph::apply(&mut d, MATERIAL, &Edit::Add { kind, pos: (-360.0, 290.0) }).unwrap();
    let g = shader_graph::of_doc(Some(&d), MATERIAL).unwrap();
    let id = |k: &str| g.nodes.iter().find(|n| n.kind == k).unwrap().id.clone();
    let out = g.principled().unwrap().id.clone();
    for (from, to, input) in [(id("colorramp"), id("curve"), "color"), (id("curve"), out, "baseColor")] {
        shader_graph::apply(&mut d, MATERIAL, &Edit::Link { from, to, input: input.into() }).unwrap();
    }
    d
}

impl Rig<'_> {
    fn points(&mut self) -> Vec<(i32, i32)> {
        let id = self.id("curve");
        let points = shader_curve::points(self.graph().node(&id).unwrap().text("points"));
        points.iter().map(|p| ((p.0 * 20.0).round() as i32, (p.1 * 20.0).round() as i32)).collect()
    }
    /// The point of the curve's plot at `x` across and `y` up.
    fn plotted(&mut self, control: &str, x: f32, y: f32) -> Point<Pixels> {
        let name: &'static str = format!("{control}-plot").leak();
        let b = self.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} drawn"));
        point(b.origin.x + b.size.width * x, b.origin.y + b.size.height * (1.0 - y))
    }
}

/// The straight line in twentieths.
const LINE: [(i32, i32); 2] = [(0, 0), (20, 20)];

fn curve_by_pointer(r: &mut Rig, control: &str) {
    let before = r.doc();
    let from = r.plotted(control, 0.35, 0.8);
    r.down(from);
    assert_eq!(r.points(), [LINE[0], (7, 16), LINE[1]], "a press adds the point under it");
    let to = r.plotted(control, 0.6, 0.15);
    r.held(to);
    r.up(to);
    assert_eq!(r.points(), [LINE[0], (12, 3), LINE[1]], "the drag moves it");
    let dragged = r.doc();
    r.undo();
    assert_eq!(r.doc(), before, "the press and its drag are one step");

    r.drag(from, to);
    assert_eq!(r.doc(), dragged);
    r.keys("delete");
    assert_eq!(r.points(), LINE);
    r.keys("delete");
    assert_eq!(r.points(), LINE, "two points are the fewest");
    assert!(r.has("curve"), "the key stayed with the curve");

    let kept = r.doc();
    r.down(from);
    r.held(to);
    r.keys("escape");
    assert_eq!(r.doc(), kept, "Esc drops the drag");
    r.up(to);
    assert_eq!(r.doc(), kept);

    r.down(from);
    r.bare(to);
    let at_release = r.points();
    let far = r.plotted(control, 0.9, 0.9);
    r.bare(far);
    assert_eq!(r.points(), at_release, "a lost release ends the drag");
}

#[gpui::test]
fn the_curve_in_the_node_takes_points_by_pointer_and_delete_takes_the_picked_one(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open(curved());
    r.show_editor();
    let control = field_id(&r.id("curve"), "points");
    curve_by_pointer(&mut r, &control);
}

#[gpui::test]
fn the_curve_in_the_material_tab_takes_points_by_pointer(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open(curved());
    r.show_panel();
    curve_by_pointer(&mut r, "rd-sub-baseColor-points");
}

#[gpui::test]
fn a_finger_moves_and_wires_nodes_as_the_mouse_does(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let math = r.id("math");
    let mut hand = Hand::new();
    for by in [point(px(80.), px(10.)), point(px(10.), px(60.))] {
        let (from, pos) = (r.header("math"), r.graph().node(&math).unwrap().pos);
        let (pan, zoom) = (r.ed().pan, r.ed().zoom);
        hand.drag(r.cx, from, by);
        r.redraw();
        let now = r.graph().node(&math).unwrap().pos;
        let moved = (now.0 - pos.0, now.1 - pos.1);
        let want = (by.x.as_f32() / zoom, by.y.as_f32() / zoom);
        assert!((moved.0 - want.0).abs() < 1. && (moved.1 - want.1).abs() < 1., "{moved:?} for {want:?}");
        assert_eq!((r.ed().pan, r.ed().zoom), (pan, zoom));
    }
    let (from, noise) = (r.output("noise"), r.id("noise"));
    hand.pull(r.cx, from, point(px(30.), px(60.)));
    assert!(matches!(r.ed().drag, Drag::Link { from: Some(id), .. } if id == noise));
    hand.up(r.cx, 1, from + point(px(30.), px(60.)));
}

#[gpui::test]
fn two_fingers_pan_and_pinch_the_nodes(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let mut hand = Hand::new();
    let (a, e) = (r.header("math"), r.ed());
    let b = a + point(px(100.), px(0.));
    hand.down(r.cx, 1, a);
    hand.down(r.cx, 2, b);
    let by = point(px(30.), px(-24.));
    hand.moved(r.cx, &[(1, a + by), (2, b + by)]);
    let panned = r.ed();
    assert_eq!((panned.pan, panned.zoom), ((e.pan.0 + 30., e.pan.1 - 24.), e.zoom));
    let wide = point(px(25.), px(0.));
    hand.moved(r.cx, &[(1, a + by - wide), (2, b + by + wide)]);
    assert!((r.ed().zoom / e.zoom - 1.5).abs() < 1e-3);
}

#[gpui::test]
fn a_library_material_picked_on_its_node_draws_once_wired_to_the_output(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let mut d = r.doc();
    d.insert(
        LIBRARY_KEY.into(),
        json!([{"id": MATERIAL, "name": "A", "color": "#808080"}, {"id": "paint", "name": "Paint", "color": "#ff0000"}]),
    );
    shader_graph::apply(&mut d, MATERIAL, &Edit::Add { kind: LIBRARY.into(), pos: (0., -260.) }).unwrap();
    r.open(d);
    r.show_editor();
    let row = r.id(LIBRARY);
    let at = {
        let g = r.graph();
        let n = g.node(&row).unwrap();
        let k = layout::rows(n).iter().position(|r| *r == layout::Row::Param("material")).unwrap();
        r.at((n.pos.0 + layout::width(n) * 0.7, layout::row_y(n, k) + layout::ROW / 2.))
    };
    r.click(at);
    let paint = r.cx.debug_bounds("mp-paint").expect("the other material is offered").center();
    r.click(paint);
    assert_eq!(r.graph().node(&row).unwrap().text("material"), Some("paint"));
    let from = r.output(LIBRARY);
    let out = r.graph().output.clone();
    let to = layout::input_socket(r.graph().node(&out).unwrap(), "surface").unwrap();
    let to = r.at(to);
    r.drag(from, to);
    assert_eq!(r.graph().node(&out).unwrap().links.get("surface"), Some(&row));
    let lib = crate::viewport::material::library(Some(&r.doc()));
    let made = crate::viewport::material::finish_in(&lib[0], &lib).unwrap();
    assert_eq!(made.base_color, 0xff0000);
}

#[gpui::test]
fn a_shipped_material_is_searched_for_and_let_go_on_the_materials_own_output(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let mut d = crate::files::new_document();
    shader_graph::apply(&mut d, "steel", &Edit::Add { kind: LIBRARY.into(), pos: (0., -260.) }).unwrap();
    r.open(d);
    r.run("workspace-render");
    r.cx.update(|_, cx| super::open("steel".into(), cx));
    r.redraw();
    r.redraw();
    let vp = r.vp.clone();
    let graph = |r: &mut Rig| r.cx.update(|_, cx| graph_of(&vp, "steel", cx).unwrap().0);
    let g = graph(&mut r);
    let n = g.nodes.iter().find(|n| n.kind == LIBRARY).unwrap();
    let node = n.id.clone();
    let k = layout::rows(n).iter().position(|r| *r == layout::Row::Param("material")).unwrap();
    let row = r.at((n.pos.0 + layout::width(n) * 0.7, layout::row_y(n, k) + layout::ROW / 2.));
    r.click(row);
    assert!(r.cx.read(super::material_picker::is_open));
    r.cx.simulate_input("jade");
    r.redraw();
    let jade = r.cx.debug_bounds("mp-jade").expect("found by its name").center();
    r.click(jade);
    assert!(!r.cx.read(super::material_picker::is_open));
    let g = graph(&mut r);
    assert_eq!(g.node(&node).unwrap().text("material"), Some("jade"));

    let from = r.at(layout::output_socket(g.node(&node).unwrap()).unwrap());
    let own = r.at(layout::output_socket(g.principled().unwrap()).unwrap());
    r.drag(from, own);
    let surface = |g: &Graph| g.node(&g.output).unwrap().links.get("surface").cloned();
    assert_eq!(surface(&graph(&mut r)), Some(node));
    r.undo();
    assert_eq!(surface(&graph(&mut r)), surface(&g), "one step");
}
