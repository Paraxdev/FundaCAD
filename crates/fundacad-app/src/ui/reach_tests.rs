use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    div, Context, FocusHandle, InteractiveElement as _, IntoElement, Modifiers, MouseButton, ParentElement as _,
    Render, TestAppContext, Window,
};

use super::{across, dialog, reveal_by, step};
use crate::ui::button::Button;
use crate::ui::look::Control as _;

#[test]
fn a_control_past_an_edge_of_its_pane_moves_the_pane_as_far_as_it_needs() {
    let pane = (100., 300.);
    assert_eq!(reveal_by(pane, (150., 180.), 10.), 0., "in view already");
    assert_eq!(reveal_by(pane, (310., 330.), 10.), -40.);
    assert_eq!(reveal_by(pane, (60., 80.), 10.), 50.);
    assert_eq!(reveal_by(pane, (120., 500.), 10.), -10., "one too tall shows its top");
}

#[test]
fn arrows_go_round_a_row_and_skip_what_is_disabled() {
    let off = [false, true, false, false];
    assert_eq!(across("right", 0, &off), Some(2));
    assert_eq!(across("left", 2, &off), Some(0));
    assert_eq!(across("right", 3, &off), Some(0));
    assert_eq!(across("left", 0, &off), Some(3));
    assert_eq!((across("home", 3, &off), across("end", 0, &off)), (Some(0), Some(3)));
    assert_eq!(across("down", 0, &off), None);
    assert_eq!(across("right", 0, &[true, true]), None);
}

struct Two {
    dialog: Option<FocusHandle>,
    pressed: Rc<RefCell<u32>>,
}

impl Render for Two {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let pressed = self.pressed.clone();
        let button = Button::new("reach-button", "Go").on_click(move |_, _, _| *pressed.borrow_mut() += 1);
        match &self.dialog {
            Some(f) => dialog(f, div().track_focus(f).child(button)).into_any_element(),
            None => button.into_any_element(),
        }
    }
}

/// How often a click ran the button, and whether that and a Tab gave it the focus.
fn press(in_dialog: bool) -> (u32, bool, bool) {
    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let pressed = Rc::new(RefCell::new(0));
    let count = pressed.clone();
    let (_, cx) =
        app.add_window_view(|_, cx| Two { dialog: in_dialog.then(|| cx.focus_handle()), pressed: pressed.clone() });
    cx.run_until_parked();
    let at = cx.debug_bounds("reach-button").expect("drawn").center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let clicked = cx.update(|window, cx| window.focused(cx).is_some());
    let tabbed = cx.update(|window, cx| {
        window.blur(cx);
        step(None, false, window, cx);
        window.focused(cx).is_some()
    });
    let n = *count.borrow();
    (n, clicked, tabbed)
}

#[test]
fn a_kit_button_takes_the_focus_in_a_dialog_only() {
    assert_eq!(press(true), (1, true, true));
    assert_eq!(press(false), (1, false, false), "the keys stay with the view");
}
