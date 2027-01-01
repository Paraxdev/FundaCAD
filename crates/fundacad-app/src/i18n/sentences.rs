//! What the engine and the core say in English, found by its shape and said by the catalog. They keep their own wording
//! for assistants and the command line.

use super::{decimal_mark, t_with, Arg};

/// A sentence with `{name}` where its values stand, and the line that says the same with those values.
pub type Known = (&'static str, &'static str);

const PARAMETERS: [Known; 28] = [
    ("names are letters, digits and _", "field.problem.nameChars"),
    ("\"{name}\" is a reserved name", "field.problem.reservedName"),
    ("\"{name}\" already exists", "field.problem.nameTaken"),
    ("dN names are reserved for model parameters", "field.problem.modelNames"),
    ("\"{name}\" is referenced by: {refs}", "params.referencedBy"),
    ("no parameter named \"{name}\"", "field.problem.noParameterNamed"),
    ("no parameter \"{name}\"", "field.problem.noParameterNamed"),
    ("its dimension or feature no longer exists", "field.problem.targetGone"),
    ("unknown parameter \"{name}\"", "field.problem.unknownName"),
    ("\"{name}\" cannot reference itself", "field.problem.selfReference"),
    ("circular reference: {chain}", "field.problem.circularVia"),
    ("circular reference", "field.problem.circular"),
    ("this field is unitless, write a plain number", "field.problem.unitless"),
    ("does not evaluate to a finite number", "field.problem.noFiniteValue"),
    ("invalid number \"{number}\"", "field.problem.invalidNumber"),
    ("qualified names ('.') are not supported", "expr.qualifiedName"),
    ("empty expression", "expr.empty"),
    ("comparisons do not chain, join them with &&", "expr.unchained"),
    ("unexpected end of expression", "expr.unexpectedEnd"),
    ("missing \")\" in {name}(…)", "expr.missingParenIn"),
    ("missing \")\"", "expr.missingParen"),
    ("expression is longer than {max} characters", "expr.tooLong"),
    ("expression nests deeper than {max} levels", "expr.tooDeep"),
    ("unknown function \"{name}\"", "expr.unknownFunction"),
    ("{name}() is not supported yet", "expr.notYet"),
    ("unexpected character \",\"", "expr.commaInCall"),
    ("unexpected character \"{char}\"", "expr.unexpectedCharacter"),
    ("unexpected \"{token}\"", "expr.unexpected"),
];

/// Where `text` stands in `rest`. The last words of a shape close the message or a sentence of it, so the dot of a
/// number before them does not end them early.
fn place(rest: &str, text: &str, last: bool) -> Option<usize> {
    let closes = |at: usize| rest[at + text.len()..].chars().next().is_none_or(char::is_whitespace);
    rest.match_indices(text).map(|(at, _)| at).find(|&at| last && closes(at)).or_else(|| rest.find(text))
}

/// The values at the holes of `shape` where it stands in `message`. `{_}` takes a value that is not said, and a hole
/// at either end takes the rest.
fn values<'a>(shape: &'static str, message: &'a str) -> Option<Vec<(&'static str, &'a str)>> {
    let mut out = Vec::new();
    let (mut hole, mut rest, mut first) = (None, message, true);
    for part in shape.split_inclusive('}') {
        let (text, next) = match part.strip_suffix('}').and_then(|p| p.rsplit_once('{')) {
            Some((text, name)) => (text, Some(name)),
            None => (part, None),
        };
        if !text.is_empty() || first {
            let at = place(rest, text, next.is_none())?;
            if let Some(name) = hole.take() {
                out.push((name, &rest[..at]));
            }
            rest = &rest[at + text.len()..];
        }
        (hole, first) = (next, false);
    }
    out.extend(hole.map(|name| (name, rest)));
    out.retain(|(name, _)| *name != "_");
    Some(out)
}

/// A number the engine wrote, with the decimal mark of the language.
pub fn marked(value: &str) -> String {
    let number = value.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '('));
    if number {
        value.replace('.', &decimal_mark().to_string())
    } else {
        value.to_owned()
    }
}

type Found<'a> = (&'static str, &'static str, Vec<(&'static str, &'a str)>);

/// The first line of `table` whose sentence stands in `message`: its sentence, its key and the values.
pub fn found<'a>(table: &[Known], message: &'a str) -> Option<Found<'a>> {
    table.iter().find_map(|&(shape, key)| Some((shape, key, values(shape, message)?)))
}

pub fn said(table: &[Known], message: &str) -> Option<String> {
    let (_, key, values) = found(table, message)?;
    let args: Vec<(&str, Arg)> = values.into_iter().map(|(name, v)| (name, marked(v).into())).collect();
    Some(t_with(key, &args))
}

/// Why the core refuses a parameter's name, expression or removal.
pub fn parameter_problem(message: String) -> String {
    said(&PARAMETERS, &message).or_else(|| arity(&message)).unwrap_or(message)
}

fn arity(message: &str) -> Option<String> {
    let (name, rest) = message.split_once("() takes ")?;
    let count = rest.split_once(" argument")?.0;
    let (form, lo, hi) = match (count.strip_prefix("at least "), count.split_once(", ")) {
        (Some(lo), _) => ("atLeast", lo, lo),
        (_, Some((lo, hi))) => ("range", lo, hi),
        _ => (if count == "1" { "one" } else { "other" }, count, count),
    };
    Some(t_with("expr.arity", &[("name", name.into()), ("form", form.into()), ("lo", lo.into()), ("hi", hi.into())]))
}

#[cfg(test)]
#[path = "sentences_tests.rs"]
mod tests;
