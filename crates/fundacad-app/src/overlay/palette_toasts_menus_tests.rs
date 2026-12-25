use super::confirm::{first_active, Choice};
use super::menu::{step, MenuItem, MenuRow};
use super::palette::{leads, rank, row_paints, Hit, SCRIM};
use super::score::score;
use super::toast::{Kind, Stack, Toast, MAX, NOTICE_TIME_KEY};

#[test]
fn score_prefers_a_start_and_a_run() {
    assert_eq!(score("", "fit view"), 1.);
    assert_eq!(score("x", "fit view"), 0.);
    assert_eq!(score("vf", "fit view"), 0.);
    // f at 0: 2 + 3, i next: 3, t next: 4, then the short label bonus 2 * 0.1.
    assert!((score("fit", "fit view") - 12.2).abs() < 1e-5);
    assert!(score("fv", "fit view") < score("fi", "fit view"));
    assert!(score("view", "fit view") < score("view", "view"));
}

fn hit(id: &'static str, label: &str) -> Hit {
    Hit { id, label: label.to_string().into(), english: label.to_string().into(), group: "View".into() }
}

#[test]
fn rank_keeps_matches_best_first_and_caps_at_forty() {
    let rows = vec![hit("top", "Top View"), hit("fit", "Fit View"), hit("save", "Save"), hit("front", "Front View")];
    let ids = |hits: Vec<Hit>| hits.into_iter().map(|h| h.id).collect::<Vec<_>>();
    assert_eq!(ids(rank(rows.clone(), "")), vec!["top", "fit", "save", "front"]);
    assert_eq!(ids(rank(rows.clone(), "FI")), vec!["fit", "front"]);
    assert_eq!(ids(rank(rows.clone(), "zz")), Vec::<&str>::new());
    assert_eq!(ids(rank(rows, "view")), vec!["top", "fit", "front"]);
    let many: Vec<Hit> = (0..50).map(|_| hit("x", "Same")).collect();
    assert_eq!(rank(many, "s").len(), 40);
}

#[test]
fn toasts_stop_at_three_and_push_out_one_without_a_button() {
    let mut s = Stack::default();
    assert_eq!(s.push(Toast::info("a")), (1, 0));
    s.push(Toast::warning("b").with_action("undo", "Undo", |_, _| {}));
    s.push(Toast::error("c"));
    assert_eq!(s.items.len(), MAX);
    assert_eq!(s.push(Toast::info("d")), (4, 0));
    let shown: Vec<_> = s.items.iter().map(|i| (i.id, i.toast.message.to_string(), i.toast.kind)).collect();
    assert_eq!(shown, vec![(2, "b".into(), Kind::Warning), (3, "c".into(), Kind::Error), (4, "d".into(), Kind::Info)]);
}

#[test]
fn toasts_all_with_buttons_lose_the_oldest() {
    let mut s = Stack::default();
    for m in ["a", "b", "c", "d"] {
        s.push(Toast::info(m).with_action("undo", "Undo", |_, _| {}));
    }
    let ids: Vec<_> = s.items.iter().map(|i| i.id).collect();
    assert_eq!(ids, vec![2, 3, 4]);
}

#[test]
fn the_same_toast_again_starts_its_time_again() {
    let mut s = Stack::default();
    let first = s.push(Toast::info("saved"));
    let again = s.push(Toast::info("saved"));
    assert_eq!((first, again, s.items.len()), ((1, 0), (1, 1), 1));
    assert!(!s.expire(1, 0, None));
    assert!(s.expire(1, 1, None));
    assert!(s.items.is_empty());
    assert!(!s.dismiss(1));
}

#[test]
fn toast_hold_times_follow_kind_and_button() {
    let ms = |t: Toast| t.hold().unwrap().as_millis();
    assert_eq!(ms(Toast::info("a")), 5000);
    assert_eq!(ms(Toast::warning("a")), 8000);
    assert_eq!(ms(Toast::info("a").with_action("undo", "Undo", |_, _| {})), 15000);
    assert_eq!(ms(Toast::warning("a").with_action("undo", "Undo", |_, _| {})), 15000);
}

#[test]
fn the_notice_time_stretches_every_hold_or_drops_it() {
    use std::time::Duration;
    let toasts = || {
        [
            Toast::info("a"),
            Toast::warning("a").with_action("undo", "Undo", |_, _| {}),
            Toast::info("a").lasting(Duration::from_secs(12)),
            Toast::warning("a").lasting(Duration::from_secs(2)),
        ]
    };
    let holds = || toasts().map(|t| t.hold().map(|d| d.as_secs()));
    assert_eq!(holds(), [Some(5), Some(15), Some(12), Some(8)]);
    for (stored, want) in [
        ("longer", [Some(15), Some(45), Some(36), Some(24)]),
        ("until-dismissed", [None; 4]),
        ("normal", [Some(5), Some(15), Some(12), Some(8)]),
        ("forever", [Some(5), Some(15), Some(12), Some(8)]),
    ] {
        crate::settings::write(NOTICE_TIME_KEY, &stored);
        assert_eq!(holds(), want, "{stored}");
    }
    crate::settings::write(NOTICE_TIME_KEY, &3);
    assert_eq!(holds(), [Some(5), Some(15), Some(12), Some(8)]);
}

