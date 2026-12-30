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
    assert_eq!(heads(&e, Unit::Mm, '.'), want);
}

#[test]
fn tab_moves_the_caret_and_the_outline_to_y() {
    let mut e = editor(Tool::Rectangle);
    e.open_point(Unit::Mm, '.');
    keys(&mut e, "\t");
    let want = point_box(row("X", "mm", "13.25", false), row("Y", "mm", "-4.75|", true), None);
    assert_eq!(heads(&e, Unit::Mm, '.'), want);
}

#[test]
fn in_inches_the_box_shows_inch_numbers_and_the_inch_unit() {
    let mut e = editor(Tool::Circle);
    e.open_point(Unit::In, '.');
    let want = point_box(row("X", "in", "0.522|", true), row("Y", "in", "-0.187", false), None);
    assert_eq!(heads(&e, Unit::In, '.'), want);
}

#[test]
fn a_refused_entry_hangs_its_reason_and_keeps_the_refused_field_active() {
    let mut e = editor(Tool::Line);
    e.open_point(Unit::Mm, '.');
    keys(&mut e, "\t7.5\tabc\n");
    let why = Some(Problem::NotNumber("abc".into()).text());
    let want = point_box(row("X", "mm", "abc|", true), row("Y", "mm", "7.5", false), why);
    assert_eq!(heads(&e, Unit::Mm, '.'), want);
    assert!(e.clicks.is_empty());
}

#[test]
fn a_placed_point_closes_the_box_and_no_box_shows_nothing() {
    let mut e = editor(Tool::Line);
    assert_eq!(heads(&e, Unit::Mm, '.'), None);
    e.open_point(Unit::Mm, '.');
    keys(&mut e, "21.5\t-8.25\n");
    assert_eq!(e.clicks.iter().map(|c| c.p).collect::<Vec<_>>(), vec![DVec2::new(21.5, -8.25)]);
    assert_eq!(e.point_box, None);
    assert_eq!(heads(&e, Unit::Mm, '.').filter(|h| h.id == "sketch:point"), None);
}

#[test]
fn a_second_sketch_opened_after_the_first_shows_no_leftover_box() {
    let mut first = editor(Tool::Line);
    first.open_point(Unit::Mm, '.');
    keys(&mut first, "4");
    assert!(heads(&first, Unit::Mm, '.').is_some());
    let second = editor(Tool::Line);
    assert_eq!(heads(&second, Unit::Mm, '.'), None);
}

fn drawing(tool: Tool, from: DVec2, to: DVec2) -> super::Editor {
    let mut e = editor(tool);
    e.snap_grid = false;
    e.click(from, 10.);
    e.hover(to, 10.);
    e
}

fn size(label: &str, icon: Option<&'static str>, unit: &'static str, text: &str, active: bool, held: bool) -> Row {
    Row { label: label.into(), icon, unit, text: text.into(), active, held }
}

fn sizes(tool: &str, at: DVec2, rows: Vec<Row>, problem: Option<String>) -> Option<Heads> {
    Some(Heads { id: format!("sketch:size:{tool}"), at, rows, problem })
}

fn dims(e: &mut super::Editor, typed: &str) {
    for c in typed.chars() {
        let (k, ch) = match c {
            '\t' => ("tab".to_string(), None),
            '\n' => ("enter".to_string(), None),
            c => (c.to_string(), Some(c.to_string())),
        };
        e.dims_key(&k, ch.as_deref(), false, 1.);
    }
}

const LINE_END: DVec2 = DVec2::new(40.5, 17.25);

fn angle(text: &str, active: bool, held: bool) -> Row {
    size(&crate::i18n::t("sketch.dim.angle"), Some("angle"), "°", text, active, held)
}

#[test]
fn a_slanted_line_shows_its_live_length_and_angle_muted_with_l_active() {
    let e = drawing(Tool::Line, DVec2::new(12.5, -3.75), LINE_END);
    let want = sizes(
        "line",
        LINE_END,
        vec![size("Length", None, "mm", "35|", true, false), angle("36.87", false, false)],
        None,
    );
    assert_eq!(heads(&e, Unit::Mm, '.'), want);
}

