//! Whether a face dragged in the view pushes it and a bare edge dragged across fillets it. The Push/Pull, Press Pull,
//! Fillet and Chamfer tools work either way.

use std::cell::Cell;

use gpui::App;
use serde_json::{Map, Value};

use crate::settings;

#[cfg(test)]
#[path = "direct_edit_tests.rs"]
mod tests;

const KEY: &str = "directEdit";
const FACE_KEY: &str = "faceDrag";
const EDGE_KEY: &str = "edgeDrag";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectEdit {
    pub face_drag: bool,
    pub edge_drag: bool,
}

impl Default for DirectEdit {
    fn default() -> Self {
        Self { face_drag: false, edge_drag: true }
    }
}

// Note: per thread, as display.rs's projection, so tests running side by side keep their own.
thread_local! {
    static ON: Cell<DirectEdit> = Cell::new(DirectEdit::default());
}

impl DirectEdit {
    pub fn parse(v: Option<&Value>) -> DirectEdit {
        let d = DirectEdit::default();
        let Some(Value::Object(o)) = v else { return d };
        let flag = |k: &str, or: bool| o.get(k).and_then(Value::as_bool).unwrap_or(or);
        DirectEdit { face_drag: flag(FACE_KEY, d.face_drag), edge_drag: flag(EDGE_KEY, d.edge_drag) }
    }

    pub fn merged(&self, stored: Option<Value>) -> Value {
        let mut o = match stored {
            Some(Value::Object(o)) => o,
            _ => Map::new(),
        };
        o.insert(FACE_KEY.into(), self.face_drag.into());
        o.insert(EDGE_KEY.into(), self.edge_drag.into());
        Value::Object(o)
    }

    pub fn put(self) {
        ON.set(self);
    }
}

pub fn face_drag() -> bool {
    ON.get().face_drag
}

pub fn edge_drag() -> bool {
    ON.get().edge_drag
}

pub fn current() -> DirectEdit {
    DirectEdit::parse(settings::read::<Value>(KEY).as_ref())
}

pub fn apply() {
    current().put();
}

pub fn set(cx: &mut App, f: impl FnOnce(&mut DirectEdit)) {
    let mut d = current();
    f(&mut d);
    settings::write(KEY, &d.merged(settings::read::<Value>(KEY)));
    d.put();
    cx.refresh_windows();
}