fn hold_ms(arms: Vec<(u64, u64, std::time::Duration)>) -> Vec<(u64, u64, u128)> {
    arms.into_iter().map(|(id, g, d)| (id, g, d.as_millis())).collect()
}

#[test]
fn a_hovered_toast_pauses_the_stack_and_leaving_rearms_each_with_its_whole_hold() {
    let mut s = Stack::default();
    s.push(Toast::info("saved"));
    s.push(Toast::warning("slow").with_action("undo", "Undo", |_, _| {}));
    s.push(Toast::warning("check"));
    assert!(hold_ms(s.hover(2, true)).is_empty());
    assert!(!s.expire(1, 0, None));
    assert!(!s.expire(3, 0, None));
    assert_eq!(s.items.len(), 3);
    // Leaving another card than the hovered one keeps the pause.
    assert!(hold_ms(s.hover(3, false)).is_empty());
    assert!(!s.expire(1, 0, None));
    assert_eq!(hold_ms(s.hover(2, false)), vec![(1, 1, 5000), (2, 1, 15000), (3, 1, 8000)]);
    assert!(!s.expire(1, 0, None));
    assert!(s.expire(1, 1, None));
    assert_eq!(s.items.iter().map(|i| i.id).collect::<Vec<_>>(), vec![2, 3]);
    assert!(hold_ms(s.hover(2, false)).is_empty());
}

#[test]
fn a_hovered_toast_that_goes_resumes_the_rest() {
    let mut s = Stack::default();
    s.push(Toast::info("one"));
    s.push(Toast::info("two"));
    s.hover(1, true);
    assert!(s.dismiss(1));
    assert_eq!(hold_ms(s.resume_due()), vec![(2, 1, 5000)]);
    assert!(hold_ms(s.resume_due()).is_empty());
    assert!(s.expire(2, 1, None));

    let mut s = Stack::default();
    for m in ["a", "b", "c"] {
        s.push(Toast::info(m));
    }
    s.hover(1, true);
    s.push(Toast::info("d"));
    assert_eq!(hold_ms(s.resume_due()), vec![(2, 1, 5000), (3, 1, 5000), (4, 1, 5000)]);
}

fn row(label: &str, disabled: bool) -> MenuRow {
    MenuRow::Item(MenuItem::call(label.to_string(), |_, _| {}).disabled(disabled))
}

#[test]
fn menu_keys_skip_separators_and_greyed_rows_and_wrap() {
    let rows = vec![row("New", false), MenuRow::Separator, row("Save", true), row("Export", false)];
    assert_eq!(step(&rows, None, 1), Some(0));
    assert_eq!(step(&rows, None, -1), Some(3));
    assert_eq!(step(&rows, Some(0), 1), Some(3));
    assert_eq!(step(&rows, Some(3), 1), Some(0));
    assert_eq!(step(&rows, Some(0), -1), Some(3));
    assert_eq!(step(&[], None, 1), None);
    assert_eq!(step(&[MenuRow::Separator, row("Save", true)], None, 1), None);
}

#[test]
fn enter_answers_the_primary_choice_else_the_last() {
    assert_eq!(first_active(&[Choice::primary("Save"), Choice::danger("Don't save"), Choice::plain("Cancel")]), 0);
    assert_eq!(first_active(&[Choice::danger("Discard"), Choice::plain("Cancel")]), 1);
    assert_eq!(first_active(&[]), 0);
}

#[test]
fn a_toast_pushed_out_by_the_limit_fades_instead_of_vanishing() {
    let mut s = Stack::default();
    let now = std::time::Instant::now();
    for m in ["a", "b", "c"] {
        s.push_at(Toast::info(m), Some(now));
    }
    assert!(s.leaving().is_empty());
    s.push_at(Toast::info("d"), Some(now));
    assert_eq!(s.leaving(), vec![1]);
    assert_eq!(s.items.len(), MAX);
}

#[test]
fn a_lit_row_goes_dark_when_the_pointer_leaves_the_menu_and_a_lit_menu_can_be_closed_from_outside() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{point, px, TestAppContext};

    let mut app = TestAppContext::single();
    let (cx, overlay) = super::test_window(&mut app);
    let told: Rc<RefCell<Vec<Option<usize>>>> = Rc::default();
    cx.update(|window, cx| {
        let t = told.clone();
        let on_active = Rc::new(move |row, _: &mut gpui::App| t.borrow_mut().push(row));
        super::open_menu_lit(window, cx, point(px(0.), px(0.)), vec![row("a", false), row("b", false)], on_active);
        overlay.update(cx, |o, cx| {
            o.menu_key("down", window, cx);
            o.pointer_left(cx);
            o.pointer_left(cx);
        });
        assert_eq!(*told.borrow(), vec![Some(0), None], "told once when it goes dark");
        super::close_menu_lit(window, cx);
        assert!(overlay.read(cx).menu.is_none());
        super::open_menu(window, cx, point(px(0.), px(0.)), vec![row("a", false)]);
        super::close_menu_lit(window, cx);
        assert!(overlay.read(cx).menu.is_some(), "a plain menu is left alone");
    });
}

