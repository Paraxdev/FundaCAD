use gpui::SharedString;

/// One piece of a prompt line: words, a key cap, or the " · " between clauses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    Text(SharedString),
    Key(SharedString),
    Sep,
}

/// What the running tool wants next, as the pill shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    pub segments: Vec<Segment>,
}

impl Prompt {
    /// FundaCAD 1's prompt line, "Click a profile · Ctrl-click adds areas · Enter": its clauses split on " · ", and a
    /// clause that is only a key or a combo, "Enter", "Esc", "Ctrl+Z", becomes a key cap.
    pub fn parse(line: &str) -> Self {
        let mut p = Prompt::default();
        for clause in line.split(" · ").map(str::trim).filter(|c| !c.is_empty()) {
            p = match is_key(clause) {
                true => p.key(clause.to_owned()),
                false => p.text(clause.to_owned()),
            };
        }
        p
    }

    pub fn text(self, words: impl Into<SharedString>) -> Self {
        self.push(Segment::Text(words.into()))
    }

    pub fn key(self, key: impl Into<SharedString>) -> Self {
        self.push(Segment::Key(key.into()))
    }

    #[allow(dead_code)]
    /// The " · " is put in by `text` and `key` themselves, this only forces one.
    pub fn sep(mut self) -> Self {
        self.segments.push(Segment::Sep);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    fn push(mut self, s: Segment) -> Self {
        if self.segments.last().is_some_and(|l| *l != Segment::Sep) {
            self.segments.push(Segment::Sep);
        }
        self.segments.push(s);
        self
    }

    /// Runs of words with their separators folded into one string, so a long line wraps as text.
    pub fn runs(&self) -> Vec<Segment> {
        let mut out: Vec<Segment> = Vec::new();
        for s in &self.segments {
            let piece = match s {
                Segment::Key(_) => {
                    out.push(s.clone());
                    continue;
                }
                Segment::Text(w) => w.to_string(),
                Segment::Sep => " · ".to_owned(),
            };
            match out.last_mut() {
                Some(Segment::Text(w)) => *w = format!("{w}{piece}").into(),
                _ => out.push(Segment::Text(piece.into())),
            }
        }
        out
    }
}

impl From<&str> for Prompt {
    fn from(line: &str) -> Self {
        Prompt::parse(line)
    }
}

impl From<String> for Prompt {
    fn from(line: String) -> Self {
        Prompt::parse(&line)
    }
}

const NAMES: &[&str] = &[
    "Enter",
    "Esc",
    "Tab",
    "Space",
    "Shift",
    "Ctrl",
    "Alt",
    "Cmd",
    "Delete",
    "Del",
    "Backspace",
    "Home",
    "End",
    "Up",
    "Down",
    "Left",
    "Right",
    "PgUp",
    "PgDn",
];

/// A key name or a "+" combo of them, "Enter", "E", "Ctrl+Shift+Z", "F2".
pub fn is_key(clause: &str) -> bool {
    let single = |k: &str| {
        NAMES.contains(&k)
            || (k.chars().count() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()))
            || k.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=12).contains(&n))
    };
    !clause.is_empty() && clause.split('+').all(single)
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
