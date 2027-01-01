use std::prelude::v1::test;

use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::prefs::{open_at, view, Page};

struct Host;

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(view(cx))
    }
}

fn appearance(app: &mut TestAppContext) -> &mut VisualTestContext {
    app.update(|cx| {
        gpui_kit::init(cx);
        theme::init(theme::Settings::default(), Vec::new(), cx);
        theme::kit::bind(cx);
    });
    let (_, cx) = app.add_window_view(|window, cx| {
        let host = cx.new(|_| Host);
        gpui_kit::base::Root::new(host, window, cx)
    });
    cx.update(|window, cx| open_at(Page::Appearance, window, cx));
    cx.run_until_parked();
    cx
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

#[test]
fn a_swatch_sets_and_stores_the_color_and_follow_theme_drops_it() {
    let mut app = TestAppContext::single();
    let cx = appearance(&mut app);
    for (own, swatch, follow) in [
        (Own::Accent, "prefs-accent-blue", "prefs-accent-follow"),
        (Own::Select, "prefs-selection-blue", "prefs-selection-follow"),
    ] {
        assert_eq!(own.stored(), None);
        click(cx, swatch);
        assert_eq!((own.stored(), cx.update(|_, cx| own.chosen(cx))), (Some(0x3fa9f5), Some(0x3fa9f5)));
        assert_eq!(cx.update(|_, _| crate::prefs::theme_settings()).choice, theme::SYSTEM_ID);
        click(cx, follow);
        assert_eq!((own.stored(), cx.update(|_, cx| own.chosen(cx))), (None, None));
        let of_theme = cx.update(|_, cx| own.of_theme(cx));
        click(cx, follow);
        assert_eq!(own.stored(), Some(of_theme), "unchecked it starts at the theme's color");
        own.store(None);
    }
}

#[test]
fn a_color_being_dragged_is_shown_and_only_the_last_one_stored() {
    let app = TestAppContext::single();
    app.update(|cx| {
        theme::init(theme::Settings::default(), Vec::new(), cx);
        Own::Accent.set(Some(0x112233), false, cx);
        assert_eq!((Own::Accent.chosen(cx), Own::Accent.stored()), (Some(0x112233), None));
        Own::Accent.set(Some(0x445566), true, cx);
        assert_eq!(crate::prefs::theme_settings().accent, Some(0x445566));
        settings::write(Own::Accent.key(), &"mauve");
        assert_eq!(crate::prefs::theme_settings().accent, None, "a value that is no color follows the theme");
    });
}

#[test]
fn escape_closes_the_open_picker_before_preferences() {
    let mut app = TestAppContext::single();
    let cx = appearance(&mut app);
    click(cx, "prefs-accent-custom");
    assert!(cx.update(|_, cx| crate::ui::colour_picker::any_open(cx)));
    cx.simulate_keystrokes("escape");
    assert!(!cx.update(|_, cx| crate::ui::colour_picker::any_open(cx)));
    assert!(cx.update(|_, cx| view(cx).is_some()));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view(cx).is_none()));
}