#[test]
fn a_flyout_outlasts_a_sibling_hover_until_nothing_hovers_or_opens_in_between() {
    use super::menu::{At, OpenMenu};
    use gpui::{point, px};

    let mut m =
        OpenMenu::new(vec![row("a", false), row("b", false), row("c", false)], At::Point(point(px(0.), px(0.))));
    assert!(m.sibling_hover(1).is_none(), "no flyout, nothing to hold");
    m.active = Some(0);
    m.sub = Some((0, None));
    let held = m.sibling_hover(1).expect("a sibling row schedules the close");
    assert_eq!((m.active, m.sub), (Some(1), Some((0, None))), "lit now, the flyout stays");
    assert!(m.sibling_hover(1).is_none(), "moving within the row does not restart the wait");
    assert!(m.close_held(held));
    assert_eq!(m.sub, None);

    m.sub = Some((0, None));
    let held = m.sibling_hover(2).unwrap();
    m.close_gen += 1;
    assert!(!m.close_held(held), "a hover in between cancels it");

    m.pointer_in = true;
    let held = m.sibling_hover(1).unwrap();
    assert!(m.close_held(held));
    assert_eq!(m.active, Some(1), "the pointer still on the menu keeps its row lit");

    m.pointer_in = false;
    m.sub = Some((0, None));
    let held = m.sibling_hover(2).unwrap();
    assert!(m.close_held(held));
    assert_eq!((m.active, m.sub), (None, None), "the pointer gone, the row goes dark with the flyout");

    m.sub = Some((0, None));
    let held = m.sibling_hover(1).unwrap();
    let other = OpenMenu::new(vec![row("a", false)], At::Point(point(px(0.), px(0.))));
    assert_ne!(other.close_gen, held.0, "a new menu never shares a pending close's generation");
    assert_eq!(m.sub, Some((0, None)));
}

#[test]
fn the_palette_lists_tools_before_menu_commands() {
    use crate::commands::Group;
    assert!(leads(Group::Tools) && leads(Group::Sketch));
    assert!(![Group::File, Group::Edit, Group::View, Group::Go, Group::Help].into_iter().any(leads));
}

#[test]
fn the_palette_scrim_dims_by_045_and_fades_in_with_the_card() {
    use crate::theme::Rgb;
    assert_eq!(SCRIM, Rgb { r: 0., g: 0., b: 0., a: 0.45 });
    assert_eq!(SCRIM.fade(0.), Rgb::TRANSPARENT);
    let half = SCRIM.fade(0.37);
    assert!((half.a - 0.45 * 0.37).abs() < 1e-5 && half.r == 0. && half.g == 0. && half.b == 0., "{half:?}");
}

#[test]
fn palette_rows_wash_under_the_pointer_and_tint_while_active_in_both_themes() {
    use crate::theme::{OsAppearance, Rgb, Settings, ThemeState};
    for dark in [true, false] {
        let t = ThemeState::build(&Settings::default(), OsAppearance { dark, contrast: false }, &[]);
        let [rest, hover, lit] = row_paints(&t);
        let clear = Rgb::TRANSPARENT;
        assert_eq!([rest.bg, rest.fg, rest.edge], [clear, t.text, clear]);
        assert_eq!([hover.bg, hover.fg, hover.edge], [t.hover_wash, t.text, clear]);
        assert_eq!([lit.bg, lit.fg, lit.edge], [t.accent_wash, t.accent_hot, clear]);
        assert_ne!(hover.bg, clear, "dark {dark}: a hover with no wash shows nothing");
        assert_ne!(hover.bg, lit.bg, "dark {dark}");
    }
}

#[test]
fn the_english_name_finds_a_translated_command() {
    use crate::i18n::{Catalog, Label};
    let german = Catalog::new("de", None).text("tool.extrude", &[]);
    let english = Label::Command("tool.extrude").english();
    assert_eq!(english.as_ref(), "Extrude");
    assert_ne!(german, "Extrude");
    let rows = vec![
        Hit { id: "extrude", label: german.clone().into(), english, group: "Tools".into() },
        hit("save", "Speichern"),
    ];
    let ids = |q: &str| rank(rows.clone(), q).into_iter().map(|h| h.id).collect::<Vec<_>>();
    assert_eq!(ids("extrude"), ["extrude"]);
    assert_eq!(ids(&german), ["extrude"]);
    assert_eq!(ids("zz"), Vec::<&str>::new());
}

#[test]
fn the_last_message_says_so_when_there_was_none() {
    let mut app = gpui::TestAppContext::single();
    app.update(crate::i18n::init);
    let (cx, _overlay) = super::test_window(&mut app);
    cx.update(|_, cx| {
        super::show_last(cx);
        super::show_last(cx);
    });
    assert_eq!(cx.read(super::toasts), ["No messages yet"]);
}
