use fundacad_core::params::{eval_node, parse_expr};

use super::{Reader, ANGLE, LENGTH, PLAIN};

/// `typed` in mm, with w 2 in, h 1 in, d 4 in, the count n 3 and the angle t 30.
fn read(typed: &str, bare: f64) -> Option<f64> {
    let values = [("w", 50.8), ("h", 25.4), ("d", 101.6), ("n", 3.0), ("t", 30.0)];
    let dim = |name: &str| match name {
        "n" | "PI" => PLAIN,
        "t" => ANGLE,
        _ => LENGTH,
    };
    let value = |e: &_| eval_node(e, &values[..]).ok();
    let e = Reader { bare, dim: &dim, value: &value }.in_mm(parse_expr(typed).unwrap())?;
    value(&e)
}

fn gives(cases: &[(&str, f64)]) {
    for (typed, inches) in cases {
        let got = read(typed, 25.4).unwrap_or_else(|| panic!("{typed} was refused"));
        assert!((got - inches * 25.4).abs() < 1e-9, "{typed} is {} in, not {inches}", got / 25.4);
    }
}

#[test]
fn a_bare_length_in_arithmetic_is_in_the_unit_shown_and_a_factor_is_not() {
    gives(&[
        ("1 + 1", 2.0),
        ("2 * 3", 6.0),
        ("-(1 - 3)", 2.0),
        ("w", 2.0),
        ("w * 2", 4.0),
        ("w + 1", 3.0),
        ("1in + 1", 2.0),
        ("50.8mm + 1", 3.0),
        ("n", 3.0),
        ("n * w", 6.0),
        ("w / 2 + 1", 2.0),
        ("w / 1in", 2.0),
        ("(1 + 1) / 4", 0.5),
        ("max(w; 3)", 3.0),
        ("if(w > 1; 1; w)", 1.0),
        ("if(w > 3; 1; w)", 2.0),
        ("sin(30) * 2", 1.0),
        ("w * sin(t)", 1.0),
        ("abs(0 - w)", 2.0),
        ("w ^ 1 + 1", 3.0),
        ("t / 360 * PI * w", std::f64::consts::PI / 6.0),
    ]);
}

#[test]
fn lengths_multiplied_and_divided_keep_their_power() {
    gives(&[
        ("w * h / d", 0.5),
        ("w * h / w", 1.0),
        ("w ^ 2 / h", 4.0),
        ("w ^ 2 / h + 1", 5.0),
        ("w ^ (1 + 1) / h", 4.0),
        ("w * h / d / h", 0.5),
        ("w / d * h", 0.5),
        ("w * (h / d)", 0.5),
        ("sqrt(w ^ 2 + 1)", 5f64.sqrt()),
        ("sqrt(w * w + 1)", 5f64.sqrt()),
        ("sqrt((3in) ^ 2 + 4 ^ 2)", 5.0),
        ("sqrt(3 ^ 2 + 4 ^ 2)", 5.0),
        ("sqrt(w ^ 2 + h ^ 2)", 5f64.sqrt()),
        ("sqrt(w * h * 2)", 2.0),
        ("(w * h * d) ^ (1 / 3)", 2.0),
    ]);
}

#[test]
fn what_is_no_length_is_refused() {
    let areas = ["w * d / 4", "w * h", "w ^ 2", "1 / w", "sqrt(w)", "w * h + 1", "w + w * h", "max(w; w * h)", "2 ^ w"];
    let angles = ["30deg", "30deg + 1", "t", "t * 2", "atan(1)", "w + 30deg", "0.5rad"];
    for typed in areas.into_iter().chain(angles) {
        assert_eq!((read(typed, 25.4), read(typed, 1.0)), (None, None), "{typed}");
    }
}