#[test]
fn a_typed_length_is_held_and_tab_moves_the_outline_to_the_angle() {
    let mut e = drawing(Tool::Line, DVec2::new(12.5, -3.75), LINE_END);
    dims(&mut e, "30");
    let want = sizes(
        "line",
        LINE_END,
        vec![size("Length", None, "mm", "30|", true, true), angle("36.87", false, false)],
        None,
    );
    assert_eq!(heads(&e, Unit::Mm, '.'), want);
    dims(&mut e, "\t");
    let want = sizes(
        "line",
        LINE_END,
        vec![size("Length", None, "mm", "30", false, true), angle("36.87|", true, false)],
        None,
    );
    assert_eq!(heads(&e, Unit::Mm, '.'), want);
}

#[test]
fn a_rectangle_off_the_origin_shows_its_width_and_height_in_the_chosen_unit() {
    let to = DVec2::new(21.5, 26.25);
    let e = drawing(Tool::Rectangle, DVec2::new(-8.5, 6.25), to);
    let rows = vec![size("Width", None, "mm", "30|", true, false), size("Height", None, "mm", "20", false, false)];
    assert_eq!(heads(&e, Unit::Mm, '.'), sizes("rectangle", to, rows, None));
    let rows = vec![size("Width", None, "in", "1,18|", true, false), size("Height", None, "in", "0,787", false, false)];
    assert_eq!(heads(&e, Unit::In, ','), sizes("rectangle", to, rows, None));
}

#[test]
fn a_circle_shows_its_diameter_and_a_refused_one_hangs_the_reason() {
    let to = DVec2::new(10.5, 1.5);
    let mut e = drawing(Tool::Circle, DVec2::new(7.5, -2.5), to);
    let dia = |text: &str, held| size(&crate::i18n::t("field.diameter"), Some("diameter"), "mm", text, true, held);
    assert_eq!(heads(&e, Unit::Mm, '.'), sizes("circle", to, vec![dia("10|", false)], None));
    dims(&mut e, "0\n");
    let why = Some(crate::i18n::tr!("sketch.problem.notSize", value = 0));
    assert_eq!(e.notice, why);
    assert_eq!(heads(&e, Unit::Mm, '.'), sizes("circle", to, vec![dia("0|", true)], why));
    assert_eq!(e.entities.len(), 0);
}

#[test]
fn a_polygon_shows_its_radius_and_its_sides_without_a_unit() {
    let to = DVec2::new(12.5 + 25.4, -3.75);
    let mut e = drawing(Tool::Polygon, DVec2::new(12.5, -3.75), to);
    let rows = |sides: &str, held| {
        vec![size("Radius", None, "in", "1|", true, false), size("Sides", None, "", sides, false, held)]
    };
    assert_eq!(heads(&e, Unit::In, '.'), sizes("polygon", to, rows("6", false), None));
    assert!(e.step_sides(Some("-")));
    assert_eq!(heads(&e, Unit::In, '.'), sizes("polygon", to, rows("5", false), None));
    dims(&mut e, "8+");
    assert!(!e.step_sides(Some("+")), "the plus belongs to 8 + something");
    dims(&mut e, "2\t9");
    e.hover(DVec2::new(12.5, 40.), 10.);
    assert_eq!(e.preview().unwrap()["sides"], 9);
    dims(&mut e, "\n");
    let p = &e.entities[0];
    assert_eq!(
        (&p["type"], &p["radius"], &p["sides"], &p["angle"]),
        (&"polygon".into(), &10.0.into(), &9.into(), &90.0.into())
    );
    for _ in 0..80 {
        e.click(DVec2::new(-31.5, 18.25), 10.);
        e.hover(DVec2::new(-20., 18.25), 10.);
        e.step_sides(Some("-"));
    }
    assert_eq!(e.polygon_sides, 3);
}

