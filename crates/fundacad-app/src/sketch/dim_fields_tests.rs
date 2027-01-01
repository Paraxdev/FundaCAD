use glam::DVec2;
use serde_json::{json, Value};

use super::dim_fields::{arc_through, end, live, DimField, DimFields, Name, Step};
use super::Tool;

const A: DVec2 = DVec2::new(13.5, -4.25);

fn near(a: DVec2, b: DVec2) -> bool {
    a.distance(b) < 1e-9
}

fn fields(tool: Tool, cursor: DVec2) -> DimFields {
    DimFields::new(tool, &[A], cursor).unwrap()
}

// p passed on, k kept, c committed.
fn type_in(d: &mut DimFields, text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let (k, ch) = match c {
            '\t' => ("tab".to_string(), None),
            '\n' => ("enter".to_string(), None),
            '<' => ("backspace".to_string(), None),
            c => (c.to_string(), Some(c.to_string())),
        };
        out.push(match d.key(&k, ch.as_deref(), false, 1.) {
            Step::Pass => 'p',
            Step::Kept => 'k',
            Step::Commit => 'c',
        });
    }
    out
}

#[test]
fn only_the_drag_tools_have_fields() {
    assert_eq!(DimFields::new(Tool::Arc, &[A], A + DVec2::ONE), None);
    let names = |t| fields(t, A + DVec2::new(3., 1.)).fields.iter().map(|f| f.name).collect::<Vec<_>>();
    assert_eq!(names(Tool::Line), vec![Name::Length, Name::Angle]);
    assert_eq!(names(Tool::Rectangle), vec![Name::Width, Name::Height]);
    assert_eq!(names(Tool::Circle), vec![Name::Diameter]);
    assert_eq!(names(Tool::Polygon), vec![Name::Radius, Name::Sides]);
}

#[test]
fn live_values_read_the_cursor_on_a_slant() {
    let c = A + DVec2::new(-6., 8.);
    let l = live(Tool::Line, &[A], c);
    assert!((l[0] - 10.).abs() < 1e-12 && (l[1] - 126.86989764584402).abs() < 1e-9);
    assert_eq!(live(Tool::Rectangle, &[A], c), vec![6., 8.]);
    assert_eq!(live(Tool::Circle, &[A], c), vec![20.]);
}

#[test]
fn nothing_held_ends_exactly_on_the_cursor() {
    let c = DVec2::new(19.000001, 1.3);
    for t in [Tool::Line, Tool::Rectangle, Tool::Circle] {
        assert_eq!(end(t, &[A], c, |_| None), c);
    }
}

#[test]
fn a_held_line_length_keeps_the_cursor_angle_and_a_held_angle_the_cursor_length() {
    let c = A + DVec2::new(-6., 8.);
    let len_only = end(Tool::Line, &[A], c, |n| (n == Name::Length).then_some(25.));
    assert!(near(len_only, A + DVec2::new(-15., 20.)));
    let ang_only = end(Tool::Line, &[A], c, |n| (n == Name::Angle).then_some(-30.));
    assert!(near(ang_only, A + DVec2::new(10. * 30f64.to_radians().cos(), -5.)));
    let both = end(Tool::Line, &[A], c, |n| Some(if n == Name::Length { 4. } else { 90. }));
    assert!(near(both, A + DVec2::new(0., 4.)));
}

#[test]
fn a_held_rectangle_side_keeps_the_quadrant_of_the_cursor() {
    let c = A + DVec2::new(-6., -2.5);
    let w = end(Tool::Rectangle, &[A], c, |n| (n == Name::Width).then_some(17.));
    assert_eq!(w, A + DVec2::new(-17., -2.5));
    let both = end(Tool::Rectangle, &[A], A + DVec2::new(3., 0.), |n| Some(if n == Name::Width { 7. } else { 2. }));
    assert_eq!(both, A + DVec2::new(7., 2.));
}

#[test]
fn a_held_diameter_puts_the_rim_toward_the_cursor_at_half_of_it() {
    let c = A + DVec2::new(3., -4.);
    assert!(near(end(Tool::Circle, &[A], c, |_| Some(30.)), A + DVec2::new(9., -12.)));
    assert!(near(end(Tool::Circle, &[A], A, |_| Some(30.)), A + DVec2::new(15., 0.)));
}

