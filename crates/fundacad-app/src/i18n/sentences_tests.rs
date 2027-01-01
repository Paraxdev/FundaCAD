use super::{parameter_problem, said, PARAMETERS};
use crate::i18n::{speak, t};

#[test]
fn a_sentence_keeps_its_values_in_another_language() {
    speak("de");
    let table = [("{missed} of {total} copies miss", "tool.refused.copiesMiss")];
    let german = "3 von 12 Kopien verfehlen den Körper und ändern nichts";
    assert_eq!(said(&table, "3 of 12 copies miss Body 1, Body 2, check the spacing").as_deref(), Some(german));
    assert_eq!(said(&table, "3 copies miss"), None);
}

/// The core's own refusals, so a sentence reworded there shows up here.
#[test]
fn the_cores_refusals_of_a_parameter_are_said_in_german() {
    speak("de");
    let mut doc = fundacad_client::Doc::new();
    let edit = fundacad_core::params::edit::add_param;
    edit(&mut doc, "width", "20", "mm").unwrap();
    edit(&mut doc, "half", "width / 2", "mm").unwrap();
    let mut said = Vec::new();
    for (name, expr) in [("2x", "1"), ("sin", "1"), ("width", "1"), ("d4", "1")] {
        said.push(edit(&mut doc, name, expr, "mm").unwrap_err());
    }
    said.push(fundacad_core::params::edit::delete_param(&mut doc, "width").unwrap_err());
    for expr in
        ["depth + 1", "width +", "width $ 2", "min(1,2)", "(1 + 2", "nope(2)", "sin(1; 2)", "min()", "1 < 2 < 3", ""]
    {
        said.push(fundacad_core::params::edit::check_expr(&doc, None, expr).unwrap_err());
    }
    for english in said {
        let german = parameter_problem(english.clone());
        assert_ne!(german, english, "no line for it");
        assert!(!german.contains("undefined"), "{german}");
    }
    assert_eq!(parameter_problem("unknown parameter \"depth\"".into()), "„depth“ ist keine Zahl und kein Parameter");
    for (_, key) in PARAMETERS {
        assert_ne!(t(key), key);
    }
}
