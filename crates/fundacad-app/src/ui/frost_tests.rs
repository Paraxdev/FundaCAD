//! The rail flyout's ghost: its tiles' glass blur was reported at full strength while the tiles were still fading in,
//! so an interrupted or stalled fade left blurred squircles in the view with nothing drawn over them.

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    div, px, Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, TestAppContext, Window,
};

use super::{take_frosts, tile};
use crate::motion::glass_in_after;
use crate::theme::{T_MED, T_STAGGER};

const TILES: usize = 6;

struct Flyout {
    open: Option<&'static str>,
}

impl Render for Flyout {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::state(cx).theme().clone();
        div().size_full().when_some(self.open, |d, family| {
            d.child(div().flex().flex_col().children((0..TILES).map(|i| {
                let id = ElementId::Name(format!("fly-in:{family}:{i}").into());
                glass_in_after(id, T_STAGGER * i as u32, div().child(tile(&t, 40.)))
            })))
        })
    }
}

fn frame(cx: &mut gpui::VisualTestContext) -> Vec<f32> {
    take_frosts();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    take_frosts().into_iter().map(|f| f.alpha).collect()
}

#[test]
fn an_interrupted_flyout_leaves_no_blur_and_a_reopened_one_settles_fully_open() {
    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), vec![], cx));
    let (view, cx) = app.add_window_view(|_, _| Flyout { open: None });
    assert!(frame(cx).is_empty());

    let set = |open, cx: &mut gpui::VisualTestContext| view.update(cx, |v, cx| (v.open = open, cx.notify()).1);
    set(Some("modify"), cx);
    let first = frame(cx);
    assert!(first.iter().all(|a| *a < 1.), "no tile blurs at full strength before it shows: {first:?}");

    cx.executor().advance_clock(T_STAGGER * 2);
    let mid = frame(cx);
    assert!(mid.len() < TILES && mid.iter().all(|a| *a > 0. && *a < 1.), "mid fade: {mid:?}");

    set(Some("create"), cx);
    cx.executor().advance_clock(T_STAGGER);
    set(Some("modify"), cx);
    cx.executor().advance_clock(T_STAGGER);
    set(None, cx);
    assert!(frame(cx).is_empty(), "a flyout closed mid fade reports no glass");
    cx.executor().advance_clock(Duration::from_secs(1));
    assert!(frame(cx).is_empty(), "and nothing comes back later");

    set(Some("modify"), cx);
    frame(cx);
    cx.executor().advance_clock(T_STAGGER * TILES as u32 + T_MED + Duration::from_millis(50));
    assert_eq!(frame(cx), vec![1.; TILES], "a reopened flyout settles fully open");
}

struct Cut;

impl Render for Cut {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::state(cx).theme().clone();
        let card = || div().flex_none().relative().h(px(80.)).child(super::frost(4., 0.));
        let list = div().id("list").w(px(60.)).h(px(100.)).flex().flex_col().overflow_y_scroll();
        div().size_full().bg(t.bg).child(list.children([card(), card(), card()]))
    }
}

#[test]
fn a_card_its_list_cuts_off_is_blurred_only_where_it_shows() {
    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), vec![], cx));
    let (_, cx) = app.add_window_view(|_, _| Cut);
    take_frosts();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let seen: Vec<_> = take_frosts().iter().map(|f| (f.bounds.top().as_f32(), f.bounds.size.height.as_f32())).collect();
    assert_eq!(seen, [(0., 80.), (80., 20.)]);
}
