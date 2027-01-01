use gpui::prelude::*;
use gpui::{div, px, Context, Entity, FocusHandle, IntoElement, Render, TestAppContext, VisualTestContext, Window};

use super::{confirm, confirm_secret, fill, menu_open, open_menu, toggle_palette, Choice, MenuItem, MenuRow, Overlay};

/// Two Tab stops behind the overlay, the first the one that asks.
struct Bench {
    overlay: Entity<Overlay>,
    stops: [FocusHandle; 2],
}

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let stops = self.stops.iter().map(|f| div().size(px(9.)).track_focus(f));
        div().size_full().relative().children(stops).child(self.overlay.clone())
    }
}

fn bench(app: &mut TestAppContext) -> (FocusHandle, &mut VisualTestContext) {
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::ui::reach::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        super::init(cx);
    });
    let mut asker = None;
    // The app's own window root, which binds Tab.
    let (_, cx) = app.add_window_view(|window, cx| {
        let stops = [0, 1].map(|_| cx.focus_handle().tab_stop(true));
        asker = Some(stops[0].clone());
        let bench = cx.new(|cx| Bench { overlay: super::new(cx), stops });
        gpui_kit::base::Root::new(bench, window, cx)
    });
    let asker = asker.unwrap();
    cx.update(|window, cx| {
        window.activate_window();
        window.focus(&asker, cx);
    });
    draw(cx);
    (asker, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn focused(cx: &mut VisualTestContext) -> Option<FocusHandle> {
    cx.update(|window, cx| window.focused(cx))
}

#[test]
fn tab_goes_round_the_answers_and_the_asker_gets_the_keys_back() {
    let mut app = TestAppContext::single();
    let (asker, cx) = bench(&mut app);
    for (keys, answer) in [
        (&["enter"][..], Some(0)),
        (&["tab", "space"], Some(1)),
        (&["tab", "tab", "tab", "enter"], Some(0)),
        (&["shift-tab", "enter"], Some(2)),
        (&["shift-tab", "shift-tab", "enter"], Some(1)),
        (&["tab", "shift-tab", "tab", "escape"], None),
    ] {
        let rx = cx.update(|window, cx| {
            let choices = vec![Choice::primary("Save"), Choice::danger("Discard"), Choice::plain("Cancel")];
            confirm(window, cx, "Save changes?", choices)
        });
        draw(cx);
        let question = focused(cx);
        assert_ne!(question, Some(asker.clone()));
        for k in keys {
            assert!(rx.is_empty(), "{keys:?} answered before {k}");
            assert_eq!(focused(cx), question, "{keys:?} before {k}");
            cx.simulate_keystrokes(k);
            draw(cx);
        }
        assert_eq!(rx.try_recv(), Ok(answer), "{keys:?}");
        assert_eq!(focused(cx), Some(asker.clone()), "{keys:?}");
    }
}

#[test]
fn tab_goes_from_a_secret_to_the_buttons_and_back() {
    let mut app = TestAppContext::single();
    let (_, cx) = bench(&mut app);
    for (secret, keys, answer) in [
        ("", &["tab", "enter"][..], Some(1)),
        ("", &["shift-tab", "space"], Some(1)),
        ("", &["tab", "tab", "tab", "enter"], Some(1)),
        ("abc", &["tab", "enter"], Some(0)),
        ("abc", &["tab", "tab", "space"], Some(1)),
        ("abc", &["tab", "right", "right", "right", "enter"], Some(1)),
        ("abc", &["tab", "tab", "tab", "enter"], Some(0)),
        ("abc", &["tab", "tab", "escape"], None),
    ] {
        let (rx, input) = cx.update(|window, cx| {
            confirm_secret(window, cx, "The key?", vec![Choice::primary("Keep"), Choice::plain("Cancel")])
        });
        cx.update(|window, cx| fill(window, cx, secret));
        draw(cx);
        for k in keys {
            assert!(rx.is_empty(), "{secret:?} {keys:?} answered before {k}");
            cx.simulate_keystrokes(k);
            draw(cx);
        }
        assert_eq!(rx.try_recv(), Ok(answer), "{secret:?} {keys:?}");
        assert_eq!(cx.read(|cx| input.read(cx).value().to_string()), secret, "{keys:?}");
    }
}

#[test]
fn tab_stays_in_a_menu_and_in_the_command_search() {
    let mut app = TestAppContext::single();
    let (asker, cx) = bench(&mut app);
    cx.update(|window, cx| {
        let rows = vec![MenuRow::Item(MenuItem::call("One", |_, _| {}))];
        open_menu(window, cx, gpui::point(px(40.), px(70.)), rows)
    });
    draw(cx);
    let menu = focused(cx);
    for k in ["tab", "shift-tab"] {
        cx.simulate_keystrokes(k);
        draw(cx);
        assert_eq!((focused(cx), cx.read(menu_open)), (menu.clone(), true), "{k}");
    }
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!((focused(cx), cx.read(menu_open)), (Some(asker.clone()), false));

    cx.update(toggle_palette);
    draw(cx);
    let search = focused(cx);
    assert_ne!(search, Some(asker.clone()));
    for k in ["tab", "shift-tab"] {
        cx.simulate_keystrokes(k);
        draw(cx);
        assert_eq!(focused(cx), search, "{k}");
    }
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(focused(cx), Some(asker));
}
