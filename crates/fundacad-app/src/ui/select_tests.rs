use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn select_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = look(&t, false, Status::REST);
    assert_eq!((rest.bg, rest.edge, rest.text, rest.radius), (t.field_bg, t.field_edge, FS_11, R_LG));
    let hover = look(&t, false, Status::HOVER);
    assert_eq!((hover.bg, hover.weight), (t.raised, W_500));
    assert_eq!(look(&t, false, Status::FOCUS).edge, t.accent);
    assert_eq!(look(&t, false, Status::ON).edge, t.accent);
    assert_eq!(look(&t, false, Status::DISABLED).opacity, DISABLED_SELECT);
    let pref = look(&t, true, Status::REST);
    assert_eq!((pref.h, pref.min_w, pref.text), (Some(PREF_CONTROL), Some(PREF_MIN_W), FS_13));
}

#[test]
fn a_focused_select_draws_the_focus_ring() {
    let t = theme(NOIR_ID);
    let ring = focus_outline(&t);
    assert!(!look(&t, false, Status::REST).shadow.ends_with(&ring));
    assert!(look(&t, false, Status::FOCUS).shadow.ends_with(&ring));
}

#[test]
fn the_arrows_home_and_end_skip_disabled_rows_and_stop_at_the_ends() {
    let d = [true, false, false, true, false, true];
    assert_eq!(roving("home", Some(4), &d), Some(1));
    assert_eq!(roving("end", None, &d), Some(4));
    assert_eq!(roving("down", Some(2), &d), Some(4));
    assert_eq!(roving("down", Some(4), &d), Some(4));
    assert_eq!(roving("up", Some(1), &d), Some(1));
    assert_eq!(roving("up", Some(4), &d), Some(2));
    assert_eq!(roving("down", None, &d), Some(1));
    assert_eq!(roving("up", None, &d), Some(4));
    assert_eq!(roving("left", Some(2), &d), None);
    assert_eq!(roving("down", Some(0), &[true, true]), None);
}

#[test]
fn the_list_opens_on_the_selected_row_or_the_first_enabled_one() {
    let d = [true, false, false];
    assert_eq!(roving_stop(Some(2), &d), Some(2));
    assert_eq!(roving_stop(Some(0), &d), Some(1));
    assert_eq!(roving_stop(None, &d), Some(1));
}

#[test]
fn type_ahead_cycles_a_repeated_letter_and_keeps_a_fitting_word() {
    let rows: Vec<(SharedString, bool)> =
        [("Normal", false), ("Performance", false), ("Potato", false), ("Pixel", true)]
            .map(|(l, d)| (l.into(), d))
            .to_vec();
    assert_eq!(type_ahead("p", Some(0), &rows), Some(1));
    assert_eq!(type_ahead("pp", Some(1), &rows), Some(2));
    assert_eq!(type_ahead("ppp", Some(2), &rows), Some(1));
    assert_eq!(type_ahead("po", Some(1), &rows), Some(2));
    assert_eq!(type_ahead("pe", Some(1), &rows), Some(1));
    assert_eq!(type_ahead("pi", Some(0), &rows), None);
    assert_eq!(type_ahead("n", None, &rows), Some(0));
}

#[derive(Clone, Copy)]
enum Place {
    Loose,
    Section,
    Dialog,
}

struct Page {
    /// The dialog's focus, or the view's when the list is outside one.
    root: FocusHandle,
    place: Place,
    value: SharedString,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let me = cx.entity();
        let options = ["a", "b", "c"].map(|v| Choice::new(v, v)).to_vec();
        let select = Select::new("page-select", options, self.value.clone())
            .on_change(move |v, _, cx| me.update(cx, |p, _| p.value = v.clone()));
        let page = div().size_full().track_focus(&self.root).p(px(17.)).child(div().w(px(150.)).child(select));
        match self.place {
            Place::Loose => page.into_any_element(),
            Place::Section => reach::section(page).into_any_element(),
            Place::Dialog => reach::dialog(&self.root, page).into_any_element(),
        }
    }
}

