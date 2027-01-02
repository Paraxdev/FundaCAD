//! Where dragging a joint or a mechanism stops: the first contact each way, which the engine looks for in short turns,
//! so the drag's own rebuilds go in between.

#[cfg(test)]
#[path = "contact_stop_tests.rs"]
mod tests;

use std::sync::Arc;

use fundacad_client::Client;
use gpui::{Context, Task};
use serde_json::{Map, Value};

use super::Viewport;
use crate::i18n::tr;
use crate::settings;
use crate::tools::{self, joint, mechanism, Doc};

const KEY: &str = "stopAtContact";
/// How long one turn of the search may keep the engine from a rebuild, in ms, and while a handle is held or the motion plays.
const TURN: f64 = 120.0;
const TURN_HELD: f64 = 40.0;

pub fn on() -> bool {
    settings::read(KEY).unwrap_or(true)
}

#[derive(Clone, Debug, PartialEq)]
pub enum End {
    /// Still being looked for.
    Open,
    /// The two parts that meet, by name.
    Contact(String, String),
    /// Where the linkage locks.
    Locked,
    Free,
}

/// How far the drive of a mechanism runs, for its card.
#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub field: &'static str,
    /// The lowest and the highest value, and what ends the motion there.
    pub ends: [(f64, End); 2],
    pub failed: bool,
    /// The step's own limits.
    pub limits: [Option<f64>; 2],
}

impl Range {
    /// The limits that keep the drive between its two ends, None on a side nothing ends.
    pub fn to_set(&self) -> [Option<f64>; 2] {
        self.ends.clone().map(|(at, end)| matches!(end, End::Contact(..) | End::Locked).then_some(at))
    }
}

struct Search {
    feature: String,
    field: &'static str,
    /// The parameter that holds the value.
    param: Option<String>,
    doc: Doc,
    start: f64,
    reply: Map<String, Value>,
    failed: bool,
}

impl Search {
    /// Whether `doc` is still the one searched, whatever the value and its limits.
    fn holds(&self, doc: &Doc) -> bool {
        let step = |a: &Value, b: &Value| match (a.as_object(), b.as_object()) {
            (Some(a), Some(b)) if a.get("id").and_then(Value::as_str) == Some(&self.feature) => {
                same_but(a, b, &[self.field, "min", "max"])
            }
            _ => a == b,
        };
        let table = |a: &Value, b: &Value| match (a.as_object(), b.as_object(), &self.param) {
            (Some(a), Some(b), Some(p)) => same_but(a, b, &[p]),
            _ => a == b,
        };
        let steps = |a: &Value, b: &Value| match (a.as_array(), b.as_array()) {
            (Some(a), Some(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| step(a, b)),
            _ => a == b,
        };
        let both = |k: &str, same: &dyn Fn(&Value, &Value) -> bool| match (self.doc.get(k), doc.get(k)) {
            (Some(a), Some(b)) => same(a, b),
            (a, b) => a == b,
        };
        same_but(&self.doc, doc, &["features", "parameters", "paramDefs", "bodyVisibility", "bodyIds"])
            && both("features", &steps)
            && both("parameters", &table)
            && both("paramDefs", &table)
    }

    fn end(&self, side: &str) -> (f64, End) {
        let Some(s) = self.reply.get(side) else { return (self.start, End::Open) };
        let name = |k: &str| s[k].as_str().unwrap_or_default().to_owned();
        let end = match s["end"].as_str() {
            _ if s["done"] != true => End::Open,
            Some("contact") => End::Contact(name("aName"), name("bName")),
            Some("stuck") => End::Locked,
            _ => End::Free,
        };
        (s["at"].as_f64().unwrap_or(self.start), end)
    }

    fn ends(&self) -> [(f64, End); 2] {
        ["low", "high"].map(|s| self.end(s))
    }

    fn over(&self) -> bool {
        self.failed || self.reply.get("done") == Some(&Value::Bool(true))
    }

    /// Whether a motion that starts at `value` stops where this one does.
    fn covers(&self, value: f64) -> bool {
        if self.failed {
            return value == self.start;
        }
        let [(low, _), (high, _)] = self.ends();
        !self.over() || (low - 1e-6..=high + 1e-6).contains(&value)
    }
}

#[derive(Default)]
pub(super) struct Stops {
    searches: Vec<Search>,
    running: bool,
    /// What the drag wrote past the part that is known, put back once a contact shows before it.
    ahead: Option<(&'static str, f64)>,
    /// OK came while the value stood ahead, and is given once it is known to be good.
    pub(super) ok: bool,
    touching: bool,
    _task: Option<Task<()>>,
}

fn same_but(a: &Map<String, Value>, b: &Map<String, Value>, skip: &[&str]) -> bool {
    let kept = |m: &Map<String, Value>| m.keys().filter(|k| !skip.contains(&k.as_str())).count();
    kept(a) == kept(b) && a.iter().all(|(k, v)| skip.contains(&k.as_str()) || b.get(k) == Some(v))
}

impl Viewport {
    /// The values the shown handles move, the held one alone while one is.
    fn stop_values(&self) -> Vec<(&'static str, f64)> {
        let Some(f) = self.joint_frame() else { return Vec::new() };
        let held = self.joint_held_field();
        let all = match self.drive.as_ref().filter(|_| f.only.is_some()) {
            Some(d) => vec![(d.field, if d.field == "offset" { f.offset } else { f.angle })],
            None => joint::VALUES.into_iter().zip([f.offset, f.angle]).collect(),
        };
        all.into_iter().filter(|(field, _)| held.is_none_or(|h| h == *field)).collect()
    }

