use super::{field_live, same_setup, shown_num, typed_num, Key, Setup};

#[test]
fn a_number_field_reads_the_language_decimal_mark_and_refuses_the_rest() {
    assert_eq!(typed_num(" 1,5 ", ','), 1.5);
    assert_eq!(typed_num("-2.5", '.'), -2.5);
    assert!(typed_num("", '.').is_nan());
    assert!(typed_num("abc", '.').is_nan());
    assert!(typed_num("inf", '.').is_nan());
    assert_eq!(shown_num(0.35, ','), "0,35");
    assert_eq!(shown_num(f64::NAN, '.'), "");
}

#[test]
fn a_removed_load_takes_its_fields_with_it() {
    let mut s = Setup::new(Some("body1".into()));
    s.add_load();
    assert!(field_live(&Key::Force(2), &s));
    s.remove_load(2);
    assert!(!field_live(&Key::Force(2), &s));
    assert!(!field_live(&Key::Custom(2, 1), &s));
    assert!(field_live(&Key::Force(1), &s));
    assert!(field_live(&Key::E, &s));
}

#[test]
fn a_blank_field_the_run_did_not_need_is_no_change() {
    let mut a = Setup::new(Some("body1".into()));
    a.custom.e = f64::NAN;
    let mut b = a.clone();
    assert!(same_setup(&a, &b));
    b.loads[0].force = 50.;
    assert!(!same_setup(&a, &b));
}
