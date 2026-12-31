use std::sync::Arc;

use glam::Vec3;
use gpui::{point, px, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::json;

use super::typable;
use crate::inspect::section::Section;
use crate::selection::Pick;
use crate::viewport::inspecting::Card;
use crate::viewport::point_pick::tests::{place, slanted, turn};
use crate::viewport::scene::Body;
use crate::viewport::sketch_start::Target;
use crate::viewport::{ToolRun, Viewport};

const MID: Vec3 = Vec3::new(3.0, -2.0, 5.0);
const HALF: Vec3 = Vec3::new(6.0, 4.0, 3.0);

/// Holds the overlay, which the app itself only refers to weakly.
struct Kept(#[allow(dead_code)] Entity<crate::overlay::Overlay>);

impl gpui::Global for Kept {}

/// The view drawn in a window of its own, with a slanted box off the origin in it.
pub(crate) fn mounted(app: &mut TestAppContext) -> (Entity<Viewport>, &mut VisualTestContext) {
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let (v, cx) = app.add_window_view(|_, _| Viewport::new());
    cx.update(|_, cx| {
        let overlay = crate::overlay::new(cx);
        cx.set_global(Kept(overlay));
        v.update(cx, |v, cx| {
            v.built = vec![slanted()];
            v.show(&[slanted()]);
            cx.notify();
        })
    });
    cx.run_until_parked();
    (v, cx)
}

pub(in crate::viewport) fn on<R>(
    v: &Entity<Viewport>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut Viewport) -> R,
) -> R {
    cx.update(|_, cx| v.update(cx, |v, _| f(v)))
}

pub(in crate::viewport) fn act<R>(
    v: &Entity<Viewport>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut Viewport, &mut gpui::Context<Viewport>) -> R,
) -> R {
    let r = cx.update(|_, cx| v.update(cx, f));
    cx.run_until_parked();
    r
}

fn hover(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
}

pub(in crate::viewport) fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    hover(cx, at);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

/// A place on the box's face across `axis` turned to the eye that `take` agrees with, and the face's outward normal.
pub(in crate::viewport) fn spot(
    v: &Viewport,
    axis: usize,
    take: impl Fn(&Viewport, Point<Pixels>) -> bool,
) -> (Point<Pixels>, Vec3) {
    let seen = |out: Vec3| {
        let middle = place(out * HALF);
        v.ray_at(v.to_screen(middle).unwrap()).1.dot(turn() * out) < 0.0
    };
    let out = [Vec3::AXES[axis], -Vec3::AXES[axis]].into_iter().find(|o| seen(*o)).expect("a side turned to the eye");
    for i in 0..81 {
        let mut p = out * HALF;
        p[(axis + 1) % 3] = HALF[(axis + 1) % 3] * ((i % 9) as f32 - 4.0) / 5.0;
        p[(axis + 2) % 3] = HALF[(axis + 2) % 3] * ((i / 9) as f32 - 4.0) / 5.0;
        let at = v.to_screen(place(p)).unwrap();
        if take(v, at) {
            return (at, turn() * out);
        }
    }
    panic!("no such place on the face");
}

pub(in crate::viewport) fn is_face(v: &Viewport, at: Point<Pixels>) -> bool {
    matches!(v.sketch_target(at), Some(Target::Face(..)))
}

/// Where the arrow is taken, and the same place carried `by` along the cut's normal.
fn grip(v: &Viewport, by: f32) -> (Point<Pixels>, Point<Pixels>) {
    let h = v.section_handle().expect("the arrow shows");
    let s = v.inspect.section.unwrap();
    let held = h.at + s.kept() * 25.0 * h.world_per_px;
    (v.to_screen(held).unwrap(), v.to_screen(held + s.normal * by).unwrap())
}

