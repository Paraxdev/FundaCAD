use crate::theme::{ActiveTheme, FS_BODY};
use crate::ui::{row_label, text};
use gpui::{
    accesskit::Node, div, Context, Element, IntoElement, ParentElement, Render, Role, Styled, StyledText, TextLayout,
    Window,
};
use serde_json::json;

use super::{chips, labels, step_button, Marks};

#[test]
fn the_whole_history_name_reaches_the_hint_and_the_screen_reader() {
    let name = "Fillet around the outside of the left mounting bracket, including the rear lug";
    let step = json!({"type": "fillet", "name": name});
    let step = step.as_object().unwrap();
    let tip = chips::tooltip(step, 3, &Marks::default());
    assert!(tip.lines().any(|line| line == name));
    for hint in [Some(tip.into()), None] {
        let button = step_button(3, labels::row_name(step).into(), hint);
        let mut node = Node::new(button.a11y_role().unwrap());
        button.write_a11y_info(&mut node);
        assert_eq!((node.role(), node.label()), (Role::Button, Some(name)));
    }
}

#[gpui::test]
fn comfortable_text_ends_a_long_row_label_with_an_ellipsis(app: &mut gpui::TestAppContext) {
    struct Row(TextLayout);
    impl Render for Row {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let name = StyledText::new("Outside edge of the mounting bracket above the bearing on the left");
            self.0 = name.layout().clone();
            div().flex().w(gpui::px(super::WIDTH)).child(row_label(text(cx.theme(), FS_BODY), name))
        }
    }
    app.update(|cx| {
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::settings::set(cx, crate::prefs::comfort::KEY, &true);
        crate::prefs::comfort::apply(cx);
    });
    let (row, cx) = app.add_window_view(|_, _| Row(TextLayout::default()));
    cx.run_until_parked();
    let shown = cx.read(|cx| row.read(cx).0.wrapped_text());
    assert!(shown.starts_with("Outside") && shown.ends_with('…') && !shown.contains('\n'), "{shown}");
}
