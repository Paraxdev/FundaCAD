use super::*;

#[test]
fn three_positive_factor_rows_that_route_to_their_axis() {
    let r = rows("f2", [2.0, 1.0, 0.5]);
    assert_eq!(r.len(), 3);
    let Row::Number(z) = &r[2] else { panic!("a number row") };
    assert_eq!(z.value, Some(0.5));
    assert!(z.rule.positive);
    assert_eq!(z.kind, Kind::Count);
    assert_eq!(axis_of(z.target.as_ref().unwrap()), Some(2));
    assert_eq!(axis_of(&Target::Field { feature: "f2".into(), key: "dx".into() }), None);
    assert_eq!(axis_of(&Target::Def("w".into())), None);
}

#[test]
fn the_factor_texts_are_keyed_as_the_rows_take_typing() {
    let r = rows("f2", [2.0, 1.0, 0.5]);
    let t = texts("f2", [2.0, 1.0, 0.5]);
    for (row, (key, text)) in r.iter().zip(&t) {
        let Row::Number(n) = row else { panic!("a number row") };
        assert_eq!(&n.target.as_ref().unwrap().key(), key);
        let shown = crate::i18n::show_stored(
            &super::super::history::format_value(n.value.unwrap()),
            crate::i18n::decimal_mark(),
        );
        assert_eq!(&shown, text);
    }
    assert_eq!(t[0].0, "f:f2:scale.sx");
}
