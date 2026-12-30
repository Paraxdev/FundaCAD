use glam::DVec2;

use super::annot::{
    arrow, arrow_size, clamp_label, clear_shift, draw, fmt_dim, is_formula, leader, line_up, pill_size, slide,
    typed_value, typing_text, Cards, Rect,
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
        angle: matches!(look, Look::Angle { .. }),
        diameter: look == Look::Diameter,
        expr: None,
        constraint: None,
        driven: false,
        from,
        to,
        anchor: from,
        look,
        place: None,
        place_at: None,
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
    let beyond = Rect { c: d(190., 121.), half: d(60., 12.) };
    let t = clear_shift(label, d(1., 0.), &[glyph, beyond]);
    assert!(!Rect { c: label.c + d(t, 0.), ..label }.overlaps(&glyph), "it grazes the wide one, not the glyph, {t}");
}

#[test]
fn a_pill_grows_with_its_text() {
    assert!(pill_size("123 mm", 1.).x > pill_size("4 mm", 1.).x);
    assert_eq!(pill_size("4 mm", 1.).y, pill_size("fx: 40.5 mm", 1.).y);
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

#[test]
fn an_angle_draws_fc1s_arc_with_arrowheads_between_the_lines() {
    let s1 = [d(0., 0.), d(10., 0.)];
    let s2 = [d(0., 0.), d(0., 10.)];
    let look = Look::Angle { s1, s2, rays: None };
    let drawn = draw(&dim(d(0., 0.), d(0., 0.), look), 0.1, 0.);
    assert!(near(drawn.label, d(2.5, 2.5)));
    let r = drawn.label.length();
    let arc: Vec<_> =
        drawn.lines.iter().filter(|(a, b)| (a.length() - r).abs() < 1e-9 && (b.length() - r).abs() < 1e-9).collect();
    assert!(arc.len() >= 2);
    assert!(near(arc[0].0, d(r, 0.)));
    assert!(near(arc.last().unwrap().1, d(0., r)));
    assert_eq!(drawn.lines.len(), arc.len() + 4);
}

#[test]
fn the_rays_pick_the_wedge_and_a_short_line_gets_an_extension() {
    let s1 = [d(0., 0.), d(1., 0.)];
    let s2 = [d(0., 0.), d(0., 1.)];
    let (from, sweep) = super::annot::wedge_rays(s1, s2, Some([-1, 1]));
    assert!(near(from, d(-1., 0.)));
    assert!((sweep - 1.5 * std::f64::consts::PI).abs() < 1e-9);
    let lines = super::annot::angle_arc(s1, s2, None, d(3., 4.), 0.1);
    assert!(lines.iter().any(|&(a, b)| near(a, d(1., 0.)) && near(b, d(5., 0.))));
    assert!(super::annot::crossing(s1, [d(0., 1.), d(1., 1.)]).is_none());
}

#[test]
fn a_label_off_the_view_is_clamped_inside_with_a_leader_back_to_its_spot() {
    let half = d(20., 10.);
    let (lo, hi) = (d(0., 0.), d(400., 300.));
    let none = Cards::default();
    assert_eq!(clamp_label(d(200., 150.), half, lo, hi, &none, 6.), d(200., 150.));
    let c = clamp_label(d(-50., 320.), half, lo, hi, &none, 6.);
    assert_eq!(c, d(26., 284.));
    let (from, to) = leader(c, half, d(-50., 320.)).expect("a leader");
    assert_eq!(to, d(-50., 320.));
    assert!((from.x - 6.).abs() < 1e-9);
    assert_eq!(leader(c, half, c + d(5., 0.)), None);
    assert_eq!(clamp_label(d(0., 0.), half, lo, d(30., 300.), &none, 6.).x, 26.);
}

#[test]
fn held_labels_line_up_along_their_edge_then_wrap_inward() {
    let half = d(20., 10.);
    let held = d(380., 100.);
    let spot = d(450., 100.);
    assert_eq!(line_up(held, half, spot, &[], 6.), held);
    let one = Rect { c: held, half };
    let c = line_up(held, half, spot, &[one], 6.);
    assert_eq!(c.x, 380.);
    assert!((c.y - 100.).abs() >= 20.);
    let column: Vec<Rect> = (0..20).map(|k| Rect { c: d(380., k as f64 * 20.), half }).collect();
    assert_eq!(line_up(held, half, spot, &column, 6.), d(334., 100.));
    let corner = d(380., 284.);
    let row: Vec<Rect> = (0..20).map(|k| Rect { c: d(k as f64 * 40., 284.), half }).collect();
    assert_eq!(line_up(corner, half, d(450., 330.), &row, 6.), d(380., 258.));
}

#[test]
fn a_stored_placement_moves_the_label_as_fc1_reads_it() {
    let mut x = dim(d(0., 0.), d(40., 0.), Look::Linear { normal: d(0., 1.) });
    x.place = Some(d(7., -5.));
    let drawn = draw(&x, 0.1, 0.);
    assert!(near(drawn.label, d(20., -5.)));
    assert!(near(super::annot::shown_place(&x, 0.1), d(0., -5.)));
    x.place = Some(d(0., 0.5));
    assert!(near(draw(&x, 0.1, 0.).label, d(20., 1.8)));
    let mut r = dim(d(0., 0.), d(3., 4.), Look::Radius);
    r.place = Some(d(0., 8.));
    let drawn = draw(&r, 0.1, 0.);
    assert!(near(drawn.label, d(0., 8.)));
    assert!(near(drawn.lines[0].1, d(0., 8.)));
    let mut dia = dim(d(-5., 0.), d(5., 0.), Look::Diameter);
    dia.place = Some(d(0., 3.));
    let drawn = draw(&dia, 0.1, 0.);
    assert!(near(drawn.label, d(0., 3.)));
    assert!(near(drawn.lines[0].0, d(0., -5.)));
    let unplaced = dim(d(-5., 0.), d(5., 0.), Look::Diameter);
    assert!(near(super::annot::shown_place(&unplaced, 0.1), d(0., 2.)));
}

#[test]
fn a_polygon_radius_runs_to_its_vertex_without_an_arrowhead() {
    let mut p = dim(d(0., 0.), d(10., 0.), Look::Spoke);
    let drawn = draw(&p, 0.1, 0.);
    assert_eq!(drawn.lines, vec![(d(0., 0.), d(10., 0.))]);
    assert!(near(drawn.label, d(6., 0.)));
    p.place = Some(d(14., 3.));
    let drawn = draw(&p, 0.1, 0.);
    assert!(near(drawn.label, d(14., 0.)));
    assert_eq!(drawn.lines, vec![(d(0., 0.), d(14., 0.))]);
}

#[test]
fn an_angle_on_a_collapsed_line_draws_no_arc() {
    let s1 = [d(0., 0.), d(10., 0.)];
    let dot = [d(5., 5.), d(5., 5.)];
    assert!(super::annot::crossing(s1, dot).is_none());
    assert!(super::annot::angle_arc(s1, dot, None, d(3., 3.), 0.1).is_empty());
}

#[test]
fn a_label_keeps_clear_of_the_cards_in_its_row_only() {
    let half = d(20., 10.);
    let (lo, hi) = (d(0., 0.), d(800., 600.));
    let cards = Cards { left: vec![(d(10., 10.), d(300., 200.))], right: vec![(d(600., 10.), d(790., 100.))] };
    assert_eq!(clamp_label(d(100., 150.), half, lo, hi, &cards, 6.), d(326., 150.));
    assert_eq!(clamp_label(d(100., 400.), half, lo, hi, &cards, 6.), d(100., 400.));
    assert_eq!(clamp_label(d(700., 50.), half, lo, hi, &cards, 6.), d(574., 50.));
    assert_eq!(clamp_label(d(700., 300.), half, lo, hi, &cards, 6.), d(700., 300.));
}