#[test]
fn a_click_draws_no_polygon_with_another_count_than_the_one_typed() {
    let to = DVec2::new(12.5 + 25.4, -3.75);
    for bad in ["2", "100"] {
        let mut e = drawing(Tool::Polygon, DVec2::new(12.5, -3.75), to);
        dims(&mut e, &format!("\t{bad}"));
        let said = e.dims_in.as_ref().unwrap().problem.is_some();
        assert_eq!((e.polygon_sides, said), (6, bad == "100"), "{bad}");
        assert_eq!(e.click(to, 10.), None);
        assert_eq!((e.entities.len(), e.notice.clone()), (0, Some(crate::sketch::dim_fields::sides_range())), "{bad}");
        for _ in bad.chars() {
            e.dims_key("backspace", None, false, 1.);
        }
        dims(&mut e, "7");
        e.click(to, 10.).unwrap();
        assert_eq!(e.entities[0]["sides"], 7);
    }
}

#[test]
fn a_slot_is_typed_in_one_go_or_its_width_after_the_second_center() {
    let (from, to) = (DVec2::new(12.5, -3.75), DVec2::new(20.5, 2.25));
    let slot = |e: &super::Editor| {
        let s = e.entities[0].clone();
        assert_eq!((e.entities.len(), &s["type"]), (1, &"slot".into()));
        ["x1", "y1", "x2", "y2", "width"].map(|k| s[k].as_f64().unwrap())
    };
    let mut e = drawing(Tool::Slot, from, to);
    dims(&mut e, "50\t");
    let rows = vec![size("Length", None, "mm", "50", false, true), size("Width", None, "mm", "|", true, false)];
    assert_eq!(heads(&e, Unit::Mm, '.'), sizes("slot", to, rows, None));
    assert_eq!(e.preview().unwrap()["type"], "line");
    dims(&mut e, "0.4");
    let p = e.preview().unwrap();
    assert_eq!((&p["type"], &p["width"]), (&"slot".into(), &0.4.into()));
    dims(&mut e, "\n");
    assert_eq!(slot(&e), [12.5, -3.75, 52.5, 26.25, 0.4]);

    let mut e = drawing(Tool::Slot, from, to);
    dims(&mut e, "50\n");
    e.hover(DVec2::new(12.5, 30.), 10.);
    let row = |text| vec![size("Width", None, "mm", text, true, false)];
    assert_eq!(heads(&e, Unit::Mm, '.'), sizes("slot-width", DVec2::new(12.5, 30.), row("54|"), None));
    dims(&mut e, "8\n");
    assert_eq!(slot(&e), [12.5, -3.75, 52.5, 26.25, 8.]);
}

#[test]
fn arc_and_select_show_no_size_rows() {
    let e = drawing(Tool::Arc, DVec2::new(12.5, -3.5), DVec2::new(32.5, 11.5));
    assert_eq!(e.clicks.len(), 1);
    assert_eq!(heads(&e, Unit::Mm, '.'), None);
    let mut e = editor(Tool::Select);
    e.hover(DVec2::new(5.25, -7.5), 10.);
    assert_eq!(heads(&e, Unit::Mm, '.'), None);
}

#[test]
fn the_size_box_is_gone_before_the_first_point_and_after_the_shape_is_drawn() {
    let mut e = editor(Tool::Rectangle);
    e.snap_grid = false;
    e.hover(DVec2::new(-8.5, 6.25), 10.);
    assert_eq!(heads(&e, Unit::Mm, '.'), None);
    e.click(DVec2::new(-8.5, 6.25), 10.);
    e.hover(DVec2::new(21.5, 26.25), 10.);
    assert!(heads(&e, Unit::Mm, '.').is_some());
    e.click(DVec2::new(21.5, 26.25), 10.);
    assert_eq!(heads(&e, Unit::Mm, '.'), None);
}

#[test]
fn esc_drops_a_typed_length_with_the_pending_line() {
    let mut e = drawing(Tool::Line, DVec2::new(12.5, -3.75), LINE_END);
    dims(&mut e, "25");
    assert!(e.dims_in.is_some());
    assert!(e.escape());
    assert!(e.clicks.is_empty());
    assert!(e.dims_in.is_none());
    assert_eq!(heads(&e, Unit::Mm, '.'), None);
}
