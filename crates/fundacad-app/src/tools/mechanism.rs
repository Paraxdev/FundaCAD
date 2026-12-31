//! The Mechanism step's document side: the draft its picks and choices fill, and the value its drive reads.

#[cfg(test)]
#[path = "mechanism_tests.rs"]
mod tests;

use serde_json::{json, Map, Value};

use super::{feature_mut, Doc, Start};
use crate::i18n::{self, tr};
use crate::inspector::options::drive_field;
use crate::selection::Selection;

/// The draft makes the step, `tool_card::begin_with` starts it before it would ask here.
pub fn start(_: &Doc, _: &Selection) -> Result<Start, String> {
    Err(i18n::t("tool.mechanism.firstKind"))
}

pub fn is(f: &Value) -> bool {
    f.get("type").and_then(Value::as_str) == Some("mechanism")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Revolute,
    Slider,
    Rigid,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Revolute, Mode::Slider, Mode::Rigid];

    pub fn word(self) -> &'static str {
        match self {
            Mode::Revolute => "revolute",
            Mode::Slider => "slider",
            Mode::Rigid => "rigid",
        }
    }

    fn of(joint: &Value) -> Option<Mode> {
        let word = joint.get("mode")?.as_str()?;
        Mode::ALL.into_iter().find(|m| m.word() == word)
    }

    fn prefix(self) -> &'static str {
        match self {
            Mode::Revolute => "pin",
            Mode::Slider => "slide",
            Mode::Rigid => "weld",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Revolute => "tool.mechanism.revolute",
            Mode::Slider => "tool.mechanism.slider",
            Mode::Rigid => "tool.mechanism.rigid",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Mode::Revolute => "revolve",
            Mode::Slider => "distance",
            Mode::Rigid => "link",
        }
    }
}

/// pin1, slide1, weld1, the first number free.
pub fn next_joint_id(joints: &[Value], mode: Mode) -> String {
    let taken = |id: &str| joints.iter().any(|j| j.get("id").and_then(Value::as_str) == Some(id));
    (1..).map(|n| format!("{}{n}", mode.prefix())).find(|id| !taken(id)).expect("a free number")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Ground,
    Kind,
    Moves,
    Joins,
    Drive,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Kind(Mode),
    Done,
    /// The joint the drive moves, None to close the linkage as modelled.
    Drive(Option<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub label: String,
    pub icon: &'static str,
    pub act: Act,
}

/// One joint as the card lists it, `b` empty while its second side is still picked.
#[derive(Clone, Debug, PartialEq)]
pub struct JointLine {
    pub id: String,
    pub mode: Mode,
    pub a: String,
    pub b: Option<String>,
}

/// A mechanism being made. The document holds none of it before the last choice.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    ground: Option<String>,
    joints: Vec<Value>,
    mode: Option<Mode>,
    a: Option<Value>,
    done: bool,
    /// The choice the keys are on.
    pub at: usize,
}

fn side_body(side: Option<&Value>) -> Option<&str> {
    side?.get("body")?.as_str()
}

impl Draft {
    pub fn step(&self) -> Step {
        match (&self.ground, self.mode, &self.a) {
            (None, ..) => Step::Ground,
            _ if self.done => Step::Drive,
            (_, None, _) => Step::Kind,
            (_, Some(_), None) => Step::Moves,
            _ => Step::Joins,
        }
    }

    pub fn ground(&self) -> Option<&str> {
        self.ground.as_deref()
    }

    /// The body the next pick must not land on.
    pub fn excluded(&self) -> Option<&str> {
        side_body(self.a.as_ref())
    }

    fn joint_id(&self) -> String {
        self.mode.map(|m| next_joint_id(&self.joints, m)).unwrap_or_default()
    }

    pub fn prompt(&self) -> String {
        match self.step() {
            Step::Ground => i18n::t("tool.mechanism.pickGround"),
            Step::Kind if self.joints.is_empty() => i18n::t("tool.mechanism.firstKind"),
            Step::Kind => tr!("tool.mechanism.soFar", n = self.joints.len()),
            Step::Moves => tr!("tool.mechanism.pickMoves", id = self.joint_id()),
            Step::Joins => tr!("tool.mechanism.pickJoins", id = self.joint_id()),
            Step::Drive => i18n::t("tool.mechanism.whichDrive"),
        }
    }

    pub fn take_ground(&mut self, body: &str) {
        if self.step() == Step::Ground {
            self.ground = Some(body.into());
        }
    }

