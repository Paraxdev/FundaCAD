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