fn press(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_click(at, Modifiers::none());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[derive(Debug, PartialEq)]
enum Keys {
    Nobody,
    Before,
    Select,
}

/// Opens the list with the pointer, over a page that has the keys when `held`, closes it by `close`, and says what is
/// picked, whether the list is open and who has the keys.
fn after(place: Place, held: bool, close: impl FnOnce(&mut VisualTestContext)) -> (String, bool, Keys) {
    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let (page, cx) = app.add_window_view(|_, cx| Page { root: cx.focus_handle(), place, value: "a".into() });
    cx.run_until_parked();
    let root = cx.read(|cx| page.read(cx).root.clone());
    if held {
        cx.update(|window, cx| window.focus(&root, cx));
    }
    let at = cx.debug_bounds("page-select").expect("drawn").center();
    press(at, cx);
    assert!(cx.update(|_, cx| is_open(cx)), "a press opens it");
    assert!(cx.update(|window, cx| window.focused(cx).is_some_and(|f| f != root)), "the open list has the keys");
    close(cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let picked = cx.read(|cx| page.read(cx).value.to_string());
    let open = cx.update(|_, cx| is_open(cx));
    let keys = match cx.update(|window, cx| window.focused(cx)) {
        None => Keys::Nobody,
        Some(f) if f == root => Keys::Before,
        Some(_) => Keys::Select,
    };
    (picked, open, keys)
}

fn row(i: usize) -> &'static str {
    child_id(&child_id(&"page-select".into(), 1), i).to_string().leak()
}

#[test]
fn a_list_opened_with_the_pointer_hands_the_keys_back_outside_a_dialog() {
    type Close = fn(&mut VisualTestContext);
    let ways: [(&str, Close, &str); 5] = [
        ("a row", |cx| press(cx.debug_bounds(row(2)).expect("the row is drawn").center(), cx), "c"),
        ("elsewhere", |cx| press(point(px(600.), px(500.)), cx), "a"),
        ("the trigger", |cx| press(cx.debug_bounds("page-select").unwrap().center(), cx), "a"),
        ("enter", |cx| cx.simulate_keystrokes("down enter"), "b"),
        ("escape", |cx| cx.simulate_keystrokes("down escape"), "a"),
    ];
    for (way, close, picked) in ways {
        let cases = [
            (Place::Loose, false, Keys::Nobody),
            (Place::Loose, true, Keys::Before),
            (Place::Section, false, Keys::Nobody),
            (Place::Section, true, Keys::Nobody),
            (Place::Dialog, true, Keys::Select),
        ];
        for (i, (place, held, keys)) in cases.into_iter().enumerate() {
            assert_eq!(after(place, held, close), (picked.to_string(), false, keys), "{way}, case {i}");
        }
    }
}

#[test]
fn a_list_opened_by_key_and_closed_with_the_pointer_keeps_the_keys_outside_a_section() {
    for (place, focused) in [(Place::Loose, true), (Place::Section, false), (Place::Dialog, true)] {
        for (row_at, picked) in [(true, "c"), (false, "a")] {
            let mut app = TestAppContext::single();
            app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
            let (page, cx) = app.add_window_view(|_, cx| Page { root: cx.focus_handle(), place, value: "a".into() });
            cx.run_until_parked();
            cx.update(|window, cx| window.focus_next(cx));
            cx.simulate_keystrokes("down");
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            assert!(cx.update(|_, cx| is_open(cx)));
            let at = if row_at { cx.debug_bounds(row(2)).unwrap().center() } else { point(px(600.), px(500.)) };
            press(at, cx);
            assert!(!cx.update(|_, cx| is_open(cx)));
            assert_eq!(cx.read(|cx| page.read(cx).value.to_string()), picked);
            assert_eq!(cx.update(|window, cx| window.focused(cx).is_some()), focused);
        }
    }
}

#[gpui::test]
fn comfortable_text_keeps_the_chosen_label_on_one_line_and_shows_it_whole_on_hover(app: &mut TestAppContext) {
    const LABEL: &str = "Use the direction of the longest straight edge of the selected mounting plate";
    struct Narrow;
    impl Render for Narrow {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let options =
                vec![Choice::new("short", "Short"), Choice::new("long", LABEL), Choice::new("split", "Top\r\nView")];
            div()
                .w(px(150.))
                .child(Select::new("first", options.clone(), "short"))
                .child(Select::new("second", options.clone(), "long"))
                .child(Select::new("third", options, "split"))
        }
    }
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::settings::set(cx, crate::prefs::comfort::KEY, &true);
        crate::prefs::comfort::apply(cx);
    });
    let (_, cx) = app.add_window_view(|_, _| Narrow);
    cx.run_until_parked();
    let long = cx.debug_bounds("second").unwrap();
    assert_eq!(long.size, cx.debug_bounds("first").unwrap().size);
    assert_eq!(long.size, cx.debug_bounds("third").unwrap().size);
    cx.simulate_mouse_move(long.center(), None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let tip = cx.debug_bounds("tooltip-box").expect("hover shows the choice");
    assert!(tip.size.width > long.size.width && tip.size.height > long.size.height, "{tip:?}");
    let button = trigger(&Ctl::new("second"), LABEL.into(), false);
    let mut node = accesskit::Node::new(button.a11y_role().unwrap());
    button.write_a11y_info(&mut node);
    assert_eq!((node.role(), node.label()), (Role::ComboBox, Some(LABEL)));
}
