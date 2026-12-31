use std::prelude::v1::test;

use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::prefs::{open_at, view, Page};

fn card(name: &str, cx: &mut VisualTestContext) -> Entity<LimitCard> {
    crate::settings::use_dir(&crate::settings::tests::temp_dir(name));
    cx.update(|window, cx| {
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        open_at(Page::Experimental, window, cx);
        view(cx).expect("Preferences open").update(cx, |p, cx| p.limit_card(window, cx))
    })
}

fn type_in(cx: &mut VisualTestContext, card: &Entity<LimitCard>, limit: Limit, text: &str) {
    cx.update(|window, cx| {
        card.update(cx, |c, cx| {
            let input = c.rows.iter().find(|r| r.limit == limit).unwrap().input.clone();
            input.update(cx, |s, cx| s.set_value(text.to_string(), window, cx));
            c.commit(limit, window, cx);
        })
    });
}

fn shown(cx: &mut VisualTestContext, card: &Entity<LimitCard>, limit: Limit) -> (String, Option<String>) {
    cx.update(|_, cx| {
        let row = card.read(cx).rows.iter().find(|r| r.limit == limit).unwrap();
        (row.input.read(cx).value().to_string(), row.error.clone())
    })
}

#[test]
fn a_wrong_limit_says_why_and_changes_nothing_and_reset_puts_all_back() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let card = card("limit-card-wrong", cx);
    type_in(cx, &card, Limit::UndoSteps, "5");
    let (text, why) = shown(cx, &card, Limit::UndoSteps);
    assert_eq!((text.as_str(), why), ("5", Some(tr!("prefs.limits.invalid", min = "10", max = "2000"))));
    assert_eq!(limits::changed(), []);

    type_in(cx, &card, Limit::UndoSteps, "1 000");
    assert_eq!(shown(cx, &card, Limit::UndoSteps), ("1000".into(), None));
    type_in(cx, &card, Limit::CacheSize, "20");
    assert_eq!(limits::changed(), [Limit::UndoSteps, Limit::CacheSize]);

    cx.update(|window, cx| card.update(cx, |c, cx| c.reset(window, cx)));
    assert_eq!(limits::changed(), []);
    assert_eq!(shown(cx, &card, Limit::UndoSteps).0, "200");
    assert_eq!(shown(cx, &card, Limit::CacheSize).0, limits::Limit::CacheSize.text(0));
}

#[test]
fn a_typed_limit_is_stored_when_the_page_is_left() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let card = card("limit-card-left", cx);
    cx.update(|window, cx| {
        let input = card.read(cx).rows[0].input.clone();
        input.update(cx, |s, cx| s.set_value("300000", window, cx));
        open_at(Page::Viewport, window, cx);
    });
    assert_eq!(limits::changed(), [Limit::Triangles]);
}
