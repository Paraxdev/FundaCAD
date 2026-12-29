//! Picking, copying, grouping and renaming nodes driven by pointer and key events in a window of the whole shell.

use gpui::{point, px, ClipboardItem, Modifiers, MouseButton, Pixels, Point, TestAppContext};

use super::super::node_names;
use super::super::shader_editor::pointer_tests::{rig, Rig};
use super::super::shader_editor::{edit, Drag};
use crate::viewport::finger_tests::Hand;
use crate::viewport::shader_clip::Clip;
use crate::viewport::shader_graph::{layout, Edit, REROUTE};

impl Rig<'_> {
    fn picked(&mut self) -> Vec<String> {
        let mut ids = self.ed().selected;
        ids.sort();
        ids
    }
    fn ids(&mut self, kinds: &[&str]) -> Vec<String> {
        let mut ids: Vec<String> = kinds.iter().map(|k| self.id(k)).collect();
        ids.sort();
        ids
    }
    /// A press on empty canvas left of the noise dragged over it and the math node below, still held.
    fn boxed(&mut self) -> Point<Pixels> {
        let (from, to) = (self.at((-740., 0.)), self.at((-600., 460.)));
        self.down(from);
        self.held(to);
        to
    }
    fn edit(&mut self, e: Edit) {
        let vp = self.vp.clone();
        self.cx.update(|_, cx| edit(&vp, "m-a", e, None, cx));
        self.redraw();
    }
    fn group(&mut self, kinds: &[&str]) -> String {
        let ids = self.ids(kinds);
        self.edit(Edit::Group(ids));
        self.graph().frames.last().unwrap().id.clone()
    }
    /// A point of the group's header `x` graph units from its left end.
    fn frame_head(&mut self, id: &str, x: f32) -> Point<Pixels> {
        let g = self.graph();
        let r = g.frame_rect(g.frame(id).unwrap());
        self.at((r.0 + x, r.1 + layout::HEADER / 2.))
    }
    fn double(&mut self, p: Point<Pixels>) {
        self.click(p);
        self.cx.simulate_event(gpui::MouseDownEvent {
            position: p,
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count: 2,
            first_mouse: false,
        });
        self.redraw();
        self.up(p);
    }
    fn renaming(&mut self) -> bool {
        self.cx.update(|_, cx| node_names::input(cx).is_some())
    }
    fn typed(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.redraw();
    }
    fn press(&mut self, id: &'static str) {
        let at = self.cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} drawn")).center();
        self.click(at);
    }
}

#[gpui::test]
fn a_box_picks_what_it_touches_and_esc_brings_the_last_pick_back(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let head = r.header("colorramp");
    r.click(head);
    let before = r.picked();
    let to = r.boxed();
    assert_eq!(r.picked(), r.ids(&["noise", "math"]));
    r.keys("escape");
    assert_eq!((r.picked(), r.ed().drag), (before, Drag::None));
    r.up(to);
    let doc = r.doc();
    let to = r.boxed();
    r.up(to);
    assert_eq!(r.picked(), r.ids(&["noise", "math"]));
    assert_eq!(r.doc(), doc, "picking writes nothing");
    let empty = r.at((-740., 0.));
    r.click(empty);
    assert!(r.picked().is_empty(), "a click on nothing lets go of them");
}

#[gpui::test]
fn shift_adds_a_box_to_the_picked(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let head = r.header("colorramp");
    r.click(head);
    let (from, to) = (r.at((-740., 0.)), r.at((-600., 460.)));
    r.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::shift());
    r.redraw();
    r.held(to);
    r.up(to);
    assert_eq!(r.picked(), r.ids(&["colorramp", "noise", "math"]));
}

#[gpui::test]
fn a_finger_on_the_canvas_draws_the_box_as_the_mouse_does(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let (from, to) = (r.at((-740., 0.)), r.at((-600., 460.)));
    Hand::new().drag(r.cx, from, to - from);
    r.redraw();
    assert_eq!((r.picked(), r.ed().drag), (r.ids(&["noise", "math"]), Drag::None));
}

#[gpui::test]
fn copied_nodes_are_pasted_at_the_pointer_and_picked(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let before = r.graph();
    let to = r.boxed();
    r.up(to);
    r.keys("secondary-c");
    let at = r.at((-300., 500.));
    r.bare(at);
    r.keys("secondary-v");
    let g = r.graph();
    assert_eq!(g.nodes.len(), before.nodes.len() + 2);
    let picked = r.picked();
    assert!(picked.len() == 2 && picked.iter().all(|id| before.node(id).is_none()), "the new ones are picked");
    let mid = Clip::of(&g, &picked).unwrap().middle();
    assert!((mid.0 + 300.).abs() < 1. && (mid.1 - 500.).abs() < 1., "{mid:?}");
    r.undo();
    assert_eq!(r.graph(), before, "one step");
}

