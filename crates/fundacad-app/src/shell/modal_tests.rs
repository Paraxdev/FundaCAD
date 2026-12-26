use gpui::prelude::*;
use gpui::{div, px, Context, Entity, FocusHandle, IntoElement, Render, TestAppContext, VisualTestContext, Window};
use gpui_kit::component::input::InputState;

use super::{modal, Tone};
use crate::theme::ActiveTheme as _;
use crate::ui::field::Field;
use crate::ui::reach::focused_is;
use crate::ui::{Choice, Select};

/// A form of two fields and a list, with a Tab stop behind it.
struct Form {
    focus: FocusHandle,
    behind: FocusHandle,
    fields: [Entity<InputState>; 2],
    closed: bool,
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let [a, b] = self.fields.clone();
        let list = Select::new("m-list", vec![Choice::new("x", "X"), Choice::new("y", "Y")], "x");
        let body = div().child(Field::new("m-a").input(a)).child(list).child(Field::new("m-b").input(b));
        let me = cx.weak_entity();
        let close = move |_: &mut Window, cx: &mut gpui::App| me.update(cx, |f, _| f.closed = true).unwrap();
        div().size_full().child(div().size(px(9.)).track_focus(&self.behind)).child(modal(
            &t,
            &self.focus,
            "Form",
            body,
            vec![],
            close,
        ))
    }
}

fn key(cx: &mut VisualTestContext, name: &'static str) {
    cx.simulate_keystrokes(name);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[test]
fn tab_goes_round_inside_a_form_and_escape_closes_it() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::ui::reach::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
    });
    let mut made = None;
    // The app's own window root, which binds Tab.
    let (_, cx) = app.add_window_view(|window, cx| {
        let fields = [0, 1].map(|_| cx.new(|cx| InputState::new(window, cx)));
        let (focus, behind) = (cx.focus_handle(), cx.focus_handle().tab_stop(true));
        let form = cx.new(|_| Form { focus, behind, fields, closed: false });
        made = Some(form.clone());
        gpui_kit::base::Root::new(form, window, cx)
    });
    let form = made.unwrap();
    cx.update(|window, cx| {
        window.activate_window();
        let focus = form.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    cx.run_until_parked();
    for (k, reached) in [
        ("tab", "m-a"),
        ("tab", "m-list"),
        ("tab", "m-b"),
        ("tab", "m-a"),
        ("shift-tab", "m-b"),
        ("shift-tab", "m-list"),
        ("shift-tab", "m-a"),
        ("shift-tab", "m-b"),
    ] {
        key(cx, k);
        assert!(focused_is(cx, reached), "{k} to {reached}");
        assert!(!cx.read(|cx| form.read(cx).closed));
    }
    key(cx, "escape");
    assert!(cx.read(|cx| form.read(cx).closed));
}

#[test]
fn a_footer_button_of_every_tone_changes_under_the_pointer_and_stays_readable() {
    use crate::theme::{palette, OsAppearance, Settings, ThemeState};
    let mut bad = vec![];
    for sh in palette::SHIPPED {
        let t =
            ThemeState::build(&Settings { choice: sh.id.into(), ..Default::default() }, OsAppearance::default(), &[]);
        let card = t.float_bg_solid.over(t.bg);
        for (name, tone) in [("plain", Tone::Plain), ("primary", Tone::Primary), ("danger", Tone::Danger)] {
            let (rest, hover, ink) = super::tones(&t, tone);
            let (rest, hover) = (rest.over(card), hover.over(card));
            let step = rest.contrast(hover);
            let (before, after) = (ink.contrast(rest), ink.contrast(hover));
            if name == "danger"
                && (hover.contrast(card) <= rest.contrast(card) || step < 1.05 || after < before.min(4.5) * 0.85)
            {
                bad.push(format!("{} {name}: step {step:.2}, ink {before:.2} then {after:.2}", sh.id));
            } else if rest == hover {
                bad.push(format!("{} {name}: no step", sh.id));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