    fn stop_search(&self, field: &str) -> Option<&Search> {
        let id = &self.tool.as_ref()?.feature;
        let found = self.joint.stops.searches.iter().find(|s| s.field == field && s.feature == *id)?;
        self.doc().filter(|d| found.holds(d)).map(|_| found)
    }

    fn stops_wanted(&self) -> bool {
        self.drive.is_some() || on()
    }

    /// Looks for the contacts around where the handles stand now, unless they are known.
    pub(super) fn stops_look(&mut self, cx: &mut Context<Self>) {
        if !self.stops_wanted() || self.joint.stops.running || self.stop_values().is_empty() {
            return;
        }
        self.joint.stops.running = true;
        self.joint.stops._task = Some(cx.spawn(async move |this, cx| {
            while let Ok(Some((client, field, ask))) = this.update(cx, |v, _| v.stops_turn()) {
                let work = async move { client.request_built("motionRange", ask) };
                let answer = cx.background_executor().spawn(work).await;
                let reply = answer.ok().filter(|m| !m.contains_key("error"));
                if this.update(cx, |v, cx| v.stops_answer(field, reply, cx)).is_err() {
                    return;
                }
            }
        }));
    }

    /// The next turn's request, None once every contact is known.
    fn stops_turn(&mut self) -> Option<(Arc<Client>, &'static str, Map<String, Value>)> {
        let values = if self.stops_wanted() { self.stop_values() } else { Vec::new() };
        let next = values.into_iter().find_map(|(field, value)| {
            let known = self.stop_search(field).filter(|s| s.covers(value));
            match known {
                Some(s) if s.over() => None,
                Some(s) => Some((field, s.start, s.reply.clone())),
                None => Some((field, value, Map::new())),
            }
        });
        let client = self.session.as_ref().map(|s| s.client.clone());
        let step = self.tool.as_ref().map(|t| t.feature.clone()).zip(self.doc().cloned());
        let (Some((field, start, reply)), Some(client), Some((feature, doc))) = (next, client, step) else {
            self.joint.stops.running = false;
            self.joint.stops.ok = false;
            return None;
        };
        let mut ask = Map::new();
        ask.insert("feature".into(), feature.clone().into());
        ask.insert("field".into(), field.into());
        ask.insert("value".into(), start.into());
        ask.insert("budget".into(), if self.joint_held() || self.drive_playing() { TURN_HELD } else { TURN }.into());
        if reply.is_empty() {
            self.joint.stops.searches.retain(|s| s.field != field);
            let param = self.drive.as_ref().and_then(|d| d.param.clone());
            self.joint.stops.searches.push(Search { feature, field, param, doc, start, reply, failed: false });
        } else {
            ask.insert("so_far".into(), reply.into());
        }
        Some((client, field, ask))
    }

