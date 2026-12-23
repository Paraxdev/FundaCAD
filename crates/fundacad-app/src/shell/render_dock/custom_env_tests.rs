use gpui::{
    div, point, px, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window,
};

use super::{env_turn_row, exposure_row};
use crate::theme::ActiveTheme as _;
use crate::viewport::panorama::{hold, DocEnv, Pano};
use crate::viewport::Viewport;

struct Row(Entity<Viewport>);

impl Render for Row {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let exposure = self.0.read(cx).doc_env().map_or(0.0, |e| e.exposure);
        let line = |name: &'static str| div().w(px(300.)).h(px(24.)).debug_selector(move || name.into());
        div()
            .child(line("turn-row").child(env_turn_row(&self.0, &t, cx)))
            .child(line("exposure-row").child(exposure_row(&self.0, &t, exposure)))
    }
}

fn drag(cx: &mut VisualTestContext, from: f32, to: f32) {
    drag_row("turn-row", cx, from, to);
}

fn drag_row(row: &'static str, cx: &mut VisualTestContext, from: f32, to: f32) {
    cx.run_until_parked();
    let b = cx.debug_bounds(row).expect("the row is drawn");
    let at = |f: f32| point(b.left() + b.size.width * f, b.center().y);
    cx.simulate_mouse_move(at(from), None, Modifiers::default());
    cx.simulate_mouse_down(at(from), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at((from + to) / 2.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(to), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at(to), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn row_window() -> (TestAppContext, Entity<Viewport>) {
    let app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), vec![], cx));
    let vp = app.update(|cx| cx.new(|_| Viewport::new()));
    (app, vp)
}

/// A document runs in the engine process, which the app's CI job does not build.
fn no_engine() -> bool {
    let missing = fundacad_client::WorkerCommand::locate().is_err();
    if missing {
        eprintln!("skipped: no fundacad-engine to open a document in");
    }
    missing
}

fn room_turn(vp: &Entity<Viewport>, cx: &VisualTestContext) -> f32 {
    cx.read(|cx| vp.read(cx).display().trace.turn)
}

fn doc_turn(vp: &Entity<Viewport>, cx: &VisualTestContext) -> Option<f32> {
    cx.read(|cx| vp.read(cx).doc_env().map(|e| e.turn))
}

/// A new document lit by a panorama of its own `id`.
fn light_with_a_panorama(vp: &Entity<Viewport>, id: &str, cx: &mut VisualTestContext) {
    let env = DocEnv { hash: id.repeat(2), name: "sky.hdr".into(), turn: 0.0, exposure: 0.0, saved: None, behind: None };
    hold(env.look().id, Pano { width: 2, height: 1, rgb: vec![[1.0; 3]; 2] });
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| {
            v.open_doc(crate::files::new_document(), cx).expect("the document opens");
            v.set_env(Some(env), None, None, cx).expect("the panorama lights it");
        })
    });
}

#[test]
fn dragging_rotation_turns_a_room_up_to_its_end_and_back() {
    let (mut app, vp) = row_window();
    let (_, cx) = app.add_window_view(|_, _| Row(vp.clone()));
    drag(cx, 0.5, 0.6);
    let first = room_turn(&vp, cx);
    assert!(first > 0.0 && first < 360.0, "{first}");
    drag(cx, 0.6, 0.7);
    let second = room_turn(&vp, cx);
    assert!(second > first, "{first} then {second}");
    drag(cx, 0.7, 1.3);
    assert_eq!(room_turn(&vp, cx), 360.0, "the right end stays where the hand left it");
    drag(cx, 0.7, 0.0);
    assert_eq!(room_turn(&vp, cx), 0.0);
}

#[test]
fn dragging_rotation_turns_a_panorama_one_undo_step_a_drag() {
    if no_engine() {
        return;
    }
    let (mut app, vp) = row_window();
    let (_, cx) = app.add_window_view(|_, _| Row(vp.clone()));
    drag(cx, 0.5, 0.6);
    let room = room_turn(&vp, cx);
    light_with_a_panorama(&vp, "5a11000000000201", cx);
    drag(cx, 0.45, 0.5);
    let first = doc_turn(&vp, cx);
    assert!(first.is_some_and(|t| t > 0.0 && t < 360.0), "{first:?}");
    drag(cx, 0.55, 1.3);
    assert_eq!(doc_turn(&vp, cx), Some(360.0));
    let mut undo = || {
        cx.update(|_, cx| vp.update(cx, |v, cx| v.undo(cx)));
        cx.run_until_parked();
        doc_turn(&vp, cx)
    };
    assert_eq!([undo(), undo()], [first, Some(0.0)]);
    assert_eq!(room_turn(&vp, cx), room, "the room keeps its own turn");
}

#[test]
fn dragging_exposure_is_one_undo_step_a_drag() {
    if no_engine() {
        return;
    }
    let (mut app, vp) = row_window();
    let (_, cx) = app.add_window_view(|_, _| Row(vp.clone()));
    light_with_a_panorama(&vp, "5a11000000000202", cx);
    let exposure = |cx: &VisualTestContext| cx.read(|cx| vp.read(cx).doc_env().map(|e| e.exposure));
    drag_row("exposure-row", cx, 0.6, 0.7);
    let first = exposure(cx);
    assert!(first.is_some_and(|e| e > 0.0 && e < 4.0), "{first:?}");
    drag_row("exposure-row", cx, 0.7, 1.3);
    assert_eq!(exposure(cx), Some(4.0));
    let mut undo = || {
        cx.update(|_, cx| vp.update(cx, |v, cx| v.undo(cx)));
        cx.run_until_parked();
        exposure(cx)
    };
    assert_eq!([undo(), undo()], [first, Some(0.0)]);
}
