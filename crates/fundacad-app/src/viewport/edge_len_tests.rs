use serde_json::json;

use super::{told_apart, typable, value_of};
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
fn two_sizes_never_read_the_same() {
    for (unit, got, wanted, says) in [
        ("mm", 21.0, 21.002, ["21 mm", "21.002 mm"]),
        ("mm", 20.0, 30.0, ["20 mm", "30 mm"]),
        ("mm", 5.0, 5.0012, ["5 mm", "5.001 mm"]),
        ("in", 25.402, 25.4, ["1.0001 in", "1 in"]),
        ("in", 25.4, 26.0, ["1 in", "1.024 in"]),
    ] {
        crate::settings::write("unit", &unit);
        assert_eq!(told_apart(got, wanted), says);
    }
    crate::settings::write("unit", &"mm");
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
    for typed in ["30deg", "wall*wall"] {
        assert_eq!(read(typed).is_err(), typed == "30deg", "{typed}");
    }
    let mm = json!({"unit": "mm", "expr": "2.5", "value": 2.5});
    let defined = json!({"parameters": {"wall": 2.5}, "paramDefs": {"wall": mm}, "features": []});
    for typed in ["wall*wall", "wall*2mm", "1/wall"] {
        assert!(value_of(typed, Kind::Length, defined.as_object()).is_err(), "{typed} is no length");
    }
    assert!((value_of("wall*2mm/wall", Kind::Length, defined.as_object()).unwrap() - 2.0).abs() < 1e-9);
    crate::settings::write("unit", &"in");
    for (typed, want) in [
        ("wall*wall/wall", 2.5),
        ("sqrt((3in)^2+4^2)", 127.0),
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