#[test]
fn a_center_rectangle_is_measured_across_and_a_two_point_circle_from_rim_to_rim() {
    let c = A + DVec2::new(-6., 8.);
    assert_eq!(live(Tool::CenterRectangle, &[A], c), vec![12., 16.]);
    let wide = end(Tool::CenterRectangle, &[A], c, |n| (n == Name::Width).then_some(30.));
    assert_eq!(wide, A + DVec2::new(-15., 8.));
    assert_eq!(live(Tool::Circle2, &[A], c), vec![10.]);
    assert!(near(end(Tool::Circle2, &[A], c, |_| Some(25.)), A + DVec2::new(-15., 20.)));
}

#[test]
fn a_three_point_rectangle_takes_its_edge_and_then_its_height_on_the_side_of_the_cursor() {
    let b = A + DVec2::new(8., 6.);
    let names = |pts: &[DVec2]| {
        let d = DimFields::new(Tool::Rectangle3, pts, A + DVec2::ONE).unwrap();
        d.fields.iter().map(|f| f.name).collect::<Vec<_>>()
    };
    assert_eq!((names(&[A]), names(&[A, b])), (vec![Name::Width, Name::Angle], vec![Name::Height]));
    let edge = end(Tool::Rectangle3, &[A], b, |n| (n == Name::Width).then_some(20.));
    assert!(near(edge, A + DVec2::new(16., 12.)));
    let below = b + DVec2::new(3., -4.);
    assert!((live(Tool::Rectangle3, &[A, b], below)[0] - 5.).abs() < 1e-9);
    assert!(near(end(Tool::Rectangle3, &[A, b], below, |_| Some(10.)), A + DVec2::new(6., -8.)));
}

#[test]
fn typing_replaces_the_live_value_and_holds_it_while_the_cursor_drives_the_rest() {
    let mut d = fields(Tool::Line, A + DVec2::new(3., 4.));
    assert!(!d.touched());
    assert_eq!(type_in(&mut d, "2.5"), "kkk");
    d.track(Tool::Line, A + DVec2::new(-8., 6.));
    assert_eq!(
        d.fields[0],
        DimField { name: Name::Length, live: 5., text: Some("2.5".into()), locked: true, value: Some(2.5) }
    );
    assert_eq!(d.fields[1].locked, false);
    assert!((d.fields[1].live - 143.13010235415598).abs() < 1e-9);
    assert_eq!((d.held(Name::Length), d.held(Name::Angle)), (Some(2.5), None));
}

#[test]
fn tab_locks_the_focused_live_value_and_moves_on_shift_tab_back() {
    let mut d = fields(Tool::Rectangle, A + DVec2::new(6., -2.));
    assert_eq!(type_in(&mut d, "\t"), "k");
    assert_eq!((d.focus, d.held(Name::Width), d.held(Name::Height)), (1, Some(6.), None));
    d.track(Tool::Rectangle, A + DVec2::new(-9., 3.5));
    assert_eq!((d.fields[0].live, d.fields[1].live), (6., 3.5));
    d.key("tab", None, true, 1.);
    assert_eq!(d.focus, 0);
    let mut c = fields(Tool::Circle, A + DVec2::new(1., 1.));
    c.key("tab", None, true, 1.);
    assert_eq!(c.focus, 0);
}

#[test]
fn a_slot_takes_its_length_then_its_width_and_a_tab_does_not_make_up_a_width() {
    let b = A + DVec2::new(6., -8.);
    assert!(near(end(Tool::Slot, &[A], b, |n| (n == Name::Length).then_some(25.)), A + DVec2::new(15., -20.)));
    let side = b + DVec2::new(-8., -6.);
    assert_eq!(live(Tool::Slot, &[A, b], side), [20.]);
    let to = end(Tool::Slot, &[A, b], side, |_| Some(0.4));
    assert!(near(to, A + DVec2::new(-0.16, -0.12)), "{to}");
    let mut d = fields(Tool::Slot, b);
    type_in(&mut d, "\t\t");
    assert_eq!((d.held(Name::Length), d.held(Name::Width), d.focus), (Some(10.), None, 0));
}