fn section(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Section {
    on(v, cx, |v| v.inspect.section).expect("a cut is on")
}

#[gpui::test]
fn a_click_on_a_slanted_face_arms_the_cut_there_with_its_arrow(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    act(&v, cx, |v, cx| v.aim_section(cx));
    assert_eq!(on(&v, cx, |v| v.prompt()).as_deref(), Some("Click a face or plane to cut along · Esc"));
    assert!(on(&v, cx, |v| v.section_handle().is_none()));
    let (at, normal) = on(&v, cx, |v| spot(v, 1, is_face));
    hover(cx, at);
    assert!(on(&v, cx, |v| v.hover.is_some()), "the face under the pointer lights");
    click(cx, at);

    let s = section(&v, cx);
    assert!((s.normal - normal).length() < 1e-5, "{s:?}");
    assert!((s.at - (MID + normal * HALF.y)).length() < 1e-3, "at its point nearest the middle, {s:?}");
    assert_eq!((s.slide, s.flip, s.ghost), (0.0, true, 2));
    let prompt = "Drag the handle or type an offset · F flips the kept side · G changes how the cut half shows (soft) · Enter or Esc keeps the cut";
    assert_eq!(on(&v, cx, |v| v.prompt()).as_deref(), Some(prompt));
    on(&v, cx, |v| {
        assert!(!v.section_aiming() && v.section_editing());
        assert!(v.picking.selection.picks.is_empty(), "the click selects nothing");
        let h = v.section_handle().unwrap();
        let out = super::vec2(v.to_screen(s.at + normal).unwrap()) - h.root;
        assert!((h.tip - h.root).normalize().dot(out.normalize()) > 0.999, "it points to the kept side");
    });
}

#[gpui::test]
fn a_drag_slides_the_cut_live_in_steps_that_shift_makes_finer(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    act(&v, cx, |v, cx| v.section_across(0, cx));
    let changes = on(&v, cx, |v| v.win.changes);
    let (from, to) = on(&v, cx, |v| grip(v, -3.37));
    hover(cx, from);
    assert_eq!(on(&v, cx, |v| v.section_cursor()), Some(gpui::CursorStyle::OpenHand));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    assert_eq!(on(&v, cx, |v| v.section_cursor()), Some(gpui::CursorStyle::ClosedHand));
    let steps = |v: &Viewport| {
        let wpp = v.section_handle().unwrap().world_per_px;
        [false, true].map(|fine| super::feel::drag_step(wpp, fine))
    };
    let near = |slide: f64, step: f64| {
        let off = (slide / step - (slide / step).round()).abs();
        assert!((slide + 3.37).abs() <= step * 0.51 + 0.01 && off < 1e-3, "{slide} in steps of {step}");
    };
    let [coarse, fine] = on(&v, cx, |v| steps(v));
    assert!(fine < coarse);
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    near(section(&v, cx).slide, coarse);
    let drawn = on(&v, cx, |v| v.overlay(0).clip.unwrap()[3]);
    assert!((drawn + section(&v, cx).offset()).abs() < 1e-4, "the picture follows before the button is let go");
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::shift());
    near(section(&v, cx).slide, fine);
    assert_eq!(on(&v, cx, |v| v.win.changes), changes);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(on(&v, cx, |v| v.win.changes), changes + 1, "one drag, one change to save");

    let kept = section(&v, cx);
    hover(cx, from);
    assert_eq!(section(&v, cx), kept, "a move after the release drags nothing");
    let (held, _) = on(&v, cx, |v| grip(v, 0.0));
    click(cx, held);
    assert_eq!(section(&v, cx), kept, "a click on the arrow moves nothing");
    assert!(on(&v, cx, |v| !v.can_undo() && v.win.changes == changes + 1));
}

fn keys(v: &Entity<Viewport>, cx: &mut VisualTestContext, keys: &str) -> Vec<bool> {
    keys.split(' ')
        .map(|k| {
            let text = (k.chars().count() == 1).then_some(k);
            act(v, cx, |v, cx| v.section_key(k, text, cx))
        })
        .collect()
}

