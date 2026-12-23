use gpui::{
    div, point, px, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window,
};

use super::env_turn_row;
use crate::theme::ActiveTheme as _;
use crate::viewport::panorama::{hold, DocEnv, Pano};
use crate::viewport::Viewport;

struct Row(Entity<Viewport>);

impl Render for Row {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        div().child(
            div().w(px(300.)).h(px(16.)).debug_selector(|| "turn-row".into()).child(env_turn_row(&self.0, &t, cx)),
        )
    }
}

fn drag(cx: &mut VisualTestContext, from: f32, to: f32) {
    cx.run_until_parked();
    let b = cx.debug_bounds("turn-row").expect("the row is drawn");
    let at = |f: f32| point(b.left() + b.size.width * f, b.center().y);
    cx.simulate_mouse_move(at(from), None, Modifiers::default());
    cx.simulate_mouse_down(at(from), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at((from + to) / 2.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(to), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at(to), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

#[test]
fn dragging_rotation_turns_a_room_and_an_imported_panorama_each_in_its_own_place() {
    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), vec![], cx));
    let vp = app.update(|cx| cx.new(|_| Viewport::new()));
    let (_, cx) = app.add_window_view(|_, _| Row(vp.clone()));
    let room = |cx: &mut VisualTestContext| cx.read(|cx| vp.read(cx).display().trace.turn);
    drag(cx, 0.5, 0.6);
    let first = room(cx);
    assert!(first > 0.0 && first < 360.0, "{first}");
    drag(cx, 0.6, 0.7);
    let second = room(cx);
    assert!(second > first, "{first} then {second}");

    // A document needs the engine, which a bare checkout has not built.
    let doc = crate::files::new_document();
    if cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).is_err()) {
        eprintln!("no engine, the panorama half is skipped");
        return;
    }
    let hash = "5a11000000000201".repeat(2);
    let env = DocEnv { hash: hash.clone(), name: "sky.hdr".into(), turn: 0.0, exposure: 0.0, saved: None };
    hold(env.look().id, Pano { width: 2, height: 1, rgb: vec![[1.0; 3]; 2] });
    let set = cx.update(|_, cx| vp.update(cx, |v, cx| v.set_env(Some(env), None, None, cx).is_ok()));
    assert!(set);
    drag(cx, 0.6, 0.65);
    let turned = cx.read(|cx| vp.read(cx).doc_env().map(|e| e.turn));
    assert!(turned.is_some_and(|t| t > 0.0), "{turned:?}");
    assert_eq!(room(cx), second, "the room keeps its own turn");
}
