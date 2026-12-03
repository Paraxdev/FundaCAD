use std::cell::RefCell;
use std::rc::Rc;

use gpui::{actions, div, prelude::*, FocusHandle, KeyBinding, TestAppContext};

actions!(sketch_tab_test, [WalkFocus]);

struct View {
    focus: FocusHandle,
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Render for View {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let (a, k) = (self.log.clone(), self.log.clone());
        div()
            .size_full()
            .track_focus(&self.focus)
            .key_context("Workspace")
            .on_action(move |_: &WalkFocus, _, _| a.borrow_mut().push("walk"))
            .on_key_down(move |_, _, _| k.borrow_mut().push("listener"))
    }
}

/// The root binds Tab to walk focus, so the viewport's key listener never hears it. The shell's interceptor hands
/// it to the viewport, and a stop from inside the viewport's own update keeps it from the binding.
#[test]
fn tab_reaches_the_sketch_through_the_interceptor_and_skips_the_focus_walk() {
    let mut app = TestAppContext::single();
    let log = Rc::new(RefCell::new(Vec::new()));
    let l = log.clone();
    let (view, cx) = app.add_window_view(|_, cx| View { focus: cx.focus_handle(), log: l });
    cx.update(|window, cx| {
        cx.bind_keys([KeyBinding::new("tab", WalkFocus, Some("Workspace"))]);
        let focus = view.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    cx.simulate_keystrokes("tab");
    assert_eq!(*log.borrow(), ["walk"]);

    log.borrow_mut().clear();
    let v = view.clone();
    let _keep = cx.update(|_, cx| {
        cx.intercept_keystrokes(move |e, _, cx| {
            if e.keystroke.key == "tab" {
                v.update(cx, |v, cx| {
                    v.log.borrow_mut().push("sketch");
                    cx.stop_propagation();
                });
            }
        })
    });
    cx.simulate_keystrokes("tab");
    assert_eq!(*log.borrow(), ["sketch"]);
}
