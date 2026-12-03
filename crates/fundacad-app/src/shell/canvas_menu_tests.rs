use super::{repeat_row, tidy};
use crate::overlay::{MenuItem, MenuRow};

fn item(label: &str) -> MenuRow {
    MenuRow::Item(MenuItem::call(label.to_string(), |_, _| {}))
}

fn shape(rows: &[MenuRow]) -> String {
    rows.iter()
        .map(|r| match r {
            MenuRow::Item(i) => i.label.to_string(),
            MenuRow::Separator => "-".into(),
            MenuRow::Submenu { label, .. } => format!("{label}>"),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn separators_left_by_empty_sections_go() {
    let rows =
        vec![MenuRow::Separator, item("a"), MenuRow::Separator, MenuRow::Separator, item("b"), MenuRow::Separator];
    assert_eq!(shape(&tidy(rows)), "a - b");
}

#[test]
fn a_menu_of_separators_is_empty() {
    assert!(tidy(vec![MenuRow::Separator, MenuRow::Separator]).is_empty());
}

#[test]
fn a_flag_reads_on_only_when_every_body_has_it() {
    use crate::viewport::lights::{set_flag, Flag};
    let mut d = fundacad_client::Doc::default();
    set_flag(&mut d, &["a".to_string()], Flag::CastShadow, false);
    let both = ["a".to_string(), "b".to_string()];
    assert!(!super::flag_on(Some(&d), &both, Flag::CastShadow));
    assert!(super::flag_on(Some(&d), &both[1..], Flag::CastShadow));
    assert!(!super::flag_on(Some(&d), &both, Flag::Holdout));
}

#[test]
fn repeat_names_the_last_command_and_is_greyed_before_any() {
    use crate::commands::{register, run, Group};
    let mut app = gpui::TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let row = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| match repeat_row(cx) {
            MenuRow::Item(i) => (i.label.to_string(), i.disabled),
            _ => panic!("repeat is an item"),
        })
    };
    assert_eq!(row(cx), ("Repeat last command".to_string(), true));
    cx.update(|_, cx| register(cx, "shell", "Shell", Group::Tools, |_, _| {}));
    cx.update(|window, cx| run("shell", window, cx));
    assert_eq!(row(cx), ("Repeat Shell".to_string(), false));
}
