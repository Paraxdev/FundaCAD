//! What the floating value box shows while a sketch tool draws by keys, for the shell to turn into fields.

use glam::DVec2;

use super::point_entry::Field;
use super::Editor;
use crate::prefs::units::Unit;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub icon: Option<&'static str>,
    pub unit: &'static str,
    /// The active field's text carries the caret.
    pub text: String,
    pub active: bool,
    pub held: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heads {
    /// A new id is a new box, so the popup measures itself afresh.
    pub id: String,
    pub at: DVec2,
    pub rows: Vec<Row>,
    pub problem: Option<String>,
}

pub fn heads(e: &Editor, unit: Unit) -> Option<Heads> {
    let b = e.point_box.as_ref()?;
    let row = |label: &str, text: &str, field: Field| {
        let active = b.field == field;
        Row {
            label: label.into(),
            icon: None,
            unit: unit.id(),
            text: if active { format!("{text}|") } else { text.to_string() },
            active,
            held: true,
        }
    };
    Some(Heads {
        id: "sketch:point".into(),
        at: b.at,
        rows: vec![row("X", &b.x, Field::X), row("Y", &b.y, Field::Y)],
        problem: b.problem.clone(),
    })
}