    /// The face or edge selector `axis` on `body` as the side being picked.
    pub fn take_side(&mut self, body: &str, axis: Value) -> Result<(), String> {
        let side = json!({"body": body, "axis": axis});
        match self.step() {
            Step::Moves => self.a = Some(side),
            Step::Joins if self.excluded() == Some(body) => return Err(i18n::t("tool.mechanism.samePart")),
            Step::Joins => {
                let id = self.joint_id();
                if let (Some(mode), Some(a)) = (self.mode.take(), self.a.take()) {
                    self.joints.push(json!({"id": id, "mode": mode.word(), "a": a, "b": side}));
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn choices(&self) -> Vec<Choice> {
        match self.step() {
            Step::Kind => {
                let kinds = Mode::ALL.map(|m| Choice { label: i18n::t(m.label()), icon: m.icon(), act: Act::Kind(m) });
                let done = Choice { label: i18n::t("common.done"), icon: "check", act: Act::Done };
                kinds.into_iter().chain((!self.joints.is_empty()).then_some(done)).collect()
            }
            Step::Drive => {
                let drives = self.drivable().map(|(id, m)| Choice {
                    label: tr!("field.option.driveJoint", joint = id, mode = m.word()),
                    icon: m.icon(),
                    act: Act::Drive(Some(id.into())),
                });
                let none = Choice { label: i18n::t("tool.mechanism.noDrive"), icon: "check", act: Act::Drive(None) };
                drives.chain([none]).collect()
            }
            _ => Vec::new(),
        }
    }

    fn drivable(&self) -> impl Iterator<Item = (&str, Mode)> {
        self.joints
            .iter()
            .filter_map(|j| Some((j.get("id")?.as_str()?, Mode::of(j)?)))
            .filter(|(_, m)| *m != Mode::Rigid)
    }

    /// Takes the choice at `i`, the finished step without its id once it was the last.
    pub fn choose(&mut self, i: usize) -> Option<Value> {
        let act = self.choices().into_iter().nth(i)?.act;
        self.at = 0;
        match act {
            Act::Kind(m) => self.mode = Some(m),
            Act::Done if self.drivable().next().is_none() => return Some(self.finished(None)),
            Act::Done => self.done = true,
            Act::Drive(drive) => return Some(self.finished(drive)),
        }
        None
    }

    fn finished(&self, drive: Option<String>) -> Value {
        let mut f = json!({"type": "mechanism", "ground": self.ground, "joints": self.joints});
        if let (Some(d), Some(o)) = (drive, f.as_object_mut()) {
            o.insert("drive".into(), json!(d));
        }
        f
    }

    /// Takes back the last thing given: Done, a side, a kind, a whole joint, then the ground.
    pub fn back(&mut self) {
        self.at = 0;
        match self.step() {
            Step::Ground => {}
            Step::Joins => self.a = None,
            Step::Moves => self.mode = None,
            Step::Kind if self.joints.is_empty() => self.ground = None,
            Step::Kind => {
                self.joints.pop();
            }
            Step::Drive => self.done = false,
        }
    }

    /// Removes the last of `lines`, the joint still being picked or a whole one.
    pub fn drop_joint(&mut self) {
        self.at = 0;
        if self.a.take().is_none() {
            self.joints.pop();
            self.done = false;
        }
    }

    pub fn walk(&mut self, down: bool) {
        let n = self.choices().len();
        if n > 0 {
            self.at = if down { self.at + 1 } else { self.at + n - 1 } % n;
        }
    }

    pub fn lines(&self) -> Vec<JointLine> {
        let mut out: Vec<JointLine> = self
            .joints
            .iter()
            .filter_map(|j| {
                Some(JointLine {
                    id: j.get("id")?.as_str()?.into(),
                    mode: Mode::of(j)?,
                    a: side_body(j.get("a"))?.into(),
                    b: side_body(j.get("b")).map(str::to_owned),
                })
            })
            .collect();
        if let (Some(mode), Some(a)) = (self.mode, self.excluded()) {
            out.push(JointLine { id: self.joint_id(), mode, a: a.into(), b: None });
        }
        out
    }

    /// The faces and edges picked so far.
    pub fn axes(&self) -> impl Iterator<Item = &Value> {
        let sides = self.joints.iter().flat_map(|j| [j.get("a"), j.get("b")]).flatten();
        sides.chain(self.a.as_ref()).filter_map(|s| s.get("axis"))
    }

    pub fn bodies(&self) -> impl Iterator<Item = &str> {
        let sides = self.joints.iter().flat_map(|j| [j.get("a"), j.get("b")]);
        self.ground.as_deref().into_iter().chain(sides.chain([self.a.as_ref()]).filter_map(side_body))
    }
}

/// The value a mechanism's drive reads and what it is: "offset" for a slider, "angle" for a revolute.
pub fn drive_of(f: &Value) -> Option<(&'static str, Option<f64>)> {
    let o = f.as_object().filter(|_| is(f))?;
    let field = drive_field(o)?;
    match o.get(field) {
        None | Some(Value::Null) => Some((field, None)),
        Some(v) => Some((field, Some(v.as_f64().filter(|v| v.is_finite())?))),
    }
}

/// Writes the least and the most the drive may read, None to take one away.
pub fn set_limits(doc: &mut Doc, id: &str, limits: [Option<f64>; 2]) -> Result<(), String> {
    for (key, limit) in ["min", "max"].into_iter().zip(limits) {
        crate::inspector::unbind(doc, id, key)?;
        let f = feature_mut(doc, id)?;
        match limit {
            Some(v) => f.insert(key.into(), json!(v)),
            None => f.shift_remove(key),
        };
    }
    Ok(())
}

/// Where the build says the drive stands, the only place an unset value can start from.
pub fn stands_at(result: &Map<String, Value>, id: &str) -> Option<f64> {
    result.get("datumMarks")?.get(id)?.get("value")?.as_f64().filter(|v| v.is_finite())
}

/// Writes the drive, through `param` when one holds the value. 0 is kept, unset means as modelled.
pub fn set_drive(doc: &mut Doc, id: &str, field: &str, value: f64, param: Option<&str>) -> Result<(), String> {
    if let Some(p) = param {
        fundacad_client::set_param(doc, p, value)?;
    }
    feature_mut(doc, id)?.insert(field.into(), json!(value));
    Ok(())
}
