use super::{rows, toggle, untotal, KEY};
use crate::document::Target;
use crate::inspector::{Kind, NumRow, Row, Rule};

fn distance(d: f64) -> Vec<Row> {
    vec![Row::Number(NumRow {
        field: "distance".into(),
        label: "D".into(),
        kind: Kind::Length,
        rule: Rule::default(),
        value: Some(d),
        expr: None,
        target: Some(Target::Field { feature: "of1".into(), key: "distance".into() }),
    })]
}

fn shown(r: &[Row]) -> (Option<f64>, String) {
    let Row::Number(n) = &r[0] else { panic!() };
    (n.value, n.target.as_ref().unwrap().key())
}

#[test]
fn total_shows_and_takes_the_whole_thickness() {
    let mut r = distance(1.5);
    rows(&mut r, "of1", Some(4.0));
    assert_eq!(shown(&r), (Some(1.5), "f:of1:distance".into()));
    toggle();
    let mut r = distance(1.5);
    rows(&mut r, "of1", Some(4.0));
    assert_eq!(shown(&r), (Some(5.5), format!("f:of1:{KEY}")));
    let mut r = distance(1.5);
    rows(&mut r, "of1", None);
    assert_eq!(shown(&r).0, Some(1.5));
    toggle();
    let total = Target::Field { feature: "of1".into(), key: KEY.into() };
    let (t, d) = untotal(total, 3.2, Some(4.0));
    assert_eq!((t.key(), d), ("f:of1:distance".into(), -0.8));
    let plain = Target::Field { feature: "of1".into(), key: "distance".into() };
    assert_eq!(untotal(plain, 3.2, Some(4.0)).1, 3.2);
}
