//! The tokens of a script, with what a script needs of the C preprocessor: `#define` with and without arguments and
//! `#if`. An `#include` is left out, the standard header is built in.

use std::collections::HashMap;
use std::sync::Arc;

use crate::{Error, Result, Why};

#[derive(Clone, Debug, PartialEq)]
pub enum T {
    Name(Arc<str>),
    Int(i32),
    Float(f32),
    Str(Arc<str>),
    Mark(&'static str),
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub t: T,
    pub line: u32,
}

impl T {
    pub fn shown(&self) -> String {
        match self {
            T::Name(n) => n.to_string(),
            T::Int(i) => i.to_string(),
            T::Float(f) => f.to_string(),
            T::Str(s) => format!("\"{s}\""),
            T::Mark(m) => m.to_string(),
            T::End => "the end of the file".into(),
        }
    }
}

/// Longest first, so none is read as the start of another. `[[` stays two marks, as `a[b[0]]` ends in two.
const MARKS: [&str; 45] = [
    "<<=", ">>=", "==", "!=", "<=", ">=", "&&", "||", "++", "--", "+=", "-=", "*=", "/=", "&=", "|=", "^=", "<<", ">>",
    "::", "##", "+", "-", "*", "/", "%", "=", "<", ">", "!", "~", "&", "|", "^", "?", ":", ";", ",", ".", "(", ")",
    "[", "]", "{", "}",
];
const MAX_TOKENS: usize = 200_000;
/// How deep one macro may lie in another.
const DEEP: usize = 32;

#[derive(Clone)]
struct Macro {
    params: Option<Vec<Arc<str>>>,
    body: Vec<Token>,
}

fn fail<R>(line: u32, why: Why) -> Result<R> {
    Err(Error { line, why })
}

/// `source` without comments, each line kept where it was.
fn bare(source: &str) -> Vec<(u32, String)> {
    let mut lines = vec![];
    let mut line = String::new();
    let (mut at, mut first) = (1u32, 1u32);
    let mut it = source.chars().peekable();
    let mut text = false;
    while let Some(c) = it.next() {
        match c {
            '\\' if !text && matches!(it.peek(), Some('\n' | '\r')) => {
                if it.next() == Some('\r') && it.peek() == Some(&'\n') {
                    it.next();
                }
                at += 1;
                line.push(' ');
            }
            '\\' if text => {
                line.push(c);
                line.extend(it.next());
            }
            '"' => {
                text = !text;
                line.push(c);
            }
            '/' if !text && it.peek() == Some(&'/') => {
                while it.peek().is_some_and(|c| *c != '\n') {
                    it.next();
                }
            }
            '/' if !text && it.peek() == Some(&'*') => {
                it.next();
                let mut last = ' ';
                for c in it.by_ref() {
                    if c == '\n' {
                        // Its own line ends here, so what follows the comment counts from where it stands.
                        at += 1;
                        lines.push((first, std::mem::take(&mut line)));
                        first = at;
                    }
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
                line.push(' ');
            }
            '\n' => {
                at += 1;
                text = false;
                lines.push((first, std::mem::take(&mut line)));
                first = at;
            }
            c => line.push(c),
        }
    }
    lines.push((first, line));
    lines
}

fn number(s: &str, line: u32) -> Result<(T, usize)> {
    let b = s.as_bytes();
    if s.starts_with("0x") || s.starts_with("0X") {
        let n = 2 + b[2..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
        let v = i64::from_str_radix(&s[2..n], 16).unwrap_or(0);
        return Ok((T::Int(v as i32), n));
    }
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut n = digits(0);
    let mut float = false;
    if b.get(n) == Some(&b'.') {
        float = true;
        n += 1 + digits(n + 1);
    }
    if matches!(b.get(n), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(b.get(n + 1), Some(b'+' | b'-')));
        let more = digits((n + 1 + sign).min(b.len()));
        if more > 0 {
            float = true;
            n += 1 + sign + more;
        }
    }
    let text = &s[..n];
    let t = match text.parse::<i32>() {
        Ok(i) if !float => T::Int(i),
        _ => match text.parse::<f32>() {
            Ok(f) => T::Float(f),
            Err(_) => return fail(line, Why::Unexpected(text.into())),
        },
    };
    // An `f` after a float, as other languages write it.
    let n = n + usize::from(matches!(b.get(n), Some(b'f' | b'F')));
    Ok((t, n))
}

fn of_line(s: &str, line: u32) -> Result<Vec<Token>> {
    let mut out = vec![];
    let mut rest = s.trim_start();
    while let Some(c) = rest.chars().next() {
        let (t, n) = if c.is_ascii_alphabetic() || c == '_' {
            let n = rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
            (T::Name(rest[..n].into()), n)
        } else if c.is_ascii_digit() || (c == '.' && rest[1..].starts_with(|c: char| c.is_ascii_digit())) {
            number(rest, line)?
        } else if c == '"' {
            let mut text = String::new();
            let mut n = 1;
            let mut it = rest[1..].chars();
            loop {
                let Some(c) = it.next() else {
                    return fail(line, Why::Expected("\"".into(), "the end of the line".into()));
                };
                n += c.len_utf8();
                match c {
                    '"' => break,
                    '\\' => {
                        let c = it.next().unwrap_or('\\');
                        n += c.len_utf8();
                        text.push(match c {
                            'n' => '\n',
                            't' => '\t',
                            c => c,
                        });
                    }
                    c => text.push(c),
                }
            }
            (T::Str(text.into()), n.min(rest.len()))
        } else {
            match MARKS.iter().find(|m| rest.starts_with(**m)) {
                Some(m) => (T::Mark(m), m.len()),
                None => return fail(line, Why::Unexpected(c.into())),
            }
        };
        out.push(Token { t, line });
        rest = rest[n..].trim_start();
    }
    Ok(out)
}

/// Puts the macros' bodies in place of their names, `busy` being the ones it is inside of.
fn expand(
    from: Vec<Token>,
    macros: &HashMap<Arc<str>, Macro>,
    busy: &mut Vec<Arc<str>>,
    out: &mut Vec<Token>,
) -> Result<()> {
    let mut i = 0;
    while i < from.len() {
        let tok = &from[i];
        i += 1;
        let (name, m) = match &tok.t {
            T::Name(n) if !busy.contains(n) => match macros.get(n) {
                Some(m) => (n.clone(), m),
                None => {
                    out.push(tok.clone());
                    continue;
                }
            },
            _ => {
                out.push(tok.clone());
                continue;
            }
        };
        if out.len() > MAX_TOKENS || busy.len() > DEEP {
            return fail(tok.line, Why::Long);
        }
        let mut args: HashMap<Arc<str>, Vec<Token>> = HashMap::new();
        if let Some(params) = &m.params {
            if from.get(i).map(|t| &t.t) != Some(&T::Mark("(")) {
                out.push(tok.clone());
                continue;
            }
            let mut deep = 0;
            let mut list: Vec<Vec<Token>> = vec![vec![]];
            loop {
                let Some(t) = from.get(i) else { return fail(tok.line, Why::Expected(")".into(), T::End.shown())) };
                i += 1;
                match t.t {
                    T::Mark("(" | "[" | "{") => deep += 1,
                    T::Mark(")" | "]" | "}") => deep -= 1,
                    _ => {}
                }
                match t.t {
                    T::Mark("(") if deep == 1 => {}
                    T::Mark(")") if deep == 0 => break,
                    T::Mark(",") if deep == 1 => list.push(vec![]),
                    _ => list.last_mut().expect("starts with one").push(t.clone()),
                }
            }
            if params.is_empty() && list.len() == 1 && list[0].is_empty() {
                list.clear();
            }
            if list.len() != params.len() {
                return fail(tok.line, Why::Arguments(name.to_string()));
            }
            for (p, a) in params.iter().zip(list) {
                let mut whole = vec![];
                expand(a, macros, busy, &mut whole)?;
                args.insert(p.clone(), whole);
            }
        }
        let mut body = vec![];
        for t in &m.body {
            match &t.t {
                T::Name(n) if args.contains_key(n) => {
                    body.extend(args[n].iter().map(|t| Token { line: tok.line, ..t.clone() }))
                }
                T::Mark("##") => return fail(tok.line, Why::Unsupported("##".into())),
                _ => body.push(Token { line: tok.line, t: t.t.clone() }),
            }
            if body.len() > MAX_TOKENS {
                return fail(tok.line, Why::Long);
            }
        }
        busy.push(name);
        expand(body, macros, busy, out)?;
        busy.pop();
    }
    Ok(())
}

/// The number an `#if` asks for, names nothing defines being 0.
fn asked(line: u32, tokens: Vec<Token>, macros: &HashMap<Arc<str>, Macro>) -> Result<bool> {
    let mut plain = vec![];
    let mut it = tokens.into_iter().peekable();
    while let Some(t) = it.next() {
        if t.t != T::Name("defined".into()) {
            plain.push(t);
            continue;
        }
        let brackets = it.peek().is_some_and(|t| t.t == T::Mark("("));
        if brackets {
            it.next();
        }
        let Some(Token { t: T::Name(n), .. }) = it.next() else { return fail(line, Why::Unexpected("defined".into())) };
        if brackets {
            it.next();
        }
        plain.push(Token { t: T::Int(macros.contains_key(&n).into()), line });
    }
    let mut out = vec![];
    expand(plain, macros, &mut vec![], &mut out)?;
    for t in &mut out {
        if matches!(t.t, T::Name(_)) {
            t.t = T::Int(0);
        }
    }
    out.push(Token { t: T::End, line });
    crate::parse::whole_number(out).map(|v| v != 0)
}

pub fn tokens(source: &str) -> Result<Vec<Token>> {
    let mut macros: HashMap<Arc<str>, Macro> = HashMap::new();
    // Each open #if: whether its lines are read now, whether one of its parts was, and whether it stands in one that is.
    let mut open: Vec<(bool, bool, bool)> = vec![];
    let mut held = vec![];
    let mut last = 1;
    for (line, text) in bare(source.trim_start_matches('\u{feff}')) {
        last = line;
        let on = open.last().is_none_or(|o| o.0);
        let trimmed = text.trim_start();
        if !trimmed.starts_with('#') {
            if on {
                held.extend(of_line(&text, line)?);
            }
            if held.len() > MAX_TOKENS {
                return fail(line, Why::Long);
            }
            continue;
        }
        let rest = trimmed[1..].trim_start();
        let n = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
        let (word, rest) = rest.split_at(n);
        let named = || rest.split_whitespace().next().unwrap_or_default();
        let test = |macros: &HashMap<Arc<str>, Macro>| asked(line, of_line(rest, line)?, macros);
        match word {
            "ifdef" | "ifndef" | "if" => {
                let yes = on
                    && match word {
                        "ifdef" => macros.contains_key(named()),
                        "ifndef" => !macros.contains_key(named()),
                        _ => test(&macros)?,
                    };
                open.push((yes, yes, on));
            }
            "elif" | "else" => {
                let Some(&(_, had, outer)) = open.last() else {
                    return fail(line, Why::Unexpected(format!("#{word}")));
                };
                let yes = outer && !had && (word == "else" || test(&macros)?);
                *open.last_mut().expect("just read") = (yes, had || yes, outer);
            }
            "endif" => {
                if open.pop().is_none() {
                    return fail(line, Why::Unexpected("#endif".into()));
                }
            }
            _ if !on => {}
            "undef" => {
                expand_now(&mut held, &macros)?;
                macros.remove(named());
            }
            "define" => {
                expand_now(&mut held, &macros)?;
                let rest = rest.trim_start();
                let n = rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
                let name: Arc<str> = rest[..n].into();
                if name.is_empty() {
                    return fail(line, Why::Unexpected("#define".into()));
                }
                let mut body = &rest[n..];
                let mut params = None;
                if body.starts_with('(') {
                    let Some(end) = body.find(')') else {
                        return fail(line, Why::Expected(")".into(), "the end of the line".into()));
                    };
                    let list = body[1..end].split(',').map(str::trim).filter(|p| !p.is_empty());
                    params = Some(list.map(Arc::from).collect());
                    body = &body[end + 1..];
                }
                macros.insert(name, Macro { params, body: of_line(body, line)? });
            }
            _ => {}
        }
    }
    if !open.is_empty() {
        return fail(last, Why::Expected("#endif".into(), T::End.shown()));
    }
    expand_now(&mut held, &macros)?;
    held.push(Token { t: T::End, line: last });
    Ok(held)
}

/// Expands what was read under the macros there are now, before one of them changes. What is done already holds no
/// name they know, but one defined since could match, so it is marked by going into the list as it is.
fn expand_now(held: &mut Vec<Token>, macros: &HashMap<Arc<str>, Macro>) -> Result<()> {
    if macros.is_empty() {
        return Ok(());
    }
    let mut out = vec![];
    expand(std::mem::take(held), macros, &mut vec![], &mut out)?;
    *held = out;
    Ok(())
}
