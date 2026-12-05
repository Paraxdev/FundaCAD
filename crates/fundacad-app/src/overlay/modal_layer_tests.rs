use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{deferred, div, Context, Entity, IntoElement, Modifiers, MouseButton, Render, TestAppContext, Window};

use super::{confirm, Choice, Overlay};

/// Stands in for a viewport overlay such as the blend HUD: deferred, covering the window, catching presses.
struct Bench {
    overlay: Entity<Overlay>,
    hud_hit: Rc<Cell<bool>>,
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let hit = self.hud_hit.clone();
        let hud = div()
            .id("hud")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, _, _| hit.set(true));
        div().size_full().relative().child(div().absolute().inset_0().child(deferred(hud))).child(self.overlay.clone())
    }
}

#[test]
fn a_question_draws_above_a_deferred_viewport_overlay() {
    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let hud_hit = Rc::new(Cell::new(false));
    let hit = hud_hit.clone();
    let (_bench, cx) = app.add_window_view(move |_, cx| Bench { overlay: super::new(cx), hud_hit: hit });
    let answer = cx.update(|window, cx| {
        confirm(window, cx, "Save changes?", vec![Choice::primary("Save"), Choice::plain("Cancel")])
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds("confirm-choice-0").expect("the first choice drawn").center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    assert!(!hud_hit.get(), "the HUD under the question took the press");
    assert_eq!(answer.try_recv().ok().flatten(), Some(0));
}
