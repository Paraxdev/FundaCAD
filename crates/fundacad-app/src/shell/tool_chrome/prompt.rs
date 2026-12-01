use gpui::SharedString;

/// One piece of a prompt line: words, a key named in it, or the " · " between clauses. FundaCAD 1 writes the whole
/// line plain, its only cap is the tool's start key beside the name, so a `Key` is shown as its name.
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
