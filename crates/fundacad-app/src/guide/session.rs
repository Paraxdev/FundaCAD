//! A guide's state, FundaCAD 1's ui/guide/guideSession.ts: the step on screen, the wait an assistant has armed and
//! the user's Stop. Commands arrive through the live session and the state goes back the same way.

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;

use serde_json::{json, Value};

use super::wait::{events, Done, Event, Snapshot, Wait};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Target {
    /// A caption alone, with no ring.
    #[default]
    None,
    Ui(String),
    Model(String),
    /// Left, top, width and height as fractions of the view.
    Region([f32; 4]),
}

/// Whether the step's target is on screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Yes,
    /// Folded away, the ring is on this control, which opens it.
    Via(String),
    No {
        missing: String,
        near: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub seq: i64,
    pub step: i64,
    pub of: i64,
    pub caption: String,
    /// The same step for keys alone, in words.
    pub keys: Option<String>,
    pub target: Target,
    /// None until the window has looked for the target.
    pub found: Option<Found>,
    pub next: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Stopped {
    n: i64,
    step: i64,
    of: i64,
}

#[derive(Default)]
pub struct Session {
    ack: i64,
    pub step: Option<Step>,
    pub wait: Option<Wait>,
    stopped: Option<Stopped>,
    last: Snapshot,
}

fn target_of(v: &Value) -> Target {
    let region = &v["region"];
    if region.is_object() {
        let f = |k: &str| region[k].as_f64().unwrap_or(0.).clamp(0., 1.) as f32;
        return Target::Region([f("x"), f("y"), f("w"), f("h")]);
    }
    match (v["model"].as_str(), v["ui"].as_str()) {
        (Some(m), _) => Target::Model(m.to_string()),
        (None, Some(ui)) if !ui.is_empty() => Target::Ui(ui.to_string()),
        _ => Target::None,
    }
}

impl Session {
    /// A step on screen or a wait still open.
    pub fn active(&self) -> bool {
        self.showing().is_some() || self.waiting()
    }

    /// The step drawn now, None once Next was pressed on it.
    pub fn showing(&self) -> Option<&Step> {
        self.step.as_ref().filter(|s| !s.next)
    }

    pub fn waiting(&self) -> bool {
        self.wait.as_ref().is_some_and(Wait::open)
    }

    pub fn apply(&mut self, commands: &[Value], now: &Snapshot) {
        for c in commands {
            let seq = c["seq"].as_i64().unwrap_or(0);
            if seq <= self.ack {
                continue;
            }
            match c["kind"].as_str() {
                Some("highlight") => {
                    let keys = c["keys"].as_str().map(str::trim).filter(|k| !k.is_empty());
                    self.step = Some(Step {
                        seq,
                        step: c["step"].as_i64().unwrap_or(1),
                        of: c["of"].as_i64().unwrap_or(1),
                        caption: c["caption"].as_str().unwrap_or_default().to_string(),
                        keys: keys.map(str::to_string),
                        target: target_of(&c["target"]),
                        found: None,
                        next: false,
                    });
                }
                Some("clear") => self.end("the guide was cleared"),
                Some("wait") => {
                    let mut wait = Wait::read(c, seq);
                    if self.step.as_ref().is_some_and(|s| s.next) {
                        wait.hear(&Event::Next);
                    }
                    self.wait = Some(wait);
                    self.last = now.clone();
                }
                _ => {}
            }
            self.ack = seq;
        }
    }

    fn end(&mut self, why: &str) {
        self.step = None;
        if let Some(w) = &mut self.wait {
            w.end(Done::Cleared, why.into());
        }
    }

    /// Another document was opened in the window, where the step points at nothing of its own.
    pub fn leave(&mut self) {
        self.end("another document was opened in the window");
    }

    /// Where the step's target turned out to be. True when that is news.
    pub fn located(&mut self, found: Found) -> bool {
        let Some(step) = &mut self.step else { return false };
        let news = step.found.as_ref() != Some(&found);
        step.found = Some(found);
        news
    }

    pub fn next(&mut self) {
        let Some(step) = self.step.as_mut().filter(|s| !s.next) else { return };
        step.next = true;
        if let Some(w) = &mut self.wait {
            w.hear(&Event::Next);
        }
    }

    /// Stop clears everything and records it for the assistant.
    pub fn stop(&mut self) {
        let (step, of) = self.step.as_ref().map_or((0, 0), |s| (s.step, s.of));
        let at = if of > 0 { format!(" at step {step} of {of}") } else { String::new() };
        if let Some(w) = &mut self.wait {
            w.end(Done::Stopped, format!("the user stopped the guide{at}, everything is cleared"));
        }
        self.step = None;
        self.stopped = Some(Stopped { n: self.stopped.map_or(0, |s| s.n) + 1, step, of });
    }

    /// Looks at the window while a wait is open. True when that ended it.
    pub fn observe(&mut self, now: Snapshot) -> bool {
        let Some(wait) = self.wait.as_mut().filter(|w| w.open()) else { return false };
        let happened = events(&self.last, &now);
        self.last = now;
        happened.iter().any(|e| wait.hear(e))
    }

    /// The step still waits for the window to look for its target.
    pub fn unlocated(&self) -> bool {
        self.showing().is_some_and(|s| s.found.is_none())
    }

    pub fn json(&self) -> Value {
        let step = self.step.as_ref().map(|s| {
            let target = match &s.target {
                Target::None => json!({}),
                Target::Ui(id) => json!({ "ui": id }),
                Target::Model(sel) => json!({ "model": sel }),
                Target::Region([x, y, w, h]) => json!({"region": {"x": x, "y": y, "w": w, "h": h}}),
            };
            let (found, via, missing, near) = match &s.found {
                Some(Found::Yes) => (true, None, None, None),
                Some(Found::Via(id)) => (true, Some(id.clone()), None, None),
                Some(Found::No { missing, near }) => (false, None, Some(missing.clone()), Some(near.clone())),
                None => {
                    (false, None, Some("the window has not drawn the step yet, is it minimized?".to_string()), None)
                }
            };
            json!({
                "seq": s.seq, "step": s.step, "of": s.of, "caption": s.caption, "keys": s.keys, "target": target,
                "next": s.next, "found": found, "via": via, "missing": missing, "near": near,
            })
        });
        let stopped = self.stopped.map(|s| json!({"n": s.n, "step": s.step, "of": s.of}));
        json!({"ack": self.ack, "step": step, "wait": self.wait.as_ref().map(Wait::json), "stopped": stopped})
    }
}
