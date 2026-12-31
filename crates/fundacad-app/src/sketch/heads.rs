//! What the floating value box shows while a sketch tool draws by keys, for the shell to turn into fields.

use glam::DVec2;

use super::dim_fields::DimField;
use super::point_entry::Field;
use super::Editor;
use crate::inspector::fields::Kind;
use crate::prefs::units::{display_round, Unit};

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

pub fn heads(e: &Editor, unit: Unit, mark: char) -> Option<Heads> {
    let Some(b) = e.point_box.as_ref() else { return sizes(e, unit, mark) };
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

fn sizes(e: &Editor, unit: Unit, mark: char) -> Option<Heads> {
    let d = e.dims_in.as_ref().filter(|_| !e.clicks.is_empty())?;
    let at = e.cursor.as_ref()?.p;
    let row = |(i, f): (usize, &DimField)| {
        let kind = f.name.kind();
        let text = f.text.clone().unwrap_or_else(|| {
            if f.live.is_nan() {
                return String::new();
            }
            let v = if kind == Kind::Length { unit.length(f.live) } else { f.live };
            crate::i18n::show_stored(&(display_round(v) + 0.).to_string(), mark)
        });
        let active = d.focus == i;
        Row {
            label: crate::i18n::t(f.name.key()),
            icon: f.name.icon(),
            unit: if kind == Kind::Length { unit.id() } else { kind.unit() },
            text: if active { format!("{text}|") } else { text },
            active,
            held: f.locked,
        }
    };
    Some(Heads {
        id: match (e.tool, e.clicks.len()) {
            (super::Tool::Slot, 2) => "sketch:size:slot-width".into(),
            (super::Tool::Rectangle3, 2) => "sketch:size:rectangle-height".into(),
            (super::Tool::Ellipse, 2) => "sketch:size:ellipse-second".into(),
            _ => format!("sketch:size:{}", e.tool.action().unwrap_or("select")),
        },
        at,
        rows: d.fields.iter().enumerate().map(row).collect(),
        problem: d.problem.clone(),
    })
}
