//! What a problem report never says: where the person's files are, what they are called and what the person named.
//! Hides rather too much, since nobody can take a posted report back.

#[cfg(test)]
#[path = "scrub_tests.rs"]
mod tests;

use serde_json::{Map, Value};

const PATH: &str = "[PATH]";
const FILE: &str = "[FILE]";
const NAME: &str = "[NAME]";
/// Shorter names are found in every other word.
const SHORTEST: usize = 3;
/// What the app opens, writes and takes in.
const EXTENSIONS: [&str; 31] = [
    "funda", "fundacad", "step", "stp", "stl", "3mf", "obj", "iges", "igs", "brep", "dxf", "dwg", "svg", "pdf", "glb",
    "gltf", "ply", "blend", "f3d", "scad", "gcode", "png", "jpg", "jpeg", "webp", "hdr", "exr", "csv", "zip", "ttf",
    "otf",
];

/// `text` without its absolute paths, its file names and any of `names`.
pub fn scrub(text: &str, names: &[String]) -> String {
    let lines: Vec<String> = text.split('\n').map(|l| hide_names(&hide_files(&hide_paths(l)), names)).collect();
    lines.join("\n")
}

/// `log` without the plain messages a person was shown: "Lid deleted" names what the document no longer holds.
pub fn without_messages(log: &str) -> String {
    let mut told = false;
    log.split_inclusive('\n')
        .filter(|line| {
            let entry = line.split_once(" [").filter(|(at, _)| at.trim().parse::<f64>().is_ok());
            if let Some((_, rest)) = entry {
                told = rest.starts_with("INFO] toast: ");
            }
            !told
        })
        .collect()
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// How long the root of a path is at the start of `rest`, None when none starts there.
fn root(before: Option<char>, rest: &str) -> Option<usize> {
    if before.is_some_and(word) {
        return None;
    }
    let b = rest.as_bytes();
    let slash = |i: usize| matches!(b.get(i), Some(b'/' | b'\\'));
    if b.first().is_some_and(u8::is_ascii_alphabetic) && b.get(1) == Some(&b':') && slash(2) {
        return Some(3);
    }
    if rest.starts_with(r"\\") {
        return Some(2);
    }
    if rest.starts_with("~/") || rest.starts_with(r"~\") {
        return Some(2);
    }
    // A slash in a sentence or a URL starts no path.
    let starts = !before.is_some_and(|c| matches!(c, '/' | ':' | '.' | ')' | ']' | '\\' | '~' | '*' | '-'));
    let first = rest.strip_prefix('/')?.chars().next()?;
    (starts && (first.is_alphanumeric() || matches!(first, '.' | '_'))).then_some(1)
}

/// Where the path at the start of `rest` ends. A folder name can hold spaces, so without quotes or an extension at
/// its end the path takes the rest of the sentence with it.
fn path_end(before: Option<char>, rest: &str) -> usize {
    let quote = before.filter(|c| matches!(c, '"' | '\'' | '`'));
    if let Some(end) = quote.and_then(|q| rest.find(q)) {
        return end;
    }
    // Past the root, where `\\?\` has its question mark.
    let from = rest.char_indices().nth(4).map_or(rest.len(), |(i, _)| i);
    let hard = rest[from..].find(['"', '<', '>', '|', '?', '*', '\r', '\u{201d}']).map_or(rest.len(), |i| from + i);
    let hard = rest[..hard].find(": ").unwrap_or(hard);
    for (dot, _) in rest[..hard].match_indices('.') {
        let ext: &str = &rest[dot + 1..hard];
        let len = ext.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(ext.len());
        let after = &ext[len..];
        let named = (1..=8).contains(&len) && ext[..len].bytes().any(|b| b.is_ascii_alphabetic());
        if named && !after.starts_with(['.', '-', '/', '\\']) && !goes_on(after) {
            return dot + 1 + len;
        }
    }
    hard
}

/// `after` still belongs to the path before it: its next separator starts no path of its own.
fn goes_on(after: &str) -> bool {
    let Some(at) = after.find(['/', '\\']) else { return false };
    !after[..at].chars().next_back().is_some_and(|c| c.is_whitespace() || matches!(c, ':' | '~' | '"' | '\'' | '('))
}

fn hide_paths(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let (mut i, mut before) = (0, None);
    while let Some(c) = line[i..].chars().next() {
        if root(before, &line[i..]).is_some() {
            let end = i + path_end(before, &line[i..]);
            out.push_str(PATH);
            out.push_str(source_file(&line[i..end]));
            before = line[i..end].chars().last();
            i = end;
        } else {
            out.push(c);
            before = Some(c);
            i += c.len_utf8();
        }
    }
    out
}

/// A crash names the line of code it happened at, which is nobody's file: its last three parts stay.
fn source_file(path: &str) -> &str {
    if !path.ends_with(".rs") {
        return "";
    }
    path.rmatch_indices(['/', '\\']).nth(2).map_or("", |(i, _)| &path[i..])
}

fn hide_files(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find(|c: char| !c.is_whitespace()) {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\'' | '\u{201c}' | '\u{201e}' | '\u{ab}'));
        let quoted = quote.and_then(|q| {
            let inside = &rest[q.len_utf8()..];
            let close = inside.find(['"', '\'', '\u{201d}', '\u{201c}', '\u{bb}'])?;
            is_file(&inside[..close]).then_some(q.len_utf8() + close)
        });
        let end = quoted.unwrap_or_else(|| rest.find(char::is_whitespace).unwrap_or(rest.len()));
        let token = &rest[..end];
        let name = token.trim_matches(|c: char| !word(c));
        if quoted.is_some() {
            out.push_str(&token[..quote.map_or(0, char::len_utf8)]);
            out.push_str(FILE);
        } else if is_file(name) {
            out.push_str(&token.replacen(name, FILE, 1));
        } else {
            out.push_str(token);
        }
        rest = &rest[end..];
    }
    out + rest
}

fn is_file(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

fn hide_names(line: &str, names: &[String]) -> String {
    names.iter().fold(line.to_owned(), |line, name| {
        let mut out = String::with_capacity(line.len());
        let mut i = 0;
        while let Some(at) = line[i..].find(name.as_str()) {
            let (start, end) = (i + at, i + at + name.len());
            let apart = |c: Option<char>| !c.is_some_and(word);
            let whole = apart(line[..start].chars().next_back()) && apart(line[end..].chars().next());
            out.push_str(&line[i..start]);
            out.push_str(if whole { NAME } else { name });
            i = end;
        }
        out + &line[i..]
    })
}

/// Longest first, so a name that holds another one goes whole.
pub fn sorted(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> =
        names.into_iter().map(|n| n.trim().to_owned()).filter(|n| n.chars().count() >= SHORTEST).collect();
    names.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    names.dedup();
    names
}

/// Every word the person wrote into a document: names, notes and texts wherever they are, and the parameters.
pub fn written(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Array(items) => items.iter().for_each(|v| written(v, out)),
        Value::Object(map) => written_map(map, out),
        _ => {}
    }
}

pub fn written_map(map: &Map<String, Value>, out: &mut Vec<String>) {
    for (key, v) in map {
        match (key.as_str(), v) {
            ("name" | "label" | "text" | "note" | "title" | "filename", Value::String(s)) => {
                out.extend(s.lines().map(str::to_owned));
            }
            ("bodyNames", Value::Object(names)) => {
                out.extend(names.values().filter_map(Value::as_str).map(str::to_owned));
            }
            ("parameters" | "paramDefs", Value::Object(params)) => out.extend(params.keys().cloned()),
            _ => written(v, out),
        }
    }
}
