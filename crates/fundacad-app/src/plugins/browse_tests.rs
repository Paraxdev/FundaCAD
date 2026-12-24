use gpui::TestAppContext;

use super::{search_input, Browse};

#[test]
fn the_search_placeholder_reads_in_a_new_language_at_the_next_draw() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    cx.update(|window, cx| {
        let search = search_input(window, cx);
        search.update(cx, |s, cx| s.set_placeholder("Suchen", window, cx));
        cx.global_mut::<Browse>().search_language = "none".into();
        search_input(window, cx);
        let shown = search.read(cx).presentation().placeholder().to_string();
        assert_eq!(shown, crate::i18n::t("plugins.browse.search"));
    });
}
