use glam::DVec2;

use super::annot::{
    arrow, arrow_size, clear_shift, draw, fmt_dim, is_formula, pill_size, slide, typed_value, typing_text, Rect,
};
use super::dims::{Dim, Look};
use crate::prefs::units::Unit;

fn d(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn dim(from: DVec2, to: DVec2, look: Look) -> Dim {
    Dim {
        key: "k".into(),
        label: String::new(),
        value: from.distance(to),
        angle: look == Look::Angle,
        diameter: look == Look::Diameter,
        expr: None,
        constraint: None,
        driven: false,
        from,
        to,
        anchor: from,
        look,
    }
}

fn near(a: DVec2, b: DVec2) -> bool {
    a.distance(b) < 1e-9
}

#[test]
fn a_label_reads_in_the_display_unit_as_fc1_formats_it() {
    assert_eq!(fmt_dim(40., false, false, false, Unit::Mm), "40 mm");
    assert_eq!(fmt_dim(23.7171, false, false, false, Unit::Mm), "23.72 mm");
    assert_eq!(fmt_dim(25., false, false, false, Unit::Cm), "2.5 cm");
    assert_eq!(fmt_dim(50.8, false, false, false, Unit::In), "2 in");
    assert_eq!(fmt_dim(30., true, false, false, Unit::In), "30°");
}

#[test]
fn a_driven_label_is_bracketed_and_a_formula_says_fx() {
    assert_eq!(fmt_dim(12., false, true, false, Unit::Mm), "(12 mm)");
    assert_eq!(fmt_dim(12., false, false, true, Unit::Mm), "fx: 12 mm");
    assert_eq!(fmt_dim(12., false, true, true, Unit::Mm), "(12 mm)");
    assert!(is_formula(Some("w / 2")) && is_formula(Some("width")));
    assert!(!is_formula(Some(" 5.0 ")) && !is_formula(Some("-2e3")) && !is_formula(None));
}

#[test]
fn an_arrowhead_opens_back_from_its_tip() {
    let [(t1, b1), (t2, b2)] = arrow(d(10., 0.), d(1., 0.), 2.);
    assert!(near(t1, d(10., 0.)) && near(t2, d(10., 0.)));
    assert!(near(b1, d(8., 0.9)) && near(b2, d(8., -0.9)));
}

#[test]
fn an_arrowhead_keeps_its_screen_size_until_the_span_is_short() {
    assert!((arrow_size(100., 0.1) - 0.7).abs() < 1e-12);
    assert!((arrow_size(1., 0.1) - 0.3).abs() < 1e-12);
}

#[test]
fn a_linear_dimension_has_witness_lines_out_to_a_parallel_line_with_two_arrows() {
    let x = dim(d(0., 0.), d(40., 0.), Look::Linear { normal: d(0., -1.) });
    let drawn = draw(&x, 0.5, 0.);
    let (da, db) = (d(0., -10.), d(40., -10.));
    assert_eq!(drawn.lines.len(), 7);
    assert!(near(drawn.lines[0].0, d(0., 0.)) && near(drawn.lines[0].1, da));
    assert!(near(drawn.lines[1].0, d(40., 0.)) && near(drawn.lines[1].1, db));
    assert!(near(drawn.lines[2].0, da) && near(drawn.lines[2].1, db));
    assert!(drawn.lines[3..5].iter().all(|l| near(l.0, da)) && drawn.lines[5..].iter().all(|l| near(l.0, db)));
    assert!(near(drawn.label, d(20., -10.)));
    assert!(near(draw(&x, 0.5, 3.).label, d(20., -13.)), "the line moves out with its label");
}

#[test]
fn a_diameter_spans_the_circle_with_its_label_above_and_a_radius_points_at_the_rim() {
    let dia = draw(&dim(d(14., 12.), d(26., 12.), Look::Diameter), 0.1, 0.);
    assert!(near(dia.lines[0].0, d(14., 12.)) && near(dia.lines[0].1, d(26., 12.)));
    assert!(near(dia.label, d(20., 14.)));
    let rim = d(20., 12.) + d(1., 1.).normalize() * 6.;
    let rad = draw(&dim(d(20., 12.), rim, Look::Radius), 0.1, 0.);
    assert!(near(rad.lines[0].1, rim) && near(rad.lines[1].0, rim));
    assert!(near(rad.label, d(20., 12.) + d(1., 1.).normalize() * 3.6));
    let far = draw(&dim(d(20., 12.), rim, Look::Radius), 0.1, 6.);
    assert!(near(far.lines[0].1, d(20., 12.) + d(1., 1.).normalize() * 9.6), "a label past the rim pulls the line out");
}

#[test]
fn a_label_slides_the_way_its_dimension_stands_off() {
    assert_eq!(slide(&dim(d(0., 0.), d(0., 5.), Look::Linear { normal: d(-1., 0.) })), d(-1., 0.));
    assert_eq!(slide(&dim(d(0., 0.), d(4., 0.), Look::Diameter)), d(0., 1.));
    assert_eq!(slide(&dim(d(0., 0.), d(0., 3.), Look::Radius)), d(0., 1.));
}

#[test]
fn a_label_moves_just_clear_of_a_badge_and_stays_put_when_clear() {
    let label = Rect { c: d(100., 100.), half: d(24., 9.5) };
    let glyph = Rect { c: d(80., 100.), half: d(10., 8.) };
    assert_eq!(clear_shift(label, d(1., 0.), &[]), 0.);
    let t = clear_shift(label, d(1., 0.), &[glyph]);
    assert_eq!(t, 14.);
    assert!(!Rect { c: label.c + d(t, 0.), ..label }.overlaps(&glyph));
    assert_eq!(clear_shift(label, d(0., 0.), &[glyph]), 0.);
    let wall = Rect { c: d(150., 100.), half: d(200., 200.) };
    assert_eq!(clear_shift(label, d(1., 0.), &[wall]), 0., "nothing within reach leaves it where it was");
}

#[test]
fn a_pill_grows_with_its_text() {
    assert!(pill_size("123 mm").x > pill_size("4 mm").x);
    assert_eq!(pill_size("4 mm").y, pill_size("fx: 40.5 mm").y);
    assert!(Rect { c: d(0., 0.), half: d(2., 2.) }.contains(d(2., -2.)));
}

#[test]
fn a_length_typed_on_a_label_reads_in_the_display_unit_and_is_kept_in_mm() {
    assert_eq!(typing_text(50.8, false, Unit::In), "2");
    assert!((typed_value("3", false, Unit::In).unwrap() - 76.2).abs() < 1e-9);
    assert!((typed_value("3 mm", false, Unit::In).unwrap() - 3.).abs() < 1e-9);
    assert!((typed_value("4", false, Unit::Cm).unwrap() - 40.).abs() < 1e-9);
}

#[test]
fn an_angle_typed_on_a_label_stays_in_degrees_whatever_the_unit() {
    assert_eq!(typing_text(45., true, Unit::In), "45");
    assert_eq!(typed_value("30", true, Unit::In), Ok(30.));
    assert_eq!(typed_value("30°", true, Unit::In), Ok(30.));
    assert!(typed_value("30 mm", true, Unit::In).is_err());
}
