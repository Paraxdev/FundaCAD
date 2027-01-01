use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{div, point, px, Context, Entity, IntoElement, Modifiers, Render, TestAppContext, Window};

use super::{menu_open, open_menu, MenuItem, MenuRow, Overlay};

struct Bench(Entity<Overlay>);

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

#[test]
fn a_press_in_an_open_submenu_runs_its_row() {
    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let (_bench, cx) = app.add_window_view(|_, cx| Bench(super::new(cx)));
    let ran = Rc::new(Cell::new(false));
    let run = ran.clone();
    let inner = MenuRow::Item(MenuItem::call("Inner", move |_, _| run.set(true)));
    cx.update(|window, cx| {
        let rows = vec![MenuRow::Submenu { label: "More".into(), rows: vec![inner] }];
        open_menu(window, cx, point(px(100.), px(100.)), rows);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("down right");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds("menu-Inner").expect("the submenu is drawn").center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    assert!(ran.get(), "the press closed the menu before the row could run");
    assert!(!cx.read(menu_open));
}

#[test]
fn a_long_submenu_stays_in_the_window_and_scrolls_to_the_row_the_keys_are_on() {
    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let (_bench, cx) = app.add_window_view(|_, cx| Bench(super::new(cx)));
    cx.update(|window, cx| {
        let inner = (0..100).map(|i| MenuRow::Item(MenuItem::call(format!("Inner {i}"), |_, _| {}))).collect();
        let rows = vec![MenuRow::Submenu { label: "More".into(), rows: inner }];
        open_menu(window, cx, point(px(100.), px(100.)), rows);
    });
    let mut keys = |keys: &str| {
        cx.simulate_keystrokes(keys);
        for _ in 0..2 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
        let height = cx.update(|window, _| window.viewport_size().height);
        let card = cx.debug_bounds("menu-sub").expect("the submenu is drawn");
        assert!(card.top() >= px(0.) && card.bottom() <= height, "{card:?}");
        (card, cx.debug_bounds("menu-Inner 99"))
    };
    let (card, last) = keys("down right");
    assert!(last.is_none_or(|b| b.top() > card.bottom()));
    let (card, last) = keys("up");
    let last = last.expect("the last row is drawn");
    assert!(last.top() >= card.top() && last.bottom() <= card.bottom(), "{last:?} in {card:?}");
}

#[test]
fn a_letter_goes_to_the_next_row_that_starts_with_it() {
    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let (bench, cx) = app.add_window_view(|_, cx| Bench(super::new(cx)));
    cx.update(|window, cx| {
        let row = |label: &'static str| MenuItem::call(label, |_, _| {});
        let rows = vec![
            MenuRow::Item(row("Save")),
            MenuRow::Item(row("Suppress").disabled(true)),
            MenuRow::Separator,
            MenuRow::Item(row("save as")),
            MenuRow::Submenu {
                label: "Open".into(),
                rows: ["One", "Two", "Three"].map(|l| MenuRow::Item(row(l))).into(),
            },
        ];
        open_menu(window, cx, point(px(100.), px(100.)), rows);
    });
    let mut lit = |keys: &str| {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        cx.read(|cx| bench.read(cx).0.read(cx).menu.as_ref().map(|m| (m.active, m.sub)))
    };
    assert_eq!(lit("s"), Some((Some(0), None)));
    assert_eq!(lit("s"), Some((Some(3), None)), "the greyed row is passed by");
    assert_eq!(lit("s"), Some((Some(0), None)), "round the end");
    assert_eq!(lit("x"), Some((Some(0), None)));
    assert_eq!(lit("o right"), Some((Some(4), Some((4, None)))));
    assert_eq!(lit("t"), Some((Some(4), Some((4, Some(1))))));
    assert_eq!(lit("t"), Some((Some(4), Some((4, Some(2))))));
}

#[test]
fn a_long_menu_with_a_submenu_scrolls_and_the_submenu_is_pressed_beside_it() {
    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let (_bench, cx) = app.add_window_view(|_, cx| Bench(super::new(cx)));
    let ran = Rc::new(Cell::new(false));
    let run = ran.clone();
    cx.update(|window, cx| {
        let mut rows: Vec<_> = (0..100).map(|i| MenuRow::Item(MenuItem::call(format!("Row {i}"), |_, _| {}))).collect();
        let inner = MenuRow::Item(MenuItem::call("Inner", move |_, _| run.set(true)));
        rows.push(MenuRow::Submenu { label: "More".into(), rows: vec![inner] });
        open_menu(window, cx, point(px(100.), px(100.)), rows);
    });
    cx.simulate_keystrokes("up right");
    for _ in 0..2 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let height = cx.update(|window, _| window.viewport_size().height);
    let card = cx.debug_bounds("menu-card").expect("the menu is drawn");
    assert!(card.top() >= px(0.) && card.bottom() <= height, "{card:?}");
    let inner = cx.debug_bounds("menu-Inner").expect("the submenu is drawn");
    assert!(inner.left() >= card.right() && inner.bottom() <= height, "{inner:?} beside {card:?}");
    cx.simulate_click(inner.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(ran.get(), "the press reaches the row");
}