    fn stops_answer(&mut self, field: &'static str, reply: Option<Map<String, Value>>, cx: &mut Context<Self>) {
        // An edit made meanwhile may have been in the request.
        let here = self.stop_search(field).is_some();
        let Some(s) = self.joint.stops.searches.iter_mut().find(|s| s.field == field && here) else { return };
        match reply {
            Some(m) => s.reply = m,
            None => s.failed = true,
        }
        if let Some((_, wrote)) = self.joint.stops.ahead.filter(|(f, _)| *f == field) {
            let stands = self.stands_ahead();
            let stopped = self.stopped(field, wrote, cx);
            if stands && stopped != wrote {
                self.joint_write(field, stopped, cx);
            }
            self.joint.stops.ok &= stands;
            if self.joint.stops.ok && self.joint.stops.ahead.is_none() {
                self.finish(true, cx);
            }
        }
        cx.notify();
    }

    /// Whether the value is still the one the drag wrote past the part that is known.
    fn stands_ahead(&self) -> bool {
        let wrote = self.joint.stops.ahead;
        wrote.is_some_and(|(field, at)| self.stop_values().iter().any(|(f, v)| *f == field && (v - at).abs() < 1e-9))
    }

    /// Whether OK has to wait, as the search has not reached the value yet and a contact before it would move it.
    pub(super) fn holds_ahead(&mut self, ok: bool, cx: &mut Context<Self>) -> bool {
        self.joint.stops.ok = false;
        if !ok || !on() || !self.stands_ahead() {
            return false;
        }
        self.stops_look(cx);
        self.joint.stops.ok = self.joint.stops.running;
        self.joint.stops.ok
    }

    /// `value` held back at the step's limits and at the first contact on the way to it, which is named.
    pub(super) fn stopped(&mut self, field: &'static str, value: f64, cx: &mut Context<Self>) -> f64 {
        let [low, high] = self.drive_limits();
        let value = low.map_or(value, |l| value.max(l));
        let value = high.map_or(value, |h| value.min(h));
        self.joint.stops.ahead = None;
        let ends = self.stop_search(field).filter(|s| on() && !s.failed).map(Search::ends);
        let Some([(low, before), (high, after)]) = ends else { return value };
        let (at, end) = match value {
            v if v < low => (low, before),
            v if v > high => (high, after),
            _ => {
                self.joint.stops.touching = false;
                return value;
            }
        };
        match end {
            End::Contact(a, b) => {
                if !std::mem::replace(&mut self.joint.stops.touching, true) {
                    self.say(tr!("tool.joint.touch", a = a.as_str(), b = b.as_str()), cx);
                }
                at
            }
            End::Open => {
                self.joint.stops.ahead = Some((field, value));
                value
            }
            End::Locked | End::Free => value,
        }
    }

    /// The switch in the tool.
    pub fn toggle_contact_stop(&mut self, cx: &mut Context<Self>) {
        settings::write(KEY, &!on());
        self.joint.stops.ahead = None;
        self.stops_look(cx);
        cx.notify();
    }

    fn drive_limits(&self) -> [Option<f64>; 2] {
        let limits = |f: &Value| ["min", "max"].map(|k| f.get(k).and_then(Value::as_f64));
        let drive = self.drive.as_ref().and_then(|d| tools::feature(self.doc()?, &d.feature));
        drive.map(limits).unwrap_or_default()
    }

    pub(crate) fn drive_value(&self) -> Option<(&'static str, f64)> {
        let frame = self.drive_frame()?;
        let field = self.drive.as_ref()?.field;
        Some((field, if field == "offset" { frame.offset } else { frame.angle }))
    }

    /// How far the mechanism being driven runs, None for any other tool.
    pub fn motion_range(&self) -> Option<Range> {
        let (field, value) = self.drive_value()?;
        let found = self.stop_search(field);
        let ends = found.map_or([(value, End::Open), (value, End::Open)], Search::ends);
        Some(Range { field, ends, failed: found.is_some_and(|s| s.failed), limits: self.drive_limits() })
    }

    /// Writes the drive's limits, None to take one away.
    pub fn set_drive_limits(&mut self, limits: [Option<f64>; 2], cx: &mut Context<Self>) {
        let written = self.run_edit(|r, d| mechanism::set_limits(d, &r.feature, limits), cx);
        if let Some(Err(why)) = written {
            self.say(why, cx);
        }
    }
}
