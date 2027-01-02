//! FundaCAD 1's units in full: a screen reader hears "25 millimeters", not "25 mm".

#[cfg(test)]
#[path = "spoken_units_tests.rs"]
mod tests;

use super::units::{self, Unit};
use crate::i18n::tr;

pub const KEY: &str = "a11y.unitsInFull";

pub fn on() -> bool {
    crate::settings::read(KEY).unwrap_or(true)
}

/// `text` as a screen reader should say it.
pub fn say(text: &str) -> String {
    match on() {
        true => in_full(text, units::current()),
        false => text.to_owned(),
    }
}

/// The unit `text` starts with, its dimension and how long it is written. "in" is also a word, so it counts only
/// where inches are `shown`.
fn unit_at(text: &str, shown: Unit) -> Option<(Unit, usize, usize)> {
    let unit = Unit::ALL.into_iter().find(|u| text.starts_with(u.id()) && (*u != Unit::In || shown == Unit::In))?;
    let rest = &text[unit.id().len()..];
    let (dimension, mark) = match rest.chars().next() {
        Some('²') => (2, '²'.len_utf8()),
        Some('³') => (3, '³'.len_utf8()),
        _ => (1, 0),
    };
    let ends = !rest[mark..].starts_with(|c: char| c.is_alphanumeric() || c == '/');
    ends.then_some((unit, dimension, unit.id().len() + mark))
}

fn in_full(text: &str, shown: Unit) -> String {
    let (mut out, mut rest) = (String::with_capacity(text.len()), text);
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        let number = &rest[at..];
        let end = number.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',' | '/')).unwrap_or(number.len());
        let gap = number[end..].chars().next().filter(|c| c.is_whitespace()).map_or(0, char::len_utf8);
        let inside = rest[..at].ends_with(|c: char| c.is_alphanumeric());
        let after = &number[end + gap..];
        // "3 in Parts" counts, "3 in" and "1.57 in wide" measure.
        let counts =
            after.strip_prefix("in ").is_some_and(|a| a.starts_with(char::is_alphabetic) && !a.starts_with("x "))
                && number[..end].bytes().all(|b| b.is_ascii_digit());
        let unit = unit_at(after, shown).filter(|_| !inside && !counts);
        let Some((unit, dimension, long)) = unit else {
            out.push_str(&rest[..at + end]);
            rest = &number[end..];
            continue;
        };
        let amount = &number[..end];
        let n = amount.replace(',', ".").parse::<f64>().unwrap_or(2.);
        out.push_str(&rest[..at]);
        out.push_str(&match dimension {
            1 => tr!("units.spoken.length", unit = unit.id(), amount = amount, n = n),
            2 => tr!("units.spoken.area", unit = unit.id(), amount = amount, n = n),
            _ => tr!("units.spoken.volume", unit = unit.id(), amount = amount, n = n),
        });
        rest = &number[end + gap + long..];
    }
    out + rest
}