#[test]
fn a_polygon_takes_a_typed_radius_and_only_a_whole_count_of_sides() {
    let c = A + DVec2::new(-6., 8.);
    assert!(near(end(Tool::Polygon, &[A], c, |n| (n == Name::Radius).then_some(25.)), A + DVec2::new(-15., 20.)));
    let mut d = fields(Tool::Polygon, c);
    for c in "2\t12".chars() {
        let key = if c == '\t' { "tab".to_string() } else { c.to_string() };
        d.key(&key, (c != '\t').then(|| c.to_string()).as_deref(), false, 25.4);
    }
    assert_eq!((d.held(Name::Radius), d.held(Name::Sides)), (Some(50.8), Some(12.)));
    let why = Some(crate::i18n::tr!("sketch.dim.sidesRange", min = 3, max = 64));
    for bad in ["2", "65", "6.5", "-4", "0"] {
        let mut d = fields(Tool::Polygon, c);
        assert_eq!(type_in(&mut d, &format!("\t{bad}\n")), "k".repeat(bad.len() + 2), "{bad}");
        assert_eq!((d.problem.clone(), d.held(Name::Sides)), (why.clone(), None), "{bad}");
    }
    let mut d = fields(Tool::Polygon, c);
    assert!(type_in(&mut d, "\t5 mm\n").ends_with('k'), "a count has no unit");
}

#[test]
fn a_length_without_a_unit_is_in_the_persons_unit_and_with_one_in_its_own() {
    let mut d = fields(Tool::Line, A + DVec2::new(3., 4.));
    for c in ["2"] {
        d.key(c, Some(c), false, 25.4);
    }
    d.key("tab", None, false, 25.4);
    for c in ["4", "5"] {
        d.key(c, Some(c), false, 25.4);
    }
    assert_eq!((d.held(Name::Length), d.held(Name::Angle)), (Some(50.8), Some(45.)));
    let mut w = fields(Tool::Rectangle, A + DVec2::new(3., 4.));
    for c in "3cm".chars().map(|c| c.to_string()) {
        w.key(&c, Some(&c), false, 25.4);
    }
    assert_eq!(w.held(Name::Width), Some(30.));
}

#[test]
fn enter_passes_on_untouched_fields_and_commits_typed_ones() {
    let mut d = fields(Tool::Circle, A + DVec2::new(2., 7.));
    assert_eq!(type_in(&mut d, "\n"), "p");
    assert_eq!(type_in(&mut d, "12\n"), "kkc");
}

#[test]
fn a_size_at_zero_or_below_is_refused_on_enter_but_an_angle_below_zero_is_not() {
    for bad in ["0", "-3"] {
        let mut d = fields(Tool::Rectangle, A + DVec2::new(2., 7.));
        assert_eq!(type_in(&mut d, &format!("{bad}\n")).chars().last(), Some('k'));
        assert!(d.problem.is_some(), "{bad}");
        assert_eq!(d.held(Name::Width), None);
    }
    let mut d = fields(Tool::Rectangle, A + DVec2::new(2., 7.));
    type_in(&mut d, "0.001\n");
    assert_eq!((d.problem.clone(), d.held(Name::Width)), (None, Some(0.001)));
    let mut l = fields(Tool::Line, A + DVec2::new(2., 7.));
    type_in(&mut l, "\t-15\n");
    assert_eq!((l.problem.clone(), l.held(Name::Angle)), (None, Some(-15.)));
}

#[test]
fn text_that_reads_as_no_value_keeps_the_box_with_a_problem() {
    let mut d = fields(Tool::Line, A + DVec2::new(2., 7.));
    let steps = type_in(&mut d, "4q\n");
    assert_eq!(steps, "kkk");
    assert!(d.problem.is_some());
    assert_eq!(d.held(Name::Length), None);
    type_in(&mut d, "<");
    assert_eq!((d.problem.clone(), d.held(Name::Length)), (None, Some(4.)));
}

