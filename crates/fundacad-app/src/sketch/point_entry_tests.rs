use glam::DVec2;

use super::point_entry::{opener, opens, read_point, Field, PointBox, Problem, Read, Step, Typing};
use super::Tool;

const MM: (f64, f64) = (1., 1.);
const INCH: (f64, f64) = (25.4, 25.4);
const FROM: DVec2 = DVec2::new(11., -4.);

fn typed(x: &str, y: Option<&str>) -> (String, String, bool, bool, DVec2) {
    (x.into(), y.unwrap_or("2.5").into(), true, y.is_some(), DVec2::new(99., 2.5))
}

fn y_only(x: &str, y: &str) -> (String, String, bool, bool, DVec2) {
    (x.into(), y.into(), false, true, DVec2::new(x.parse().unwrap(), -99.))
}

fn run(t: (String, String, bool, bool, DVec2), units: (f64, f64), from: DVec2, mark: char) -> Read {
    let (x, y, x_typed, y_typed, at) = t;
    read_point(&Typing { x: &x, y: &y, x_typed, y_typed, at }, units, from, mark)
}

fn pt(x: &str, y: Option<&str>) -> Read {
    run(typed(x, y), MM, FROM, '.')
}

fn ok(x: f64, y: f64) -> Read {
    Ok(DVec2::new(x, y))
}

fn field(r: Read) -> Option<Field> {
    r.err().map(|e| e.0)
}

#[test]
fn a_refused_entry_names_the_text_and_its_field() {
    assert_eq!(pt("abc", Some("4")), Err((Field::X, Problem::NotNumber("abc".into()))));
    assert_eq!(pt("4", Some("abc")), Err((Field::Y, Problem::NotNumber("abc".into()))));
    assert_eq!(pt("@abc", None), Err((Field::X, Problem::NotNumber("abc".into()))));
    assert_eq!(run(y_only("1", "@abc"), MM, FROM, '.'), Err((Field::Y, Problem::NotNumber("abc".into()))));
    assert_eq!(pt("1,000", Some("4")), Err((Field::X, Problem::Ambiguous("1,000".into()))));
    assert_eq!(pt("", Some("4")), Err((Field::X, Problem::Empty)));
    assert_eq!(pt("4", Some("")), Err((Field::Y, Problem::Empty)));
}

#[test]
fn absolute_x_and_y_read_off_the_origin() {
    assert_eq!(pt("13.5", Some("-7.25")), ok(13.5, -7.25));
    assert_eq!(run(typed("2", Some("-1.5")), INCH, FROM, '.'), ok(50.8, -38.1));
    assert_eq!(pt("\u{2212}5", Some("\u{2212}3.5")), ok(-5., -3.5));
    assert_eq!(pt("5mm", Some("1 in")), ok(5., 25.4));
}

#[test]
fn a_field_left_alone_takes_the_cursor_not_its_rounded_text() {
    let seeded = |x: &str, y: &str, at: DVec2| (x.to_string(), y.to_string(), false, false, at);
    assert_eq!(run(seeded("60.12", "10.57", DVec2::new(60.1234, 10.5678)), MM, FROM, '.'), ok(60.1234, 10.5678));
    assert_eq!(run(seeded("abc", "", DVec2::new(3.5, -9.)), MM, FROM, '.'), ok(3.5, -9.));
    assert_eq!(pt("20", None), ok(20., 2.5));
    assert_eq!(run(y_only("6.12", "10"), MM, FROM, '.'), ok(6.12, 10.));
}

#[test]
fn a_lone_comma_is_a_decimal_with_y_typed_and_a_pair_without() {
    assert_eq!(pt("20,5", Some("10")), ok(20.5, 10.));
    assert_eq!(pt("20,10", None), ok(20., 10.));
    assert_eq!(pt("20;10", None), ok(20., 10.));
    assert_eq!(pt("1,5;2,25", None), ok(1.5, 2.25));
}

#[test]
fn three_digits_after_the_comma_are_refused_on_both_sides_of_the_y_guard() {
    assert_eq!(field(pt("20,000", None)), Some(Field::X));
    assert_eq!(field(pt("20,000", Some("7"))), Some(Field::X));
    assert_eq!(pt("20,00", None), ok(20., 0.));
}

#[test]
fn two_commas_without_a_semicolon_ask_for_one() {
    assert_eq!(pt("1,5,2,5", None), Err((Field::X, Problem::Semicolon)));
    assert_eq!(pt("@1,5,2,5", None), Err((Field::X, Problem::Semicolon)));
    assert_eq!(pt("1;2;3", None), Err((Field::X, Problem::TwoAtMost)));
}

