use gpui::{font, px, App, TestAppContext};

use crate::prefs::{access_chosen, reset_access};
use crate::theme::{line_normal, FS_BODY};

#[gpui::test]
fn comfortable_text_opens_letters_words_and_lines_until_the_page_is_reset(app: &mut TestAppContext) {
    let (cx, _overlay) = crate::overlay::test_window(app);
    cx.update(|_, cx| {
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        let size = px(100.);
        let room = |cx: &App| {
            let t = cx.text_system();
            let id = t.resolve_font(&font(crate::theme::UI_FONT));
            [t.layout_width(id, size, 'm'), t.layout_width(id, size, ' '), line_normal(FS_BODY)]
        };
        let before = room(cx);
        crate::settings::set(cx, super::KEY, &true);
        super::apply(cx);
        let [letter, space, line] = room(cx);
        assert!((letter - before[0] - px(12.)).abs() < px(0.01));
        assert!((space - before[1] - px(28.)).abs() < px(0.01));
        assert_eq!(line, px(20.));
        assert!(access_chosen());
        reset_access(cx);
        assert_eq!(room(cx), before);
        assert!(!access_chosen());
    });
}
