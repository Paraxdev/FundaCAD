//! Send to Slicer: a panel with the slicer, the file's name, the mesh and the hidden bodies, whose Send exports the
//! colored project and starts the slicer on it. A second send writes the same file and goes back to the open slicer.

wit_bindgen::generate!({ world: "app", path: "../../../crates/fundacad-app/wit" });

mod panel;

use std::cell::RefCell;

use fundacad::app::host::{self, NoteTone, ProgramArg};
use fundacad::app::types::{Reply, UiEvent};
use serde_json::{json, Value};

const SURFACE: &str = "slicer";
const OPEN: &str = "open-in-slicer";
const UPDATE: &str = "update-in-slicer";
const KEPT: &str = "slicer";

#[derive(Clone, Debug)]
pub struct Program {
    pub id: String,
    pub label: String,
}

/// The choices of the panel. The name belongs to one document, the rest is kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    pub program: String,
    pub name: String,
    pub mesh: String,
    pub hidden: bool,
}

#[derive(Clone, Debug)]
enum Step {
    /// The document sent, as another may be open by the time the export is written.
    Export {
        document: u64,
        choices: Choices,
    },
    Start {
        program: String,
        file: String,
        preset: bool,
    },
}

#[derive(Default)]
pub struct State {
    pub programs: Vec<Program>,
    /// None until the host has said which programs there are.
    pub listed: bool,
    pub choices: Option<Choices>,
    /// The document the name is for.
    document: u64,
    listing: Option<u64>,
    picking: Option<u64>,
    sending: Option<(u64, Step)>,
    /// The last send and the document it was made from.
    last: Option<(u64, Choices)>,
}

impl State {
    pub fn sending(&self) -> bool {
        self.sending.is_some()
    }

    fn label(&self, id: &str) -> String {
        self.programs.iter().find(|p| p.id == id).map(|p| p.label.clone()).unwrap_or_default()
    }