#[gpui::test]
fn a_typed_offset_applies_live_and_a_drag_takes_over_again(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    act(&v, cx, |v, cx| v.section_across(1, cx));
    let shown = |cx: &mut VisualTestContext| {
        let r = on(&v, cx, |v| v.section_readout()).unwrap();
        (r.text, r.held)
    };
    assert_eq!(shown(cx), ("0".into(), true));
    assert_eq!(keys(&v, cx, "-"), [true]);
    assert_eq!((shown(cx), section(&v, cx).slide), (("-|".into(), false), 0.0), "no value yet");
    keys(&v, cx, "1 . 2");
    assert_eq!((shown(cx), section(&v, cx).slide), (("-1.2|".into(), true), -1.2));
    let before = section(&v, cx);
    assert_eq!(keys(&v, cx, "f g"), [true, true], "typed into the box, not the shortcuts");
    assert_eq!((shown(cx), section(&v, cx)), (("-1.2fg|".into(), false), before));
    keys(&v, cx, "backspace backspace c m");
    assert_eq!(section(&v, cx).slide, -12.0);

    let (from, to) = on(&v, cx, |v| grip(v, 14.0));
    hover(cx, from);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    let slide = section(&v, cx).slide;
    assert!((slide - 2.0).abs() < 0.6, "{slide}");
    assert_eq!(shown(cx), (slide.to_string(), true));
    keys(&v, cx, "7 enter");
    assert_eq!(section(&v, cx).slide, 7.0);
    assert!(on(&v, cx, |v| !v.section_editing() && v.section_readout().is_none() && v.section_handle().is_none()));
    assert_eq!(keys(&v, cx, "9 f enter"), [false, false, false], "the keys go back to the app");
    assert!(on(&v, cx, |v| !v.can_undo()));
}

#[test]
fn a_word_starts_no_offset_but_a_unit_ends_one() {
    assert!("0.,-+(".chars().all(|c| typable(c, false)));
    assert!(!" *)/a'".chars().any(|c| typable(c, false)));
    assert!(" *)/a'5".chars().all(|c| typable(c, true)));
    assert!(!typable('?', true));
}

#[gpui::test]
fn f_flips_and_g_steps_the_ghost_unless_single_keys_are_off(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    act(&v, cx, |v, cx| v.section_across(2, cx));
    let first = section(&v, cx);
    assert_eq!(on(&v, cx, |v| v.overlay(0).ghost), 0.14);
    assert_eq!(keys(&v, cx, "f g g"), [true; 3]);
    assert_eq!(section(&v, cx), Section { flip: false, ghost: 0, ..first });
    assert_eq!(on(&v, cx, |v| v.overlay(0).ghost), 0.0);
    assert!(on(&v, cx, |v| v.prompt()).unwrap().contains("(hidden)"));
    let turned = on(&v, cx, |v| v.section_handle().map(|h| h.tip.y > h.root.y));
    assert_eq!(turned, Some(true), "the arrow points down now");

    act(&v, cx, |v, cx| v.stop_section(cx));
    assert_eq!(on(&v, cx, |v| (v.inspect.section, v.section_editing(), v.overlay(0).ghost)), (None, false, 0.0));
    act(&v, cx, |v, cx| v.section_across(2, cx));
    assert_eq!(section(&v, cx), Section { ghost: 0, ..first }, "the next cut keeps the level and starts unflipped");

    cx.update(|_, cx| crate::commands::set_single_keys(cx, false));
    assert_eq!(keys(&v, cx, "f g"), [false, false]);
    assert_eq!(section(&v, cx), Section { ghost: 0, ..first });
    let prompt = "Drag the handle or type an offset · Enter or Esc keeps the cut";
    assert_eq!(on(&v, cx, |v| v.prompt()).as_deref(), Some(prompt));
    cx.update(|_, cx| crate::commands::set_single_keys(cx, true));
}

