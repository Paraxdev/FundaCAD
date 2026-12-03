use glam::DVec2;

use super::heads::{heads, Heads, Row};
use super::point_entry::Problem;
use super::snap::Snap;
use super::Tool;
use crate::prefs::units::Unit;

const AT: DVec2 = DVec2::new(13.25, -4.75);

fn editor(tool: Tool) -> super::Editor {
    let mut d = serde_json::json!({"features": []}).as_object().cloned().unwrap();
    super::add_sketch(&mut d, serde_json::json!("XY")).unwrap();
    let mut e = super::Editor::open(&d, "sketch1").unwrap();
    e.set_tool(tool);
    e.cursor = Some(Snap::free(AT));
    e
}

fn row(label: &str, unit: &'static str, text: &str, active: bool) -> Row {
    Row { label: label.into(), icon: None, unit, text: text.into(), active, held: true }
}

fn point_box(x: Row, y: Row, problem: Option<String>) -> Option<Heads> {
    Some(Heads { id: "sketch:point".into(), at: AT, rows: vec![x, y], problem })
}

fn keys(e: &mut super::Editor, typed: &str) {
    for c in typed.chars() {
        let (k, ch) = match c {
            '\t' => ("tab".to_string(), None),
            '\n' => ("enter".to_string(), None),
            c => (c.to_string(), Some(c.to_string())),
        };
        e.point_key(&k, ch.as_deref(), (1., 1.), '.');
    }
}

#[test]
fn the_point_box_shows_x_active_with_the_caret_and_y_beside_it() {
    let mut e = editor(Tool::Line);
    e.open_point(Unit::Mm, '.');
    let want = point_box(row("X", "mm", "13.25|", true), row("Y", "mm", "-4.75", false), None);
    assert_eq!(heads(&e, Unit::Mm), want);
}

#[test]
fn tab_moves_the_caret_and_the_outline_to_y() {
    let mut e = editor(Tool::Rectangle);
    e.open_point(Unit::Mm, '.');
    keys(&mut e, "\t");
    let want = point_box(row("X", "mm", "13.25", false), row("Y", "mm", "-4.75|", true), None);
    assert_eq!(heads(&e, Unit::Mm), want);
}

#[test]
fn in_inches_the_box_shows_inch_numbers_and_the_inch_unit() {
    let mut e = editor(Tool::Circle);
    e.open_point(Unit::In, '.');
    let want = point_box(row("X", "in", "0.522|", true), row("Y", "in", "-0.187", false), None);
    assert_eq!(heads(&e, Unit::In), want);
}

#[test]
fn a_refused_entry_hangs_its_reason_and_keeps_the_refused_field_active() {
    let mut e = editor(Tool::Line);
    e.open_point(Unit::Mm, '.');
    keys(&mut e, "\t7.5\tabc\n");
    let why = Some(Problem::NotNumber("abc".into()).text());
    let want = point_box(row("X", "mm", "abc|", true), row("Y", "mm", "7.5", false), why);
    assert_eq!(heads(&e, Unit::Mm), want);
    assert!(e.clicks.is_empty());
}

#[test]
fn a_placed_point_closes_the_box_and_no_box_shows_nothing() {
    let mut e = editor(Tool::Line);
    assert_eq!(heads(&e, Unit::Mm), None);
    e.open_point(Unit::Mm, '.');
    keys(&mut e, "21.5\t-8.25\n");
    assert_eq!(e.clicks.iter().map(|c| c.p).collect::<Vec<_>>(), vec![DVec2::new(21.5, -8.25)]);
    assert_eq!(e.point_box, None);
    assert_eq!(heads(&e, Unit::Mm).filter(|h| h.id == "sketch:point"), None);
}

#[test]
fn a_second_sketch_opened_after_the_first_shows_no_leftover_box() {
    let mut first = editor(Tool::Line);
    first.open_point(Unit::Mm, '.');
    keys(&mut first, "4");
    assert!(heads(&first, Unit::Mm).is_some());
    let second = editor(Tool::Line);
    assert_eq!(heads(&second, Unit::Mm), None);
}