    /// The chosen program while it is still there, else the first.
    fn settle(&mut self) {
        let Some(c) = &mut self.choices else { return };
        if !self.programs.iter().any(|p| p.id == c.program) {
            c.program = self.programs.first().map(|p| p.id.clone()).unwrap_or_default();
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn told(key: &str, args: &[(&str, &str)], tone: NoteTone) {
    let args: Vec<(String, String)> = args.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    host::notify_with(key, &args, tone);
}

fn why(e: host::Failure) -> String {
    match e {
        host::Failure::Refused(s) | host::Failure::Failed(s) => s,
    }
}

pub struct Document {
    open: u64,
    name: String,
    pub hidden: usize,
}

pub fn document() -> Option<Document> {
    let v: Value = serde_json::from_str(&host::doc_info().ok()?).ok()?;
    let hidden = v["bodies"].as_array().map_or(0, |b| b.iter().filter(|b| b["hidden"] == true).count());
    Some(Document { open: v["open"].as_u64()?, name: v["name"].as_str().unwrap_or_default().trim().to_owned(), hidden })
}

/// The choices for the document now open, a new one's name its own.
fn follow(s: &mut State, d: &Document) {
    if s.choices.is_some() && s.document == d.open {
        return;
    }
    s.document = d.open;
    let kept: Value = host::settings_get(KEPT).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let now = s.choices.take();
    let text = |k: &str| kept[k].as_str().unwrap_or_default().to_owned();
    let mesh = Some(text("mesh")).filter(|m| panel::MESHES.contains(&m.as_str())).unwrap_or_else(|| "medium".into());
    let mut c =
        now.unwrap_or(Choices { program: text("program"), name: String::new(), mesh, hidden: kept["hidden"] == true });
    c.name = match &s.last {
        Some((open, last)) if *open == d.open => last.name.clone(),
        _ if d.name.is_empty() => "part".into(),
        _ => d.name.clone(),
    };
    s.choices = Some(c);
}

fn show() {
    let Some(d) = document() else { return told("slicer.noDocument", &[], NoteTone::Error) };
    let listing = host::program_list();
    let refused = STATE.with_borrow_mut(|s| {
        follow(s, &d);
        s.listing = listing.as_ref().ok().copied();
        s.listed |= listing.is_err();
        listing.err()
    });
    if let Some(e) = refused {
        host::log(&format!("the slicers are not listed: {}", why(e)));
    }
    if let Err(e) = host::panel_open(SURFACE) {
        host::log(&format!("the panel did not open: {}", why(e)));
    }
}

fn update() {
    let open = document().map(|d| d.open);
    let last = STATE.with_borrow(|s| s.last.clone()).filter(|(from, _)| Some(*from) == open);
    match last {
        Some((document, choices)) => send(document, choices),
        None => show(),
    }
}

fn send(document: u64, choices: Choices) {
    if STATE.with_borrow(State::sending) {
        return;
    }
    let ask = json!({"format": "3mf-project", "name": choices.name, "bodies": null, "hidden": choices.hidden,
                     "refinement": choices.mesh, "preset": choices.program});
    match host::doc_export(&ask.to_string()) {
        Ok(id) => {
            let label = STATE.with_borrow_mut(|s| {
                let label = s.label(&choices.program);
                s.sending = Some((id, Step::Export { document, choices }));
                label
            });
            told("slicer.exporting", &[("program", &label)], NoteTone::Info);
        }
        Err(e) => told("slicer.exportFailed", &[("reason", &why(e))], NoteTone::Error),
    }
}

fn press_send() {
    let (document, choices) = STATE.with_borrow(|s| (s.document, s.choices.clone()));
    let Some(c) = choices.filter(|c| !c.program.is_empty()) else { return };
    let kept = json!({"program": c.program, "mesh": c.mesh, "hidden": c.hidden});
    if let Err(e) = host::settings_set(KEPT, &kept.to_string()) {
        host::log(&format!("the choices were not kept: {}", why(e)));
    }
    send(document, c);
}

fn programs(body: &str) -> Vec<Program> {
    let list: Vec<Value> = serde_json::from_str(body).unwrap_or_default();
    let mut out: Vec<Program> = Vec::new();
    for p in list {
        let (Some(id), Some(name)) = (p["id"].as_str(), p["label"].as_str()) else { continue };
        let same = out.iter().filter(|o| o.label == name || o.label.starts_with(&format!("{name} ("))).count();
        let label = if same == 0 { name.to_owned() } else { format!("{name} ({})", same + 1) };
        out.push(Program { id: id.into(), label });
    }
    out
}

fn on_reply(r: Reply) {
    let step = STATE.with_borrow_mut(|s| {
        if s.listing == Some(r.request) {
            s.listing = None;
            s.listed = true;
            if r.ok {
                s.programs = programs(&r.body);
            }
            s.settle();
            return None;
        }
        if s.picking == Some(r.request) {
            s.picking = None;
            let entry = programs(&format!("[{}]", r.body)).pop().filter(|_| r.ok);
            if let Some(p) = entry {
                if let Some(c) = &mut s.choices {
                    c.program = p.id.clone();
                }
                s.programs.retain(|o| o.id != p.id);
                s.programs.push(p);
            } else if !matches!(r.body.as_str(), "cancelled" | "refused") {
                return Some(Err(r.body.clone()));
            }
            return None;
        }
        match &s.sending {
            Some((id, _)) if *id == r.request => s.sending.take().map(|(_, step)| {
                let label = match &step {
                    Step::Export { choices, .. } => s.label(&choices.program),
                    Step::Start { program, .. } => s.label(program),
                };
                Ok((step, label))
            }),
            _ => None,
        }
    });
    match step {
        None => {}
        Some(Err(reason)) => told("slicer.pickFailed", &[("reason", &reason)], NoteTone::Error),
        Some(Ok((Step::Export { document, choices }, label))) => exported(document, choices, &label, &r),
        Some(Ok((Step::Start { file, preset, .. }, label))) => started(&file, preset, &label, &r),
    }
}

fn exported(document: u64, c: Choices, label: &str, r: &Reply) {
    if !r.ok {
        return match r.body.as_str() {
            "cancelled" => {}
            "no bodies" => told("slicer.nothing", &[], NoteTone::Error),
            "all hidden" => told("slicer.allHidden", &[], NoteTone::Error),
            reason => told("slicer.exportFailed", &[("reason", reason)], NoteTone::Error),
        };
    }
    let v: Value = serde_json::from_str(&r.body).unwrap_or_default();
    let file = v["file"].as_str().unwrap_or_default().to_owned();
    match host::program_start(&c.program, &[ProgramArg::File(file.clone())], true) {
        Ok(id) => STATE.with_borrow_mut(|s| {
            s.sending = Some((id, Step::Start { program: c.program.clone(), file, preset: v["preset"] == true }));
            s.last = Some((document, c));
        }),
        Err(host::Failure::Refused(_)) => told("slicer.refused", &[("program", label)], NoteTone::Error),
        Err(e) => told("slicer.launchFailed", &[("program", label), ("reason", &why(e))], NoteTone::Error),
    }
}

fn started(file: &str, preset: bool, label: &str, r: &Reply) {
    let program = ("program", label);
    if !r.ok {
        return match r.body.as_str() {
            "cancelled" => {}
            "refused" => told("slicer.refused", &[program], NoteTone::Error),
            reason => told("slicer.launchFailed", &[program, ("reason", reason)], NoteTone::Error),
        };
    }
    let v: Value = serde_json::from_str(&r.body).unwrap_or_default();
    match (v["started"] == true, v["focused"] == true) {
        (true, _) if preset => told("slicer.openedPreset", &[program], NoteTone::Info),
        (true, _) => told("slicer.opened", &[program], NoteTone::Info),
        (_, true) => told("slicer.updated", &[("file", file), program], NoteTone::Info),
        _ => told("slicer.updatedSwitch", &[("file", file), program], NoteTone::Info),
    }
}

fn on_ui(u: UiEvent) {
    match (u.node.as_str(), u.action.as_str()) {
        ("send", "press") => return press_send(),
        ("other", "press") => {
            let asked = host::program_pick();
            return STATE.with_borrow_mut(|s| s.picking = asked.ok());
        }
        _ => {}
    }
    if u.action != "change" {
        return;
    }
    let value: Value = serde_json::from_str(&u.value).unwrap_or_default();
    STATE.with_borrow_mut(|s| {
        let Some(c) = &mut s.choices else { return };
        match (u.node.as_str(), &value) {
            ("program", Value::String(v)) => c.program = v.clone(),
            ("mesh", Value::String(v)) => c.mesh = v.clone(),
            ("hidden", Value::Bool(v)) => c.hidden = *v,
            ("name", Value::String(v)) => c.name = v.trim().to_owned(),
            _ => {}
        }
    });
}

struct Printing;

impl Guest for Printing {
    fn activate(_: String) -> Result<(), String> {
        host::command_register(OPEN, "command.slicer").map_err(why)?;
        host::command_register(UPDATE, "command.update").map_err(why)
    }

    fn render(surface: String) -> String {
        if surface != SURFACE {
            return String::new();
        }
        STATE.with_borrow(|s| panel::panel(s, document().map_or(0, |d| d.hidden)).to_string())
    }

    fn on_event(e: Event) {
        match e {
            Event::Command(c) if c == OPEN => show(),
            Event::Command(c) if c == UPDATE => update(),
            Event::Reply(r) => on_reply(r),
            Event::Ui(u) if u.surface == SURFACE => on_ui(u),
            Event::DocumentChanged => {
                if let Some(d) = document() {
                    STATE.with_borrow_mut(|s| {
                        if s.choices.is_some() {
                            follow(s, &d);
                        }
                    });
                }
            }
            _ => {}
        }
    }

    fn deactivate() {}
}

export!(Printing);