#[test]
fn at_on_a_fresh_field_goes_to_the_point_box_and_backspace_clears_the_live_value() {
    let mut d = fields(Tool::Line, A + DVec2::new(2., 7.));
    assert_eq!(type_in(&mut d, "@"), "p");
    assert!(!d.touched());
    assert_eq!(type_in(&mut d, "<"), "k");
    assert_eq!((d.fields[0].text.clone(), d.held(Name::Length)), (Some(String::new()), None));
    assert_eq!(type_in(&mut d, "@"), "p");
    assert!(matches!(d.key("escape", None, false, 1.), Step::Pass));
}

fn editor() -> super::Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    super::add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = super::Editor::open(&d, "sketch1").unwrap();
    e.snap_grid = false;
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
        label = e.dims_key(&k, ch.as_deref(), false, 1.).flatten();
    }
    label
}

fn last(e: &super::Editor) -> Value {
    let mut l = e.entities.last().unwrap().clone();
    l.as_object_mut().unwrap().remove("id");
    l
}

#[test]
fn a_typed_line_length_follows_the_cursor_angle_then_tab_locks_the_angle_and_enter_draws_it() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    e.click(A, 10.);
    e.hover(A + DVec2::new(30., 40.), 10.);
    assert_eq!(e.dims_in.as_ref().map(|d| d.fields[0].live), Some(50.));
    keys(&mut e, "20\t");
    e.hover(A + DVec2::new(-3., 4.), 10.);
    let dir = (e.cursor.as_ref().unwrap().p - A).normalize();
    let pv = e.preview().unwrap();
    let to = DVec2::new(pv["x2"].as_f64().unwrap(), pv["y2"].as_f64().unwrap());
    assert_eq!((&pv["type"], pv["x1"].as_f64(), pv["y1"].as_f64()), (&json!("line"), Some(A.x), Some(A.y)));
    assert!(near(to, A + dir * 20.), "{to}");
    let angle = e.dims_in.as_ref().unwrap().fields[1].live;
    assert!(keys(&mut e, "\t").is_none());
    e.hover(A + DVec2::new(50., -1.), 10.);
    assert_eq!(e.dims_in.as_ref().unwrap().fields[1].live, angle);
    assert!(keys(&mut e, "\n").is_some());
    let r3 = |v: f64| (v * 1000.).round() / 1000.;
    let b = A + dir * 20.;
    assert_eq!(last(&e), json!({"type": "line", "x1": 13.5, "y1": -4.25, "x2": r3(b.x), "y2": r3(b.y)}));
    assert!(e.constraints.is_empty());
    let d = e.dims_in.clone().unwrap();
    assert!(d.pts.len() == 1 && near(d.pts[0], b));
    assert_eq!((d.touched(), d.focus), (false, 0));
}

#[test]
fn a_click_honours_held_fields_and_a_rectangle_takes_both_sides_typed() {
    let mut e = editor();
    e.set_tool(Tool::Circle);
    e.click(A, 10.);
    e.hover(A + DVec2::new(2., 2.), 10.);
    keys(&mut e, "9");
    assert!(e.click(A + DVec2::new(-1., 0.), 10.).is_some());
    assert_eq!(last(&e), json!({"type": "circle", "x": 13.5, "y": -4.25, "radius": 4.5}));
    assert!(e.dims_in.is_none());
    e.set_tool(Tool::Rectangle);
    e.click(A, 10.);
    e.hover(A + DVec2::new(-12., -6.), 10.);
    assert!(keys(&mut e, "8\t3\n").is_some());
    assert_eq!(last(&e), json!({"type": "rectangle", "x": 9.5, "y": -5.75, "width": 8, "height": 3}));
}

#[test]
fn typed_fields_go_with_the_shape_when_it_is_dropped() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    e.click(A, 10.);
    e.hover(A + DVec2::new(7., -2.), 10.);
    keys(&mut e, "15");
    assert!(e.dims_end().is_some());
    e.set_tool(Tool::Rectangle);
    assert_eq!((e.dims_in.clone(), e.dims_end()), (None, None));
    e.click(A, 10.);
    e.hover(A + DVec2::new(7., -2.), 10.);
    keys(&mut e, "4");
    e.clicks.clear();
    assert_eq!(
        (
            keys(
                &mut e, "
"
            ),
            e.dims_in.clone(),
            e.entities.len()
        ),
        (None, None, 0)
    );
}

