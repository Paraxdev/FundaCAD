use super::{label, rows, unsize, KEY};
use crate::document::Target;
use crate::inspector::{Kind, NumRow, Row, Rule};
use crate::viewport::RoundSize;

fn row(id: &str, d: f64, expr: Option<&str>) -> Row {
    Row::Number(NumRow {
        field: "distance".into(),
        label: "D".into(),
        kind: Kind::Length,
        rule: Rule::default(),
        value: Some(d),
        expr: expr.map(Into::into),
        target: expr.is_none().then(|| Target::Field { feature: id.into(), key: "distance".into() }),
    })
}

fn size(base: f64, solid_inside: bool, full: bool) -> Option<RoundSize> {
    Some(RoundSize { base, solid_inside, full })
}

fn diameter(id: &str, value: f64) -> Row {
    Row::Number(NumRow {
        field: "distance".into(),
        label: crate::i18n::t("field.diameter"),
        kind: Kind::Length,
        rule: Rule { positive: true, ..Rule::default() },
        value: Some(value),
        expr: None,
        target: Some(Target::Field { feature: id.into(), key: KEY.into() }),
    })
}

fn rewritten(id: &str, d: f64, s: Option<RoundSize>) -> Vec<Row> {
    let mut r = vec![row(id, d, None)];
    rows(&mut r, id, s);
    r
}

#[test]
fn a_full_shaft_shows_its_diameter_grown_by_the_distance() {
    assert_eq!(rewritten("pp1", 0.5, size(3.25, true, true)), vec![diameter("pp1", 7.5)]);
}

#[test]
fn a_full_bore_shows_its_diameter_shrunk_by_the_distance() {
    assert_eq!(rewritten("pp1", 0.75, size(4.25, false, true)), vec![diameter("pp1", 7.0)]);
}

#[test]
fn a_partial_arc_a_bound_row_and_no_round_keep_the_distance() {
    assert_eq!(rewritten("pp1", 0.5, size(3.25, true, false)), vec![row("pp1", 0.5, None)]);
    assert_eq!(rewritten("pp1", 0.5, None), vec![row("pp1", 0.5, None)]);
    let mut r = vec![row("pp1", 0.5, Some("t * 2"))];
    rows(&mut r, "pp1", size(3.25, true, true));
    assert_eq!(r, vec![row("pp1", 0.5, Some("t * 2"))]);
}

#[test]
fn only_a_diameter_goes_by_its_own_name_in_a_tools_popup() {
    let named = |r: Vec<Row>| match &r[0] {
        Row::Number(n) => label(n).map(str::to_owned),
        _ => None,
    };
    assert_eq!(named(rewritten("pp1", 0.5, size(3.25, true, true))), Some(crate::i18n::t("field.diameter")));
    assert_eq!(named(rewritten("pp1", 0.5, None)), None);
}

#[test]
fn only_the_distance_row_is_rewritten() {
    let mut other = row("pp1", 0.5, None);
    if let Row::Number(n) = &mut other {
        n.field = "taper".into();
        n.target = Some(Target::Field { feature: "pp1".into(), key: "taper".into() });
    }
    let mut r = vec![other.clone(), row("pp1", -1.25, None)];
    rows(&mut r, "pp1", size(6.0, true, true));
    assert_eq!(r, vec![other, diameter("pp1", 9.5)]);
}

#[test]
fn a_typed_diameter_becomes_the_distance_that_makes_it() {
    let field = |key: &str| Target::Field { feature: "pp1".into(), key: key.into() };
    assert_eq!(unsize(field(KEY), 12.0, size(5.0, true, true)), (field("distance"), 1.0));
    assert_eq!(unsize(field(KEY), 12.0, size(5.0, false, true)), (field("distance"), -1.0));
    assert_eq!(unsize(field(KEY), 7.1, size(3.7, true, true)), (field("distance"), -0.15));
    assert_eq!(unsize(field("distance"), 12.0, size(5.0, true, true)), (field("distance"), 12.0));
    assert_eq!(unsize(field(KEY), 12.0, None), (field(KEY), 12.0));
}

#[test]
fn a_second_run_after_the_first_leaks_nothing() {
    assert_eq!(rewritten("pp1", 0.5, size(3.25, true, true)), vec![diameter("pp1", 7.5)]);
    assert_eq!(rewritten("pp2", 2.0, size(10.0, false, true)), vec![diameter("pp2", 16.0)]);
    assert_eq!(rewritten("pp3", 2.0, size(10.0, false, false)), vec![row("pp3", 2.0, None)]);
}
