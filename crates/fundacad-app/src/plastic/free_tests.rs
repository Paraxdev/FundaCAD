use serde_json::json;

use super::*;

fn doc(defs: Value) -> Doc {
    let mut d = Doc::new();
    d.insert("paramDefs".into(), defs);
    fundacad_core::params::edit::recompute(&mut d);
    d
}

fn mm(expr: &str) -> Value {
    json!({"expr": expr, "value": 0, "unit": "mm"})
}

#[test]
fn leaves_are_the_plain_parameters_behind_any_expression() {
    let d = doc(json!({"w": mm("10"), "half": mm("w / 2"), "gap": mm("3"), "x": mm("half + gap * 2 + pi")}));
    let defs = d["paramDefs"].as_object().unwrap();
    assert_eq!(leaves(defs, "half + gap * 2 + pi"), ["w", "gap"]);
    assert_eq!(leaves(defs, "w + w"), ["w"]);
    assert!(leaves(defs, "12").is_empty());
}

#[test]
fn one_free_variable_drives_alone() {
    let d = doc(json!({"w": mm("10"), "d1": mm("w / 2 + 4")}));
    assert_eq!(
        driver(&d, "d1", "w / 2 + 4"),
        Ok(Driver::Free { name: "w".into(), target: "d1".into(), choices: Vec::new() })
    );
}

#[test]
fn two_free_variables_ask() {
    let d = doc(json!({"a": mm("10"), "b": mm("2"), "d1": mm("a + 3 * b")}));
    let Ok(Driver::Free { choices, name, .. }) = driver(&d, "d1", "a + 3 * b") else { panic!() };
    assert_eq!((name.as_str(), choices), ("a", vec!["a".to_string(), "b".to_string()]));
}

#[test]
fn a_variable_the_expression_ignores_is_no_choice() {
    let d = doc(json!({"a": mm("10"), "b": mm("2"), "d1": mm("a + b * 0")}));
    assert_eq!(
        driver(&d, "d1", "a + b * 0"),
        Ok(Driver::Free { name: "a".into(), target: "d1".into(), choices: Vec::new() })
    );
    let fixed = doc(json!({"d1": mm("4 * 3")}));
    assert!(driver(&fixed, "d1", "4 * 3").is_err());
}

#[test]
fn solving_inverts_a_linear_and_a_curved_expression() {
    let d = doc(json!({"w": mm("10"), "d1": mm("w / 2 + 4")}));
    assert_eq!(solve(&d, "d1", "w", 15.0), Ok(22.0));
    let d = doc(json!({"r": mm("3"), "area": mm("r * r")}));
    assert_eq!(solve(&d, "area", "r", 25.0), Ok(5.0));
    let d = doc(json!({"r": mm("3"), "flat": mm("min(r, 1)")}));
    assert!(solve(&d, "flat", "r", 5.0).is_err());
}

#[test]
fn solving_through_a_middle_parameter() {
    let d = doc(json!({"base": mm("8"), "w": mm("base + 2"), "d1": mm("w * 3")}));
    assert_eq!(solve(&d, "d1", "base", 36.0), Ok(10.0));
}