const ARC_A: DVec2 = DVec2::new(12.5, -3.5);
const ARC_B: DVec2 = DVec2::new(32.5, 11.5);
const MID: DVec2 = DVec2::new(22.5, 4.);
const LEFT: DVec2 = DVec2::new(-0.6, 0.8);
const ALONG: DVec2 = DVec2::new(0.8, 0.6);

fn close(a: DVec2, b: DVec2) -> bool {
    a.distance(b) < 1e-9
}

fn arc(cursor: DVec2) -> DimFields {
    DimFields::new(Tool::Arc, &[ARC_A, ARC_B], cursor).unwrap()
}

#[test]
fn an_arc_has_a_radius_field_only_after_both_ends() {
    assert_eq!(DimFields::new(Tool::Arc, &[], MID), None);
    assert_eq!(DimFields::new(Tool::Arc, &[ARC_A], MID), None);
    let d = arc(MID + LEFT * 5.);
    assert_eq!(d.fields.iter().map(|f| f.name).collect::<Vec<_>>(), vec![Name::Radius]);
    assert_eq!((d.pts.clone(), d.floor), (vec![ARC_A, ARC_B], 12.5));
}

#[test]
fn the_live_radius_is_the_cursor_arc_and_the_half_chord_in_line() {
    // Sagitta 5 on a half chord of 12.5: r = (12.5^2 + 5^2) / 10.
    let r = live(Tool::Arc, &[ARC_A, ARC_B], MID - LEFT * 5.)[0];
    assert!((r - 18.125).abs() < 1e-9, "{r}");
    assert_eq!(live(Tool::Arc, &[ARC_A, ARC_B], MID), vec![12.5]);
}

#[test]
fn half_the_chord_is_the_half_circle() {
    let p = end(Tool::Arc, &[ARC_A, ARC_B], MID + LEFT * 5. + ALONG * 3., |_| Some(12.5));
    assert!(close(p, DVec2::new(15., 14.)), "{p}");
}

#[test]
fn radius_20_keeps_the_short_way_on_the_cursor_side() {
    let s = 243.75f64.sqrt();
    for side in [1., -1.] {
        let n = LEFT * side;
        let p = end(Tool::Arc, &[ARC_A, ARC_B], MID + n * 4. - ALONG * 2., |_| Some(20.));
        let o = MID - n * s;
        let ds = [p, ARC_A, ARC_B].map(|q| q.distance(o));
        assert!(ds.iter().all(|d| (d - 20.).abs() < 1e-9), "{ds:?}");
        assert!(close(p, MID + n * (20. - s)), "{p}");
    }
}

#[test]
fn radius_20_keeps_the_long_way_the_cursor_shows() {
    let s = 243.75f64.sqrt();
    let p = end(Tool::Arc, &[ARC_A, ARC_B], MID - LEFT * 30. + ALONG, |_| Some(20.));
    assert!(close(p, MID - LEFT * (20. + s)), "{p}");
    assert!(((p - (MID - LEFT * s)).length() - 20.).abs() < 1e-9);
}

#[test]
fn a_cursor_on_the_chord_takes_the_left_side_short_way() {
    let s = 243.75f64.sqrt();
    assert!(close(arc_through(ARC_A, ARC_B, MID, 20.), MID + LEFT * (20. - s)));
}

#[test]
fn a_radius_under_half_the_chord_is_refused_and_enter_keeps_the_box() {
    let mut d = arc(MID + LEFT * 6.);
    assert_eq!(type_in(&mut d, "12.4999\n"), "kkkkkkkk");
    assert_eq!(d.fields[0].value, None);
    assert!(d.problem.as_deref().is_some_and(|p| p.contains("12.5")), "{:?}", d.problem);
    assert_eq!(d.held(Name::Radius), None);
    let mut d = arc(MID + LEFT * 6.);
    assert_eq!(type_in(&mut d, "12.5\n"), "kkkkc");
    assert_eq!((d.problem.clone(), d.held(Name::Radius)), (None, Some(12.5)));
}
