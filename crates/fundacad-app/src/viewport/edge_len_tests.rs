use serde_json::json;

use super::{typable, value_of};
use crate::inspector::Kind;

#[test]
fn a_number_opens_the_box_and_a_letter_does_not() {
    for c in "05.,=".chars() {
        assert!(typable(c, false), "{c}");
    }
    for c in "wm-+ (".chars() {
        assert!(!typable(c, false), "{c}");
        assert!(typable(c, true), "{c}");
    }
    assert!(!typable('\n', true));
}

#[test]
fn units_arithmetic_and_parameters_are_read() {
    crate::settings::write("unit", &"mm");
    let doc = json!({"parameters": {"wall": 2.5}, "features": []}).as_object().unwrap().clone();
    let read = |t: &str| value_of(t, Kind::Length, Some(&doc));
    for (typed, want) in [
        ("5", 5.0),
        ("5 millimeters", 5.0),
        ("5mm", 5.0),
        ("1 in", 25.4),
        ("=3*4", 12.0),
        ("=wall*2", 5.0),
        ("wall + 1", 3.5),
    ] {
        let got = read(typed).unwrap_or_else(|e| panic!("{typed}: {e}"));
        assert!((got - want).abs() < 1e-9, "{typed} is {got}");
    }
    for typed in ["", "=", "5 bananas", "gap", "1/0"] {
        assert!(read(typed).is_err(), "{typed}");
    }
    crate::settings::write("unit", &"in");
    for (typed, want) in [
        ("2", 50.8),
        ("1+1", 50.8),
        ("=1+1", 50.8),
        ("2*3", 152.4),
        ("1/2", 12.7),
        ("1 1/2", 38.1),
        ("10mm", 10.0),
        ("=wall", 2.5),
        ("wall*2", 5.0),
        ("wall+1", 27.9),
    ] {
        let got = read(typed).unwrap_or_else(|e| panic!("{typed}: {e}"));
        assert!((got - want).abs() < 1e-9, "{typed} is {got} mm");
    }
    assert!((value_of("30", Kind::Angle, None).unwrap() - 30.0).abs() < 1e-9);
    crate::settings::write("unit", &"mm");
}