#[gpui::test]
fn the_cut_faces_alone_leave_nothing_to_pick_and_the_choices_outlast_the_tool(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    act(&v, cx, |v, cx| v.section_across(2, cx));
    let first = section(&v, cx);
    let at = on(&v, cx, |v| v.to_screen(MID).unwrap());
    let seen = |v: &Viewport| {
        let (o, d) = v.ray_at(at);
        v.pick_ray(o, d).is_some()
    };
    assert!(on(&v, cx, |v| seen(v)));
    assert_eq!(keys(&v, cx, "c o enter"), [true; 3]);
    let looks = Section { caps_only: true, outlines: true, ..first };
    assert_eq!(section(&v, cx), looks);
    assert_eq!(on(&v, cx, |v| (seen(v), v.section_editing())), (false, false));
    let over = on(&v, cx, |v| v.overlay(0).for_render(false, false));
    assert_eq!((over.caps_only, over.cut_outlines, over.ghost), (true, true, 0.0), "a saved picture shows them too");
    let saved = on(&v, cx, |v| {
        v.inspect.section.map(|s| crate::inspect::section::for_save(&Default::default(), Some(&s)).into_owned())
    });
    assert_eq!(crate::inspect::section::read(&saved.unwrap()), Some(looks));

    act(&v, cx, |v, cx| v.edit_section(cx));
    assert_eq!(keys(&v, cx, "g"), [true]);
    assert_eq!(
        section(&v, cx),
        Section { outlines: true, ..first },
        "the first step of the ghost brings the rest back"
    );
    act(&v, cx, |v, cx| v.stop_section(cx));
    act(&v, cx, |v, cx| v.section_across(0, cx));
    assert!(section(&v, cx).outlines, "the next cut is drawn the same way");
}

#[gpui::test]
fn v_turns_the_view_square_onto_the_cut_and_the_tool_goes_on(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let look = |v: &Entity<Viewport>, cx: &mut VisualTestContext| {
        assert_eq!(keys(v, cx, "v"), [true]);
        on(v, cx, |v| {
            let c = v.heading_camera();
            let eye = (c.eye() - c.target).normalize();
            (eye.dot(v.inspect.section.unwrap().kept()), v.section_editing())
        })
    };
    for axis in 0..3 {
        act(&v, cx, |v, cx| v.section_across(axis, cx));
        for _ in 0..2 {
            let (facing, editing) = look(&v, cx);
            assert!(facing < -0.9999 && editing, "axis {axis}: {facing}");
            assert_eq!(keys(&v, cx, "f"), [true]);
        }
    }
    let n = Vec3::new(0.36, -0.48, 0.8);
    act(&v, cx, |v, cx| {
        let s = Section::on_plane(MID, n, MID).unwrap();
        v.arm_section(s, cx)
    });
    assert!(look(&v, cx).0 < -0.9999);
}

#[gpui::test]
fn esc_leaves_the_aim_with_no_cut_and_keeps_an_edited_one(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    act(&v, cx, |v, cx| v.aim_section(cx));
    assert!(act(&v, cx, |v, cx| v.escape_local(cx)));
    assert_eq!(on(&v, cx, |v| (v.section_aiming(), v.inspect.section)), (false, None));
    act(&v, cx, |v, cx| v.section_across(0, cx));
    let s = section(&v, cx);
    assert!(act(&v, cx, |v, cx| v.escape_local(cx)));
    assert_eq!((section(&v, cx), on(&v, cx, |v| v.section_editing())), (s, false));
    assert!(!act(&v, cx, |v, cx| v.escape_local(cx)), "the next Esc is the app's");
    act(&v, cx, |v, cx| v.edit_section(cx));
    assert!(on(&v, cx, |v| v.section_handle().is_some()));
}

#[gpui::test]
fn another_tool_keeps_the_cut_and_takes_the_screen(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let run = || ToolRun::new(Default::default(), "Fillet".into(), "Fillet".into(), "f1".into(), vec![]);
    act(&v, cx, |v, cx| v.section_across(0, cx));
    let s = section(&v, cx);
    act(&v, cx, |v, cx| {
        v.tool = Some(run());
        cx.notify();
    });
    assert!(on(&v, cx, |v| !v.section_editing() && v.section_blocked()));
    assert_eq!(section(&v, cx), s);

    act(&v, cx, |v, cx| v.edit_section(cx));
    assert!(on(&v, cx, |v| v.section_editing()), "what already ran when the edit began does not end it");
    act(&v, cx, |v, cx| {
        v.tool = None;
        cx.notify();
    });
    assert!(on(&v, cx, |v| v.section_editing()));
    act(&v, cx, |v, cx| v.open_card(Some(Card::Measure), cx));
    assert!(on(&v, cx, |v| !v.section_editing() && v.inspect.section == Some(s)));

    act(&v, cx, |v, cx| v.open_card(None, cx));
    act(&v, cx, |v, cx| v.aim_section(cx));
    act(&v, cx, |v, cx| {
        v.tool = Some(run());
        cx.notify();
    });
    assert!(on(&v, cx, |v| !v.section_aiming()));
}

