//! The last things the person did, for the problem report: ids, step types and file types, never a name. It stays in
//! memory, the log file does not have it.

#[cfg(test)]
#[path = "trail_tests.rs"]
mod tests;

use std::collections::VecDeque;
use std::path::Path;
use std::time::Duration;

const MAX: usize = 30;
const TEXT_CAP: usize = 200;

#[derive(Clone, Debug, PartialEq)]
enum Did {
    Command(String),
    /// A step's type, and what happened to its tool.
    Tool(String, &'static str),
    File(&'static str, String),
    /// What the person was told, as they read it. Only its line in the language file gets out of here.
    Told(log::Level, String),
}

struct Step {
    at: Duration,
    did: Did,
    times: usize,
}

#[derive(Default)]
struct Trail(VecDeque<Step>);

impl Trail {
    fn push(&mut self, at: Duration, did: Did) {
        if let Some(last) = self.0.back_mut().filter(|s| s.did == did) {
            last.times += 1;
            last.at = at;
            return;
        }
        if self.0.len() >= MAX {
            self.0.pop_front();
        }
        self.0.push_back(Step { at, did, times: 1 });
    }

    fn lines(&self) -> Vec<String> {
        self.0.iter().map(Step::line).collect()
    }
}

impl Step {
    fn line(&self) -> String {
        let what = match &self.did {
            Did::Command(id) => format!("command {id}"),
            Did::Tool(kind, state) => format!("tool {kind} {state}"),
            Did::File(did, ext) if ext.is_empty() => format!("{did} a file"),
            Did::File(did, ext) => format!("{did} a file of type {ext}"),
            Did::Told(level, text) => {
                let said = crate::i18n::template_of(text)
                    .map_or_else(|| "a message with no line of its own".into(), |(key, line)| format!("{key}: {line}"));
                let one: Vec<&str> = said.split_whitespace().collect();
                format!("told [{level}] {}", super::report::cut(&one.join(" "), TEXT_CAP).replace('\n', " "))
            }
        };
        let times = if self.times > 1 { format!(" ({} times)", self.times) } else { String::new() };
        format!("{:>8.3} {what}{times}", self.at.as_secs_f64())
    }
}

#[cfg(not(test))]
fn with<T>(f: impl FnOnce(&mut Trail) -> T) -> Option<T> {
    static TRAIL: std::sync::Mutex<Trail> = std::sync::Mutex::new(Trail(VecDeque::new()));
    super::logfile::guard(&TRAIL).map(|mut t| f(&mut t))
}

/// Each test has a trail of its own.
#[cfg(test)]
fn with<T>(f: impl FnOnce(&mut Trail) -> T) -> Option<T> {
    thread_local!(static TRAIL: std::cell::RefCell<Trail> = const { std::cell::RefCell::new(Trail(VecDeque::new())) });
    TRAIL.with(|t| t.try_borrow_mut().ok().map(|mut t| f(&mut t)))
}

fn note(did: Did) {
    let at = super::logfile::running();
    with(|t| t.push(at, did));
}

pub fn command(id: &str) {
    note(Did::Command(id.to_owned()));
}

pub fn tool(kind: &str, state: &'static str) {
    note(Did::Tool(kind.to_owned(), state));
}

pub fn file(did: &'static str, path: &Path) {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    // Anything after the last dot of a name counts as its extension, only a short word is a type.
    let known = (1..=8).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric());
    note(Did::File(did, if known { ext } else { String::new() }));
}

pub fn told(level: log::Level, text: &str) {
    note(Did::Told(level, text.to_owned()));
}

/// Oldest first, with `names` hidden as in the rest of the report.
pub fn lines(names: &[String]) -> Vec<String> {
    let lines = with(|t| t.lines()).unwrap_or_default();
    lines.iter().map(|l| super::scrub::scrub(l, names)).collect()
}
