use gpui::{px, size};

use super::escape_tests::{opened, redraw};
use crate::i18n::t;

#[test]
fn add_stays_inside_the_rows_of_the_narrowest_panel() {
    let mut app = crate::shell::test_app::with_real_letters();
    let Some((_, _, cx)) = opened(&mut app) else { return };
    cx.simulate_resize(size(px(900.), px(700.)));
    for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::speak(lang);
        redraw(cx);
        let mut at = |name| cx.debug_bounds(name).expect(name);
        let (rows, add) = (at("params-rows"), at("params-add"));
        assert!(add.left() >= rows.left() && add.right() <= rows.right(), "{lang}: {add:?} in {rows:?}");
    }
}

#[test]
fn a_label_beside_a_plus_or_save_icon_has_no_plus_of_its_own() {
    for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::speak(lang);
        for key in ["params.add", "extraParams.check.add", "extraParams.group.add", "extraParams.config.save"] {
            assert!(!t(key).starts_with('+'), "{lang} {key}: {}", t(key));
        }
    }
}
