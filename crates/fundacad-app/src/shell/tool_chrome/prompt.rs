use gpui::SharedString;

/// One piece of a prompt line: words, a key named in it, or the " · " between clauses. FundaCAD 1 writes the whole
/// line plain, its only cap is the tool's start key beside the name, so a `Key` is shown as its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    Text(SharedString),
    Key(SharedString),
    Sep,
}

/// The keys as the six languages write them.
const KEYS: [&str; 20] = [
    "Esc", "Escape", "Échap", "Enter", "Entrée", "Intro", "Eingabe", "Tab", "Ctrl", "Strg", "Shift", "Umschalt", "Maj",
    "Mayús", "Alt", "Del", "Entf", "Supr", "Suppr", "F6",
];

/// Openings that name a key only with the words after it, "Delete" alone is also what a button does.
const PHRASES: [&str; 32] = [
    "Delete removes",
    "Delete キー",
    "Delete 删除",
    "Up or Down",
    "Up/Down",
    "Up and Down",
    "Arrows move",
    "arrows move",
    "Pfeil hoch",
    "Pfeile schrittweise",
    "Pfeiltasten",
    "Arriba o Abajo",
    "Flecha arriba",
    "flechas por pasos",
    "las flechas mueven",
    "Las flechas mueven",
    "Haut ou Bas",
    "Haut et Bas",
    "flèches par pas",
    "les flèches déplacent",
    "Les flèches déplacent",
    "↑↓",
    "上下",
    "矢印キー",
    "方向键",
    "[ ",
    "[/",
    "T ",
    "S ",
    "C ",
    "F ",
    "G ",
];

fn opens_with_key(words: &str) -> bool {
    let words = words.trim_start().trim_start_matches('按').trim_start();
    KEYS.iter().any(|k| words.strip_prefix(k).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic())))
        || PHRASES.iter().any(|p| words.starts_with(p))
}

/// "(L)", the key a tool is started with.
fn is_letter(words: &str) -> bool {
    matches!(words.as_bytes(), [b'A'..=b'Z'])
}

fn keyless(clause: &str) -> String {
    let mut line = clause.to_owned();
    for (open, close) in [('(', ')'), ('（', '）')] {
        let mut from = 0;
        while let Some(at) = line[from..].find(open).map(|i| from + i) {
            let Some(end) = line[at..].find(close).map(|i| at + i) else { break };
            let inside = &line[at + open.len_utf8()..end];
            if opens_with_key(inside) || is_letter(inside) {
                let from = line[..at].trim_end().len();
                line.replace_range(from..end + close.len_utf8(), "");
            } else {
                from = end;
            }
        }
    }
    let sentences = line.split_inclusive('。').flat_map(|s| s.split_inclusive(". "));
    sentences.filter(|s| !opens_with_key(s)).collect::<String>().trim().to_owned()
}

/// What the running tool wants next, as the pill shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    pub segments: Vec<Segment>,
}

impl Prompt {
    /// FundaCAD 1's prompt line, "Click a profile · Ctrl-click adds areas · Enter", its clauses split on " · ".
    pub fn parse(line: &str) -> Self {
        line.split(" · ").map(str::trim).filter(|c| !c.is_empty()).fold(Prompt::default(), |p, c| p.text(c.to_owned()))
    }

    pub fn text(self, words: impl Into<SharedString>) -> Self {
        self.push(Segment::Text(words.into()))
    }

    pub fn key(self, key: impl Into<SharedString>) -> Self {
        self.push(Segment::Key(key.into()))
    }

    // Note: the sketch tools are its first callers, in another branch.
    #[allow(dead_code)]
    /// The " · " is put in by `text` and `key` themselves, this only forces one.
    pub fn sep(mut self) -> Self {
        self.segments.push(Segment::Sep);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// The line for a finger: the clauses, sentences and brackets that open with a key are left out.
    pub fn without_keys(&self) -> Self {
        let kept = self.segments.iter().filter_map(|s| match s {
            Segment::Text(w) => Some(keyless(w)).filter(|w| !w.is_empty()),
            Segment::Key(_) | Segment::Sep => None,
        });
        kept.fold(Prompt::default(), |p, w| p.text(w))
    }

    fn push(mut self, s: Segment) -> Self {
        if self.segments.last().is_some_and(|l| *l != Segment::Sep) {
            self.segments.push(Segment::Sep);
        }
        self.segments.push(s);
        self
    }

    /// The line as the pill writes it, `.prompt-text`.
    pub fn line(&self) -> SharedString {
        self.segments
            .iter()
            .map(|s| match s {
                Segment::Text(w) | Segment::Key(w) => w.as_ref(),
                Segment::Sep => " · ",
            })
            .collect::<String>()
            .into()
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

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
