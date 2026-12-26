use super::welcome::{decide, news_title, shows_at_launch, News, NOTES};

#[test]
fn whats_new_shows_once_per_version_to_a_returning_user() {
    assert_eq!(decide(true, None, "2.1.0", true), News::Show);
    assert_eq!(decide(true, Some("2.0.0"), "2.1.0", true), News::Show);
    assert_eq!(decide(true, Some("2.1.0"), "2.1.0", true), News::Nothing);
    assert_eq!(decide(false, None, "2.1.0", true), News::Record);
    assert_eq!(decide(true, None, "2.1.0", false), News::Nothing);
}

#[test]
fn whats_new_does_not_reshow_on_each_indev_build() {
    assert_eq!(decide(true, Some("2.0.0-indev.0"), "2.0.0-indev.41", true), News::Nothing);
    assert_eq!(decide(true, Some("2.0.0"), "2.0.0-indev.42", true), News::Nothing);
    assert_eq!(decide(true, Some("2.0.0-indev.42"), "2.1.0-indev.1", true), News::Show);
}

#[test]
fn the_card_title_names_a_numbered_version() {
    assert_eq!(news_title("2.1.0"), "What's new in FundaCAD 2.1.0");
    assert_eq!(news_title("dev"), "What's new in FundaCAD");
}

#[test]
fn every_note_has_its_lines() {
    assert!(!NOTES.is_empty());
    for g in NOTES {
        assert_ne!(crate::i18n::t(g.title), g.title);
        assert!(!g.bullets.is_empty());
        for b in g.bullets {
            assert_ne!(crate::i18n::t(b), *b, "{b} has no English line");
        }
    }
}

#[test]
fn home_shows_at_launch_unless_a_file_opens_or_it_is_off() {
    assert!(shows_at_launch(false, true));
    assert!(!shows_at_launch(true, true));
    assert!(!shows_at_launch(false, false));
}
