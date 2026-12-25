use gpui::prelude::*;
use gpui::{div, px, Context, Render, Window};

use super::button;
use crate::i18n::t;
use crate::shell::items::WIDTH;
use crate::theme::{ActiveTheme as _, S_2, S_3};

struct Footer;

impl Render for Footer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        div().w(px(WIDTH)).p(px(S_3)).flex().gap(px(S_2)).debug_selector(|| "footer".into()).children([
            button(&theme, "mirror-apply", Some("mirror"), t("mirror.apply"), true, None),
            button(&theme, "mirror-cancel", None, t("common.cancel"), false, None),
        ])
    }
}

#[test]
fn the_mirror_buttons_keep_their_words_off_their_edges() {
    let mut app = crate::shell::test_app::with_real_letters();
    let (_, cx) = app.add_window_view(|_, _| Footer);
    for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::speak(lang);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let mut at = |name| cx.debug_bounds(name).expect("drawn");
        let (footer, apply, cancel, icon) = (at("footer"), at("mirror-apply"), at("mirror-cancel"), at("icon-mirror"));
        // Icon and words are centered together, so the room before the icon is the room after the words.
        assert!(icon.left() - apply.left() >= px(S_2 - 0.5), "{lang}: {icon:?} in {apply:?}");
        assert!(
            cancel.left() >= apply.right() && cancel.right() <= footer.right() - px(S_3 - 0.5),
            "{lang}: {cancel:?}"
        );
    }
}
