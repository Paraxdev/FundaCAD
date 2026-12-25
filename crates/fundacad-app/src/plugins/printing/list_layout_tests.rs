use gpui::prelude::*;
use gpui::{div, px, Context, Entity, Render, Window};

use super::{client, install, Dialog, Printing};
use crate::viewport::Viewport;

struct Bench(Entity<Printing>);

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

#[test]
fn a_printer_keeps_its_name_beside_its_buttons_in_any_language() {
    let mut app = crate::shell::test_app::with_real_letters();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::ui::reach::init(cx);
        crate::commands::bind(cx);
    });
    let (_, cx) = app.add_window_view(|window, cx| {
        let v = cx.new(|_| Viewport::new());
        let printing = install(&v, window, cx).downcast::<Printing>().unwrap();
        printing.update(cx, |p, _| {
            let mut used = client::seed().remove(0);
            used.name = "Workshop U1".into();
            let mut other = used.clone();
            other.id = "u2".into();
            other.name = "Printer in the office upstairs".into();
            p.dir = None;
            p.active = used.id.clone();
            p.printers = vec![used, other];
            p.dialog = Some(Dialog::List);
        });
        gpui_kit::base::Root::new(cx.new(|_| Bench(printing)), window, cx)
    });
    for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::speak(lang);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let mut at = |name| cx.debug_bounds(name).expect(name);
        let (used, other, edge) = (at("printer-name-0"), at("printer-name-1"), at("printers-done").right());
        assert!(other.size.width >= px(300.), "{lang}: {other:?}");
        assert_eq!(used.size.height, other.size.height, "{lang}: the line under the name wraps in one of them");
        let mut from = other.left();
        for (button, icon) in
            [("printer-use-1", "icon-check"), ("printer-edit-1", "icon-pen"), ("printer-remove-1", "icon-trash")]
        {
            let (b, i) = (at(button), at(icon));
            assert!(b.left() >= from && b.right() <= edge, "{lang} {button}: {b:?}");
            assert_eq!(b.intersect(&i), i, "{lang} {button} holds its icon");
            from = b.right();
        }
    }
}
