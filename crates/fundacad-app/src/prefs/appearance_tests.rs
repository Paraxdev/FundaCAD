use super::{as_size, css_path, step, theme_from, Background};
use crate::theme::Contrast;

#[test]
fn a_stored_size_snaps_to_a_step_and_steps_stop_at_the_ends() {
    assert_eq!([as_size(None), as_size(Some(f64::NAN)), as_size(Some(127.)), as_size(Some(10.))], [100, 100, 125, 80]);
    assert_eq!(as_size(Some(900.)), 200);
    assert_eq!([step(100, true), step(100, false), step(200, true), step(80, false)], [110, 90, 200, 80]);
    assert_eq!(step(127, true), 150);
}

#[test]
fn an_exported_theme_keeps_the_typed_name() {
    for (typed, name) in [("a/My v1.2", "a/My v1.2.css"), ("a/dusk.CSS", "a/dusk.CSS"), ("a.b/dusk", "a.b/dusk.css")] {
        assert_eq!(css_path(typed.as_ref()), std::path::PathBuf::from(name));
    }
}

#[test]
fn theme_settings_read_back_with_garbage_at_the_defaults() {
    let s = theme_from(Some("light".into()), Some("maximum"), Some("off"), Some(true), Some(true), false);
    assert_eq!((s.choice.as_str(), s.contrast, s.motion), ("light", Contrast::Maximum, false));
    assert!(s.large_targets && s.solid);
    assert_eq!(theme_from(None, Some("standard"), None, None, None, false).contrast, Contrast::Standard);
    assert_eq!(
        theme_from(Some(String::new()), Some("loud"), Some("??"), None, None, false),
        crate::theme::Settings::default()
    );
}

#[test]
fn backgrounds_parse_by_id_and_the_theme_one_has_no_colour() {
    assert_eq!(Background::parse(Some("grey")), Background::Grey);
    assert_eq!(Background::parse(Some("pink")), Background::Theme);
    assert_eq!((Background::Theme.rgb(), Background::Light.rgb()), (None, Some([0xd8, 0xdb, 0xe0])));
}

#[test]
fn animations_never_set_follow_the_os_and_a_stored_choice_wins() {
    let motion = |stored: Option<&str>, os_reduces| theme_from(None, None, stored, None, None, os_reduces).motion;
    assert_eq!([motion(None, true), motion(None, false), motion(Some("??"), true)], [false, true, false]);
    assert_eq!([motion(Some("on"), true), motion(Some("off"), false)], [true, false]);
}

#[test]
fn what_follows_the_os_is_stored_only_when_it_is_changed() {
    let app = gpui::TestAppContext::single();
    app.update(|cx| {
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        super::set_theme(cx, |s| s.solid = true);
        assert_eq!(crate::settings::read::<String>(super::ANIMATIONS_KEY), None);
        assert_eq!(crate::settings::read::<String>(super::CONTRAST_KEY), None);
        super::set_theme(cx, |s| s.contrast = Contrast::Standard);
        assert_eq!(crate::settings::read::<String>(super::CONTRAST_KEY).as_deref(), Some("standard"));
        super::set_theme(cx, |s| s.motion = !s.motion);
        assert!(crate::settings::read::<String>(super::ANIMATIONS_KEY).is_some());
    });
}

#[test]
fn the_environment_backdrop_is_fundacad_1s_switch_and_keeps_the_last_colour() {
    let app = gpui::TestAppContext::single();
    app.update(|cx| {
        super::set_background(Background::Grey, cx);
        super::set_background(Background::Environment, cx);
        assert_eq!(super::background(), Background::Environment);
        assert_eq!(crate::settings::read::<bool>("envBackground"), Some(true));
        assert_eq!(crate::settings::read::<String>("background").as_deref(), Some("grey"));
        assert!(crate::viewport::trace::TracePrefs::load().behind);
        super::set_backdrop_colour(Background::Light, cx);
        assert_eq!((super::background(), super::backdrop_colour()), (Background::Environment, Background::Light));
        super::set_background(Background::Theme, cx);
        assert_eq!(super::background(), Background::Theme);
        assert_eq!(crate::settings::read::<bool>("envBackground"), Some(false));
    });
}