#[gpui::test]
fn cut_duplicate_and_select_all_have_their_keys(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let (all, head) = (r.graph().nodes.len(), r.header("math"));
    r.click(head);
    r.keys("shift-d");
    assert_eq!(r.graph().nodes.len(), all + 1);
    r.keys("secondary-d");
    assert_eq!(r.graph().nodes.len(), all + 2);
    r.keys("secondary-x");
    assert_eq!(r.graph().nodes.len(), all + 1);
    r.keys("secondary-v");
    assert_eq!(r.graph().nodes.len(), all + 2);
    r.keys("secondary-a");
    assert_eq!(r.picked().len(), all + 2);
    r.keys("x");
    assert_eq!(r.graph().nodes.len(), 2, "the Material node and the output stay");
}

#[gpui::test]
fn text_from_elsewhere_is_not_pasted_into_the_graph(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let (before, head) = (r.doc(), r.header("math"));
    r.cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("noise".into())));
    r.bare(head);
    r.keys("secondary-v");
    assert_eq!(r.doc(), before);
}

#[gpui::test]
fn picked_nodes_are_grouped_folded_moved_and_ungrouped(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let before = r.graph();
    let to = r.boxed();
    r.up(to);
    r.keys("secondary-g");
    let id = r.graph().frames[0].id.clone();
    let caret = r.frame_head(&id, 10.);
    r.click(caret);
    assert!(r.graph().frames[0].folded);
    let from = r.frame_head(&id, 120.);
    let z = r.ed().zoom;
    r.drag(from, from + point(px(50. * z), px(40. * z)));
    let g = r.graph();
    for n in &g.frames[0].nodes {
        let (a, b) = (before.node(n).unwrap().pos, g.node(n).unwrap().pos);
        assert!((b.0 - a.0 - 50.).abs() < 1. && (b.1 - a.1 - 40.).abs() < 1., "{n} {a:?} {b:?}");
    }
    let caret = r.frame_head(&id, 10.);
    r.click(caret);
    assert!(!r.graph().frames[0].folded);
    let head = r.frame_head(&id, 120.);
    r.click(head);
    r.keys("secondary-shift-g");
    assert!(r.graph().frames.is_empty());
}

#[gpui::test]
fn a_node_let_go_in_an_open_group_joins_it_in_one_step(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let id = r.group(&["noise"]);
    let (before, math) = (r.doc(), r.id("math"));
    let (from, to) = (r.header("math"), r.header("noise"));
    r.down(from);
    r.held(to);
    assert_eq!(r.ed().over.as_ref(), Some(&id));
    r.up(to);
    assert_eq!((r.graph().frame_of(&math).unwrap().id.clone(), r.ed().over), (id, None));
    r.undo();
    assert_eq!(r.doc(), before);
}

#[gpui::test]
fn a_double_click_renames_a_node_and_an_empty_name_brings_its_own_back(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let (id, head) = (r.id("math"), r.header("math"));
    let doc = r.doc();
    r.double(head);
    assert!(r.renaming());
    r.typed("x m");
    r.keys("enter");
    assert_eq!(r.graph().node(&id).unwrap().label().as_deref(), Some("x m"), "typing reached no node key");
    assert!(!r.renaming());
    r.bare(head);
    r.keys("f2");
    r.keys("secondary-a backspace enter");
    assert_eq!(r.graph().node(&id).unwrap().label(), None);
    r.undo();
    r.undo();
    assert_eq!(r.doc(), doc);
}

#[gpui::test]
fn esc_leaves_the_name_and_a_press_beside_the_field_keeps_it(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let id = r.group(&["noise", "math"]);
    let head = r.frame_head(&id, 120.);
    r.double(head);
    r.typed("Grain");
    r.keys("escape");
    assert!(!r.renaming() && r.graph().frames[0].name.is_empty());
    let empty = r.at((-740., 700.));
    r.double(head);
    r.typed("Grain");
    r.click(empty);
    assert!(!r.renaming());
    assert_eq!(r.graph().frames[0].name, "Grain");
}

#[gpui::test]
fn a_name_field_goes_with_its_node(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let (id, head) = (r.id("math"), r.header("math"));
    r.double(head);
    r.edit(Edit::Delete(vec![id]));
    r.redraw();
    assert!(!r.renaming());
}

#[gpui::test]
fn the_head_has_buttons_for_the_picked_nodes_only(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    assert!(r.cx.debug_bounds("sh-group").is_none());
    let to = r.boxed();
    r.up(to);
    r.press("sh-group");
    assert_eq!(r.graph().frames.len(), 1);
    r.press("sh-ungroup");
    assert!(r.graph().frames.is_empty());
    let count = r.graph().nodes.len();
    r.press("sh-duplicate");
    assert_eq!(r.graph().nodes.len(), count + 2);
    r.press("sh-mute");
    assert_eq!(r.graph().nodes.iter().filter(|n| n.muted).count(), 2);
    r.press("sh-delete");
    assert_eq!(r.graph().nodes.len(), count);
    assert!(r.cx.debug_bounds("sh-delete").is_none());
    let head = r.header("principled");
    r.click(head);
    assert!(r.cx.debug_bounds("sh-delete").is_none() && r.cx.debug_bounds("sh-rename-act").is_some());
}