#[test]
fn at_adds_to_the_last_placed_point() {
    assert_eq!(pt("@5,3", None), ok(16., -1.));
    assert_eq!(pt("@-5,-3.5", None), ok(6., -7.5));
    assert_eq!(run(typed("@7,-2", None), MM, DVec2::ZERO, '.'), ok(7., -2.));
    assert_eq!(pt("@5,3", Some("garbage")), ok(16., -1.));
    assert_eq!(pt("@1,5;2,5", None), ok(12.5, -1.5));
}

#[test]
fn unsplittable_relative_forms_are_refused_on_the_field_that_holds_them() {
    for x in ["@1,2,3", "@", "@,3", "@5,"] {
        assert_eq!(field(pt(x, None)), Some(Field::X), "{x}");
    }
    for y in ["@", "@,3", "@x"] {
        assert_eq!(field(run(y_only("1", y), MM, FROM, '.')), Some(Field::Y), "{y}");
    }
}

#[test]
fn each_part_reads_its_own_unit() {
    assert_eq!(pt("@5mm,1 in", None), ok(16., 21.4));
    assert_eq!(pt("@1,5 in;2 mm", None), ok(11. + 38.1, -2.));
    assert_eq!(run(typed("@1,2", None), (25.4, 1.), FROM, '.'), ok(11. + 25.4, -2.));
}

#[test]
fn each_axis_is_relative_or_absolute_on_its_own() {
    assert_eq!(pt("@5", None), ok(16., -4.));
    assert_eq!(pt("@5", Some("@-3")), ok(16., -7.));
    assert_eq!(pt("@5", Some("7")), ok(16., 7.));
    assert_eq!(pt("9", Some("@3")), ok(9., -1.));
    assert_eq!(run(y_only("1", "@3"), MM, FROM, '.'), ok(11., -1.));
    assert_eq!(pt("@5", Some("@1;2")), Err((Field::Y, Problem::OneHere)));
    assert_eq!(field(pt("@5", Some("q"))), Some(Field::Y));
    assert_eq!(field(pt("q", Some("@3"))), Some(Field::X));
}

#[test]
fn a_decimal_comma_language_splits_only_on_a_semicolon() {
    assert_eq!(run(typed("1,5", Some("-2,25")), MM, FROM, ','), ok(1.5, -2.25));
    assert_eq!(run(typed("@1,5;2,5", None), MM, FROM, ','), ok(12.5, -1.5));
    assert_eq!(run(typed("@1,5", None), MM, FROM, ','), ok(12.5, -4.));
}

#[test]
fn a_point_past_1_km_is_refused_on_the_field_that_holds_the_text() {
    assert_eq!(pt("1000000", Some("-1000000")), ok(1e6, -1e6));
    assert_eq!(pt("1000000.1", Some("3")), Err((Field::X, Problem::TooFar(Field::X))));
    assert_eq!(pt("3", Some("-1000001")), Err((Field::Y, Problem::TooFar(Field::Y))));
    assert_eq!(pt("@5,1000005", None), Err((Field::X, Problem::TooFar(Field::Y))));
    assert_eq!(run(y_only("1", "@1000005,2"), MM, FROM, '.'), Err((Field::Y, Problem::TooFar(Field::X))));
}

#[test]
fn a_typed_inch_point_stays_as_typed() {
    assert_eq!(run(typed("1.5", Some("-0.75")), INCH, FROM, '.'), ok(38.1, -19.05));
}

#[test]
fn enter_a_digit_minus_point_or_at_opens_the_box_on_the_three_draw_tools() {
    for (key, ch) in [("enter", None), ("7", Some("7")), ("-", Some("-")), (".", Some(".")), ("2", Some("@"))] {
        assert!(opener(key, ch, true), "{key}");
    }
    assert!(!opener("a", Some("a"), true));
    assert!(!opener(",", Some(","), true));
    assert!(opener("enter", None, false));
    assert!(!opener("7", Some("7"), false));
    assert_eq!(
        [Tool::Line, Tool::Rectangle, Tool::Circle, Tool::Arc, Tool::Select].map(opens),
        [true, true, true, false, false]
    );
}

#[test]
fn the_box_replaces_a_seed_on_the_first_key_and_tab_switches_fields() {
    let mut b = PointBox::new(DVec2::new(3.25, -8.5), "3.25".into(), "-8.5".into());
    b.type_text("@");
    for c in ["1", "2"] {
        b.key(c, Some(c));
    }
    assert!(matches!(b.key("tab", None), Step::Kept));
    b.key("backspace", None);
    b.key("4", Some("4"));
    b.key("backspace", None);
    b.key("-", Some("-"));
    b.key("6", Some("6"));
    assert_eq!((b.x.as_str(), b.y.as_str(), b.x_typed, b.y_typed, b.field), ("@12", "-6", true, true, Field::Y));
    assert_eq!(b.read(MM, FROM, '.'), ok(23., -6.));
    b.key("tab", None);
    assert_eq!(b.field, Field::X);
    assert!(matches!(b.key("enter", None), Step::Place));
    assert!(matches!(b.key("escape", None), Step::Close));
}

