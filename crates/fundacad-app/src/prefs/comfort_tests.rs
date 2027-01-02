use gpui::{font, px, App, TestAppContext, TextRun};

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

#[gpui::test]
fn an_accent_of_its_own_stays_on_its_letter(app: &mut TestAppContext) {
    let (cx, _overlay) = crate::overlay::test_window(app);
    cx.update(|window, cx| {
        let text = "e\u{301} a";
        let drawn = |window: &gpui::Window| {
            let run = TextRun { len: text.len(), font: font(crate::theme::UI_FONT), ..Default::default() };
            let line = window.text_system().layout_line(text, px(100.), &[run], None);
            let glyphs = line.runs.iter().flat_map(|r| &r.glyphs).map(|g| f32::from(g.position.x));
            glyphs.chain([f32::from(line.width)]).collect::<Vec<_>>()
        };
        let before = drawn(window);
        crate::settings::set(cx, super::KEY, &true);
        super::apply(cx);
        let moved: Vec<_> = drawn(window).iter().zip(&before).map(|(a, b)| (a - b).round()).collect();
        assert_eq!(moved, [0., 0., 12., 40., 52.]);
    });
}