#[gpui::test]
fn the_eye_of_a_reroute_turns_its_wires_into_a_name(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.edit(Edit::Add { kind: REROUTE.into(), pos: (-420., 440.) });
    let (from, to, ramp) = (r.id("math"), r.id(REROUTE), r.id("colorramp"));
    r.edit(Edit::Link { from, to: to.clone(), input: "in".into() });
    r.edit(Edit::Link { from: to.clone(), to: ramp.clone(), input: "t".into() });
    let tag: &'static str = format!("sh-tag-{ramp}-t").leak();
    assert!(r.cx.debug_bounds(tag).is_none());
    let (x, y, w, _) = layout::rect(r.graph().node(&to).unwrap());
    let eye = r.at((x + w - 8., y + layout::HEADER / 2.));
    assert!(eye.y < r.ed().area.bottom(), "in view");
    r.click(eye);
    assert!(r.graph().node(&to).unwrap().by_name());
    let end = layout::wire_end(&r.graph(), &ramp, "t").unwrap();
    let end = r.at(end);
    let b = r.cx.debug_bounds(tag).expect("its name at the input");
    assert!(b.right() < end.x && (b.center().y - end.y).abs() < px(1.), "{b:?} {end:?}");
    r.click(eye);
    assert!(!r.graph().node(&to).unwrap().by_name());
}

#[gpui::test]
fn a_folded_groups_sockets_take_and_give_wires(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let id = r.group(&["noise"]);
    r.edit(Edit::Fold { frame: id, folded: true });
    let (noise, math) = (r.id("noise"), r.id("math"));
    let g = r.graph();
    let from = layout::wire_start(&g, &noise).unwrap();
    let (key, to) = layout::rows(g.node(&math).unwrap())
        .into_iter()
        .find_map(|row| match row {
            layout::Row::Input(k) => Some((k, layout::input_socket(g.node(&math).unwrap(), k)?)),
            _ => None,
        })
        .unwrap();
    let (from, to) = (r.at(from), r.at(to));
    r.drag(from, to);
    assert_eq!(r.graph().node(&math).unwrap().links.get(key), Some(&noise));
}

#[gpui::test]
fn loose_nodes_dragged_along_with_a_group_stay_out_of_it(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let id = r.group(&["noise"]);
    let head = r.frame_head(&id, 120.);
    r.click(head);
    r.keys("secondary-a");
    let z = r.ed().zoom;
    r.down(head);
    r.held(head + point(px(40. * z), px(30. * z)));
    assert_eq!(r.ed().over, None);
    r.up(head + point(px(40. * z), px(30. * z)));
    let noise = r.id("noise");
    assert_eq!(r.graph().frame(&id).unwrap().nodes, [noise]);
}

#[gpui::test]
fn a_node_picked_in_a_group_that_folds_is_no_longer_picked(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let id = r.group(&["noise", "math"]);
    let head = r.header("noise");
    r.click(head);
    let noise = r.id("noise");
    assert_eq!(r.picked(), [noise]);
    let caret = r.frame_head(&id, 10.);
    r.click(caret);
    let before = r.doc();
    assert!(r.picked().is_empty());
    r.keys("delete");
    assert_eq!(r.doc(), before, "nothing hidden is deleted");
    let head = r.frame_head(&id, 120.);
    r.click(head);
    assert_eq!(r.picked().len(), 2, "the card is all of it");
}

#[gpui::test]
fn grouping_a_whole_group_again_keeps_it(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let id = r.group(&["noise", "math"]);
    r.edit(Edit::RenameFrame { frame: id.clone(), name: "Rust".into() });
    let head = r.frame_head(&id, 120.);
    r.click(head);
    let before = r.doc();
    r.keys("secondary-g");
    assert_eq!(r.doc(), before);
}

#[gpui::test]
fn the_first_group_keeps_a_layout_only_shown_so_far(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    let head = r.header("colorramp");
    r.click(head);
    let ids = r.ids(&["noise", "math"]);
    let shown: Vec<_> = r.graph().nodes.iter().map(|n| (n.id.clone(), (n.pos.0 + 7., n.pos.1 - 9.))).collect();
    let (placed, picked) = (shown.clone(), ids.clone());
    r.cx.update(|_, cx| {
        let e = cx.global_mut::<super::Editor>();
        (e.placed, e.selected) = (placed, picked);
    });
    r.redraw();
    let before = r.doc();
    r.keys("secondary-g");
    let g = r.graph();
    assert_eq!(g.frames.len(), 1);
    assert!(r.ed().placed.is_empty());
    assert!(shown.iter().all(|(id, at)| g.node(id).unwrap().pos == *at), "stored as shown");
    r.undo();
    assert_eq!(r.doc(), before, "one step");
}