#[gpui::test]
fn a_click_selects_the_body_behind_what_the_cut_takes_away(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let d = on(&v, cx, |v| v.ray_at(v.to_screen(MID).unwrap()).1);
    let mut behind = Body::clone(&slanted());
    behind.id = "body2".into();
    for p in behind.positions.chunks_exact_mut(3).chain(behind.edges.points.chunks_exact_mut(3)) {
        p.copy_from_slice(&(Vec3::new(p[0], p[1], p[2]) + d * 40.0).to_array());
    }
    let bodies = [slanted(), Arc::new(behind)];
    let at = act(&v, cx, |v, cx| {
        v.built = bodies.to_vec();
        v.show(&bodies);
        cx.notify();
        let side = v.win.camera.view().row(0).truncate().normalize();
        v.to_screen(MID + side * 2.5).unwrap()
    });
    let picked = |cx: &mut VisualTestContext| {
        on(&v, cx, |v| v.picking.selection.picks.iter().filter_map(Pick::body).map(str::to_string).collect::<Vec<_>>())
    };
    click(cx, at);
    assert_eq!(picked(cx), ["body1"]);
    act(&v, cx, |v, cx| v.clear_selection(cx));
    act(&v, cx, |v, cx| v.arm_section(Section::on_plane(MID + d * 20.0, d, MID + d * 20.0).unwrap(), cx));
    click(cx, at);
    assert_eq!(picked(cx), ["body2"]);
    assert!(on(&v, cx, |v| v.section_editing()), "a click beside the arrow leaves the edit open");
}

#[gpui::test]
fn a_curved_face_is_refused_and_the_tool_waits_on(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let mut round = Body::clone(&slanted());
    let normals = round.normals.as_mut().unwrap();
    // The two faces across y get the normals of one round about x, which has a tangent plane but is not flat.
    let positions = &round.positions;
    for i in 8..16 {
        let p = Vec3::from_slice(&positions[i * 3..i * 3 + 3]);
        let local = turn().inverse() * (p - MID);
        let n = turn() * Vec3::new(0.0, local.y, local.z).normalize();
        normals[i * 3..i * 3 + 3].copy_from_slice(&n.to_array());
    }
    act(&v, cx, |v, cx| {
        v.show(&[Arc::new(round)]);
        v.aim_section(cx);
    });
    let (at, _) = on(&v, cx, |v| spot(v, 1, |v, at| matches!(v.section_target(at), Some(Err(())))));
    hover(cx, at);
    assert!(on(&v, cx, |v| v.hover.is_none()));
    click(cx, at);
    assert_eq!(on(&v, cx, |v| (v.section_aiming(), v.inspect.section)), (true, None));
    assert_eq!(on(&v, cx, |v| v.said.clone()).as_deref(), Some("That face is curved, pick a flat face or a plane"));
    let nothing = on(&v, cx, |v| v.win.bounds.origin + point(px(3.0), px(3.0)));
    click(cx, nothing);
    assert!(on(&v, cx, |v| v.section_aiming()));
}

#[gpui::test]
fn a_plane_row_arms_the_cut_and_other_rows_say_what_is_needed(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let xz = Pick::Plane { id: "XZ".into() };
    assert!(!act(&v, cx, |v, cx| v.section_take_row(Some(&xz), cx)), "rows select as ever while not aiming");
    act(&v, cx, |v, cx| v.aim_section(cx));
    assert!(act(&v, cx, |v, cx| v.section_take_row(Some(&Pick::Body { body: "body1".into() }), cx)));
    let said = "That row is a body, this step needs a plane or a flat face";
    assert_eq!(on(&v, cx, |v| v.said.clone()).as_deref(), Some(said));
    assert!(on(&v, cx, |v| v.section_aiming() && v.inspect.section.is_none()));
    assert!(act(&v, cx, |v, cx| v.section_take_row(Some(&xz), cx)));
    let s = section(&v, cx);
    assert!((s.at - Vec3::new(3.0, 0.0, 5.0)).length() < 1e-3 && s.normal.y.abs() == 1.0, "{s:?}");
}

