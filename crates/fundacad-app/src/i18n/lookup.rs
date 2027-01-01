//! From a message back to its line in the language file, for a report that must not carry what the line was filled with.

use super::format::Node;
use super::{compiled, current, english_table};

/// A line with fewer letters of its own matches about anything.
const LEAST: usize = 3;
/// The same for a line with placeholders at both ends, as "{a} and {b}".
const LEAST_LOOSE: usize = 8;

/// The key and the English line, placeholders and all, that `text` was made from. None for a text no line gives.
pub fn template_of(text: &str) -> Option<(&'static str, &'static str)> {
    let now = current();
    let best = english_table()
        .iter()
        .filter_map(|(key, english)| {
            let own = [now.drop_in.get(key), now.shipped.and_then(|s| s.get(key)), Some(english)];
            let letters = own.into_iter().flatten().filter_map(|line| fits(&compiled(line)?, text)).max()?;
            Some((letters, std::cmp::Reverse(key.as_str()), english.as_str()))
        })
        .max()?;
    Some((best.1 .0, best.2))
}

/// How many letters of `text` are the line's own, None when the line cannot have given it.
fn fits(nodes: &[Node], text: &str) -> Option<usize> {
    let mut rest = text;
    let mut open = false;
    let mut letters = 0;
    for (i, node) in nodes.iter().enumerate() {
        let Node::Text(own) = node else {
            open = true;
            continue;
        };
        let at = match (open, i + 1 == nodes.len()) {
            (false, _) => rest.starts_with(own.as_str()).then_some(0)?,
            (true, true) => rest.ends_with(own.as_str()).then(|| rest.len() - own.len())?,
            (true, false) => rest.find(own.as_str())?,
        };
        rest = &rest[at + own.len()..];
        open = false;
        letters += own.chars().filter(|c| c.is_alphabetic()).count();
    }
    let loose = open && matches!(nodes.first(), Some(n) if !matches!(n, Node::Text(_)));
    let least = if loose { LEAST_LOOSE } else { LEAST };
    ((open || rest.is_empty()) && letters >= least).then_some(letters)
}
