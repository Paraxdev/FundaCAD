use gpui::{TestAppContext, VisualTestContext};

use super::{open_at, view, Page};
use crate::i18n::tr;
use crate::theme::custom;

const ID: &str = "custom-prefs-view-test-ember";

fn ask(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let prefs = view(cx).expect("Preferences open");
        prefs.update(cx, |p, cx| p.ask_remove_theme(ID.into(), window, cx));
    });
    cx.run_until_parked();
}

#[test]
fn removing_a_theme_asks_first_and_cancel_keeps_it() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let (mut theme, _) = custom::parse(r##"{"--accent": "#f0982d"}"##, "Ember.json", &[]).expect("a theme");
    theme.id = ID.into();
    cx.update(|window, cx| {
        crate::theme::init(crate::theme::Settings::default(), vec![theme], cx);
        super::super::set_theme(cx, |s| s.choice = ID.into());
        open_at(Page::Appearance, window, cx);
    });
    let present =
        |cx: &mut VisualTestContext| cx.update(|_, cx| crate::theme::state(cx).custom().iter().any(|c| c.id == ID));

    ask(cx);
    let asked = cx.update(|_, cx| crate::overlay::asking(cx)).expect("a question");
    assert_eq!(asked.0.as_ref(), tr!("prefs.theme.removeTitle", name = "Ember"));
    cx.update(|window, cx| crate::overlay::press(window, cx, "escape"));
    cx.run_until_parked();
    assert!(present(cx));

    ask(cx);
    cx.update(|window, cx| crate::overlay::press(window, cx, "enter"));
    cx.run_until_parked();
    assert!(present(cx), "Enter on a destructive question is Cancel");

    ask(cx);
    cx.update(|window, cx| {
        crate::overlay::press(window, cx, "left");
        crate::overlay::press(window, cx, "enter");
    });
    cx.run_until_parked();
    assert!(!present(cx));
    assert_eq!(cx.update(|_, cx| crate::theme::state(cx).settings().choice.clone()), crate::theme::SYSTEM_ID);
}

#[test]
fn the_home_background_row_sets_the_setting_and_clears_an_old_error() {
    use crate::home::background::{self, Background};
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    cx.update(|window, cx| {
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        open_at(Page::Appearance, window, cx);
    });
    for b in [Background::Workspace, Background::Paper] {
        cx.update(|window, cx| {
            let prefs = view(cx).expect("Preferences open");
            prefs.update(cx, |p, cx| {
                p.home_image_error = Some("old".into());
                p.pick_home_background(b, window, cx);
                assert_eq!(p.home_image_error, None);
            });
        });
        assert_eq!(background::get(), b);
    }
}
