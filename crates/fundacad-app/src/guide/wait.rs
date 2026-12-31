//! What a guide's wait listens for, FundaCAD 1's ui/guide/wait.ts: a few facts about the window, compared between
//! looks, so a wait only counts what happened after it was armed.

#[cfg(test)]
#[path = "wait_tests.rs"]
mod tests;

use serde_json::{json, Value};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// The running tool's name as its button reads, and its id, which is the same in every language.
    pub tool: Option<(String, String)>,
    /// Id and type of each step the document keeps.
    pub features: Vec<(String, String)>,
    pub faces: usize,
    pub edges: usize,
    pub bodies: usize,
    /// The value box field last typed into and its text.
    pub value: Option<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Next,
    Tool,
    Feature,
    Selection,
    Value,
}

impl Kind {
    pub fn parse(word: &str) -> Option<Kind> {
        Some(match word {
            "next" => Kind::Next,
            "tool" => Kind::Tool,
            "feature" => Kind::Feature,
            "selection" => Kind::Selection,
            "value" => Kind::Value,
            _ => return None,
        })
    }

    fn id(self) -> &'static str {
        match self {
            Kind::Next => "next",
            Kind::Tool => "tool",
            Kind::Feature => "feature",
            Kind::Selection => "selection",
            Kind::Value => "value",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Next,
    Tool(String, String),
    Feature { id: String, kind: String },
    Selection { faces: usize, edges: usize, bodies: usize },
    Value { field: String, text: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    Met,
    Next,
    Stopped,
    Cleared,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wait {
    pub seq: i64,
    until: Vec<Kind>,
    tool: Option<String>,
    field: Option<String>,
    pub done: Option<(Done, String)>,
}

impl Wait {
    pub fn read(command: &Value, seq: i64) -> Wait {
        let word = |v: &Value| v.as_str().and_then(Kind::parse);
        let mut until: Vec<Kind> = match &command["until"] {
            Value::Array(list) => list.iter().filter_map(word).collect(),
            one => word(one).into_iter().collect(),
        };
        if until.is_empty() {
            until.push(Kind::Next);
        }
        let text = |k: &str| command[k].as_str().map(str::to_string);
        Wait { seq, until, tool: text("tool"), field: text("field"), done: None }
    }

    pub fn open(&self) -> bool {
        self.done.is_none()
    }

    pub fn end(&mut self, done: Done, what: String) {
        if self.open() {
            self.done = Some((done, what));
        }
    }

    /// Ends the wait when `event` is what it listens for.
    pub fn hear(&mut self, event: &Event) -> bool {
        if !self.open() || !self.matches(event) {
            return false;
        }
        self.end(if *event == Event::Next { Done::Next } else { Done::Met }, event.words());
        true
    }

    fn matches(&self, event: &Event) -> bool {
        let any = |want: &Option<String>, have: &str| want.as_ref().is_none_or(|w| named(have, w));
        match event {
            Event::Next => self.until.contains(&Kind::Next),
            Event::Tool(name, id) => self.until.contains(&Kind::Tool) && (any(&self.tool, name) || any(&self.tool, id)),
            Event::Feature { kind, .. } => self.until.contains(&Kind::Feature) && any(&self.tool, kind),
            Event::Selection { .. } => self.until.contains(&Kind::Selection),
            Event::Value { field, .. } => {
                let same = |w: &String| match_name(w) == match_name(field);
                self.until.contains(&Kind::Value) && self.field.as_ref().is_none_or(same)
            }
        }
    }

    pub fn json(&self) -> Value {
        let done = self.done.as_ref().map(|(d, _)| match d {
            Done::Met => "met",
            Done::Next => "next",
            Done::Stopped => "stopped",
            Done::Cleared => "cleared",
        });
        json!({
            "seq": self.seq,
            "until": self.until.iter().map(|k| k.id()).collect::<Vec<_>>(),
            "tool": self.tool,
            "field": self.field,
            "done": done,
            "what": self.done.as_ref().map(|(_, what)| what),
        })
    }
}

/// The name a label is matched by: no trailing "(keys)", no case.
pub fn match_name(label: &str) -> String {
    let label = label.trim();
    let bare = match label.rfind('(') {
        Some(at) if label.ends_with(')') => &label[..at],
        _ => label,
    };
    bare.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn named(have: &str, want: &str) -> bool {
    let (have, want) = (match_name(have), match_name(want));
    have.starts_with(&want) || have.split(|c: char| !c.is_alphanumeric()).any(|w| w == want)
}

pub fn events(before: &Snapshot, now: &Snapshot) -> Vec<Event> {
    let mut out = Vec::new();
    if let Some(tool) = now.tool.as_ref().filter(|_| now.tool != before.tool) {
        out.push(Event::Tool(tool.0.clone(), tool.1.clone()));
    }
    let new = now.features.iter().filter(|(id, _)| !before.features.iter().any(|(had, _)| had == id));
    out.extend(new.map(|(id, kind)| Event::Feature { id: id.clone(), kind: kind.clone() }));
    let picked = |s: &Snapshot| (s.faces, s.edges, s.bodies);
    if picked(now) != picked(before) && picked(now) != (0, 0, 0) {
        out.push(Event::Selection { faces: now.faces, edges: now.edges, bodies: now.bodies });
    }
    if let Some((field, text)) = now.value.as_ref().filter(|v| !v.1.is_empty() && now.value != before.value) {
        out.push(Event::Value { field: field.clone(), text: text.clone() });
    }
    out
}

impl Event {
    /// One line for the assistant.
    fn words(&self) -> String {
        match self {
            Event::Next => "Next pressed".into(),
            Event::Tool(name, _) => format!("tool started: {name}"),
            Event::Feature { id, kind } => format!("feature added: {id} ({kind})"),
            Event::Value { field, text } => format!("value typed: {field} = {text}"),
            Event::Selection { faces, edges, bodies } => {
                let part = |n: usize, one: &str, many: &str| match n {
                    0 => None,
                    1 => Some(format!("1 {one}")),
                    n => Some(format!("{n} {many}")),
                };
                let parts =
                    [part(*faces, "face", "faces"), part(*edges, "edge", "edges"), part(*bodies, "body", "bodies")];
                format!("selection: {}", parts.into_iter().flatten().collect::<Vec<_>>().join(", "))
            }
        }
    }
}