#[gpui::test]
fn the_arrow_stays_in_clean_view_and_comes_to_a_far_saved_cut(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let n = Vec3::new(0.6, 0.0, 0.8);
    act(&v, cx, |v, cx| {
        let far = Section { at: MID + Vec3::new(0.0, 900.0, 0.0), normal: n, slide: 1.5, ..Section::along(0, MID) };
        v.set_section(Some(far), cx);
        v.edit_section(cx);
    });
    on(&v, cx, |v| {
        assert!((v.section_handle().unwrap().at - (MID + n * 1.5)).length() < 1e-3);
        v.win.display.overlays.on = false;
        assert!(v.section_handle().is_some() && v.section_readout().is_some());
    });
}

fn engine(app: &mut TestAppContext) -> bool {
    let found = fundacad_client::WorkerCommand::locate().is_ok();
    if found {
        app.executor().allow_parking();
    } else {
        eprintln!("skipped: no fundacad-engine");
    }
    found
}

#[gpui::test]
fn a_datum_plane_wins_over_the_body_behind_it(app: &mut TestAppContext) {
    if !engine(app) {
        return;
    }
    let (v, cx) = mounted(app);
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), json!([{ "id": "p1", "type": "datumPlane", "plane": "XZ", "offset": 4.5 }]));
    act(&v, cx, |v, cx| {
        v.open_doc(doc, cx).unwrap();
        v.show(&[slanted()]);
        v.aim_section(cx);
    });
    let datum = |v: &Viewport, at| {
        let (o, d) = v.ray_at(at);
        matches!(v.sketch_target(at), Some(Target::Datum(..))) && v.pick_ray(o, d).is_some()
    };
    let at = on(&v, cx, |v| spot(v, 2, datum).0);
    hover(cx, at);
    assert_eq!(on(&v, cx, |v| v.sketch_ui.datum_hover.clone()).as_deref(), Some("p1"));
    click(cx, at);
    let s = section(&v, cx);
    let plane = on(&v, cx, |v| v.plane_of("p1")).unwrap();
    assert!((s.normal - plane.n.as_vec3()).length() < 1e-6);
    assert!((s.at - Vec3::new(MID.x, plane.origin.y as f32, MID.z)).length() < 1e-3, "{s:?}");
    assert!(on(&v, cx, |v| v.sketch_ui.datum_hover.is_none()));
}

#[gpui::test]
fn a_cut_is_saved_and_opens_again_and_is_no_undo_step(app: &mut TestAppContext) {
    if !engine(app) {
        return;
    }
    let (v, cx) = mounted(app);
    act(&v, cx, |v, cx| {
        v.open_doc(crate::files::new_document(), cx).unwrap();
        v.show(&[slanted()]);
        v.arm_section(Section::on_plane(MID, Vec3::new(0.36, -0.48, 0.8), MID).unwrap(), cx);
    });
    keys(&v, cx, "2 . 5 enter");
    act(&v, cx, |v, cx| {
        v.flip_section(cx);
        v.edit_section(cx);
    });
    keys(&v, cx, "g");
    let s = section(&v, cx);
    assert_eq!((s.slide, s.flip, s.ghost), (2.5, false, 3));
    let saved = on(&v, cx, |v| serde_json::to_string(&*v.doc_for_save().unwrap()).unwrap());
    assert!(on(&v, cx, |v| !v.can_undo()));
    act(&v, cx, |v, cx| {
        v.stop_section(cx);
        v.open_doc(serde_json::from_str(&saved).unwrap(), cx).unwrap();
    });
    assert_eq!(section(&v, cx), s);
    assert!(on(&v, cx, |v| !v.section_editing() && !v.can_undo()));
}
