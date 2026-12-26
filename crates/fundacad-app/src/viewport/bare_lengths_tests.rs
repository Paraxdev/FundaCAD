use fundacad_core::params::{eval_node, parse_expr};

#[test]
fn a_bare_length_in_arithmetic_is_in_the_unit_shown_and_a_factor_is_not() {
    let values = [("w", 10.0), ("n", 3.0)];
    for (typed, want) in [
        ("1 + 1", 50.8),
        ("2 * 3", 152.4),
        ("-(1 - 3)", 50.8),
        ("w", 10.0),
        ("w * 2", 20.0),
        ("w + 1", 35.4),
        ("1in + 1", 50.8),
        ("10mm + 1", 35.4),
        ("n", 76.2),
        ("n * w", 30.0),
        ("w / 2 + 1", 30.4),
        ("w / 5mm", 50.8),
        ("(1 + 1) / 4", 12.7),
        ("max(w; 1)", 25.4),
        ("if(w > 1; 1; w)", 10.0),
        ("if(n > 1; 1; w)", 25.4),
        ("sin(30) * 2", 25.4),
        ("abs(0 - w)", 10.0),
        ("w ^ 1 + 1", 35.4),
    ] {
        let e = super::in_mm(parse_expr(typed).unwrap(), 25.4, &|name| name == "w");
        let got = eval_node(&e, &values[..]).unwrap();
        assert!((got - want).abs() < 1e-9, "{typed} is {got}, not {want}");
    }
}