#[test]
fn an_untouched_box_places_the_cursor_it_opened_on() {
    let b = PointBox::new(DVec2::new(-4.125, 17.3), "-4.13".into(), "17.3".into());
    assert_eq!(b.read(MM, FROM, '.'), ok(-4.125, 17.3));
}

fn editor() -> super::Editor {
    let mut d = serde_json::json!({"features": []}).as_object().cloned().unwrap();
    super::add_sketch(&mut d, serde_json::json!("XY")).unwrap();
    let mut e = super::Editor::open(&d, "sketch1").unwrap();
    e.entities = vec![serde_json::json!({"id": "l0", "type": "line", "x1": 12.0, "y1": -2.5, "x2": 40.0, "y2": 9.0})];
    e.resolve(false);
    e
}

fn keys(e: &mut super::Editor, typed: &str) -> Option<String> {
    let mut label = None;
    for c in typed.chars() {
        let (k, ch) = match c {
            '\t' => ("tab".to_string(), None),
            '\n' => ("enter".to_string(), None),
            c => (c.to_string(), Some(c.to_string())),
        };
        label = e.point_key(&k, ch.as_deref(), MM, '.');
    }
    label
}

fn line_ends(e: &super::Editor, id: &str) -> [f64; 4] {
    let l = e.entities.iter().find(|x| x["id"] == id).unwrap();
    ["x1", "y1", "x2", "y2"].map(|k| l[k].as_f64().unwrap())
}

#[test]
fn typed_points_draw_a_line_at_the_exact_values_with_no_snap_or_axis_squaring() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    e.hover(DVec2::new(7.3, 2.1), 10.);
    e.open_point(crate::prefs::units::Unit::Mm, '.');
    assert_eq!(e.point_box.as_ref().map(|b| (b.x.as_str(), b.y.as_str())), Some(("7.3", "2.1")));
    // 12.1,-2.4 is a hair from l0's start, which a pointer would snap onto.
    assert_eq!(keys(&mut e, "12.1\t-2.4\n"), None);
    assert!(e.point_box.is_none());
    e.open_point(crate::prefs::units::Unit::Mm, '.');
    let label = keys(&mut e, "@20,0.5\n");
    assert!(label.is_some());
    let id = e.entities.last().unwrap()["id"].as_str().unwrap().to_string();
    assert_eq!(line_ends(&e, &id), [12.1, -2.4, 32.1, -1.9]);
    assert!(e.constraints.iter().all(|c| c["line"] != id.as_str()));
    assert_eq!(e.point_from(), DVec2::new(32.1, -1.9));
}

#[test]
fn a_refused_point_keeps_the_box_open_on_its_field_and_esc_closes_it() {
    let mut e = editor();
    e.set_tool(Tool::Circle);
    e.open_point(crate::prefs::units::Unit::Mm, '.');
    assert_eq!(keys(&mut e, "4\t@q\n"), None);
    let b = e.point_box.clone().unwrap();
    assert_eq!((b.field, b.problem.is_some(), e.clicks.len()), (Field::Y, true, 0));
    e.point_key("backspace", None, MM, '.');
    assert_eq!(e.point_box.as_ref().unwrap().problem, None);
    e.point_key("escape", None, MM, '.');
    assert!(e.point_box.is_none());
    assert_eq!(e.clicks.len(), 0);
}

#[test]
fn with_nothing_in_flight_at_adds_to_the_last_placed_point_across_tools() {
    let mut e = editor();
    e.set_tool(Tool::Rectangle);
    assert_eq!(e.point_from(), DVec2::ZERO);
    e.open_point(crate::prefs::units::Unit::Mm, '.');
    keys(&mut e, "@3,-1.5\n");
    e.open_point(crate::prefs::units::Unit::Mm, '.');
    assert!(keys(&mut e, "@8,4\n").is_some());
    assert_eq!(e.point_from(), DVec2::new(11., 2.5));
    e.set_tool(Tool::Circle);
    e.open_point(crate::prefs::units::Unit::Mm, '.');
    keys(&mut e, "@1,1\n");
    assert_eq!(e.clicks.iter().map(|c| c.p).collect::<Vec<_>>(), vec![DVec2::new(12., 3.5)]);
}
