//! Which questions the Export dialog asks for a format, and how its folded options read.

use fundacad_client::transfer::export::{BodyScope, ExportFormat, ExportSettings, ExportStart, Refinement};

use crate::i18n::{self, tr};

/// The questions always in sight, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Quality,
    /// All bodies or the selected ones.
    Bodies,
    Files,
    Source,
}

/// What sits under More options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum More {
    Unit,
    Encoding,
    Facets,
    Tolerance,
}

pub struct Tile {
    pub format: ExportFormat,
    pub icon: &'static str,
}

const fn tile(format: ExportFormat, icon: &'static str) -> Tile {
    Tile { format, icon }
}

pub const PRINT: [Tile; 3] = [
    tile(ExportFormat::Stl, "wireframe"),
    tile(ExportFormat::ThreeMf, "filament"),
    tile(ExportFormat::ThreeMfProject, "palette"),
];
pub const CAD: [Tile; 1] = [tile(ExportFormat::Step, "body")];
pub const VIEW: [Tile; 2] = [tile(ExportFormat::Glb, "camera"), tile(ExportFormat::Obj, "material")];
pub const FLAT: [Tile; 2] = [tile(ExportFormat::Dxf, "sketch"), tile(ExportFormat::Svg, "pen")];

/// What the file holds, what it leaves out and the unit its numbers are in.
pub fn info(s: &ExportSettings) -> String {
    let unit = match s.format {
        f if f.takes_unit() => s.unit,
        ExportFormat::Glb => "m",
        _ => "mm",
    };
    match s.format {
        ExportFormat::Stl => tr!("export.info.stl", unit = unit),
        ExportFormat::ThreeMf => tr!("export.info.3mf", unit = unit),
        ExportFormat::ThreeMfProject => tr!("export.info.3mfProject", unit = unit),
        ExportFormat::Step => tr!("export.info.step", unit = unit),
        ExportFormat::Glb => tr!("export.info.glb", unit = unit),
        ExportFormat::Obj => tr!("export.info.obj", unit = unit),
        ExportFormat::Dxf | ExportFormat::Svg => tr!("export.info.flat", unit = unit),
    }
}

pub fn asks(format: ExportFormat, scope: &BodyScope, start: &ExportStart, bodies: usize) -> Vec<Ask> {
    if format.is_flat() {
        return vec![Ask::Source];
    }
    let mut out = Vec::new();
    if format.is_mesh() {
        out.push(Ask::Quality);
    }
    if bodies > 1 {
        if !start.selected.is_empty() {
            out.push(Ask::Bodies);
        }
        if !matches!(scope, BodyScope::Body(_)) {
            out.push(Ask::Files);
        }
    }
    out
}

pub fn more(format: ExportFormat) -> Vec<More> {
    let mut out = Vec::new();
    if format.takes_unit() {
        out.push(More::Unit);
    }
    if format == ExportFormat::Stl {
        out.push(More::Encoding);
    }
    if format.is_mesh() {
        out.push(More::Facets);
    }
    if format.is_flat() {
        out.push(More::Tolerance);
    }
    out
}

/// Whether a value under More options is not its default, so the fold opens on it. The presets of Quality are not.
pub fn more_changed(s: &ExportSettings) -> bool {
    let d = ExportSettings::default();
    more(s.format).into_iter().any(|m| match m {
        More::Unit => s.unit != d.unit,
        More::Encoding => s.binary != d.binary,
        More::Facets => s.refinement == Refinement::Custom,
        More::Tolerance => s.tolerance != d.tolerance,
    })
}

/// The closed fold in one line: "mm, binary". The facet values only when they are the user's own or all there is.
pub fn more_summary(s: &ExportSettings) -> String {
    let rows = more(s.format);
    let only = rows.len() == 1;
    let parts = rows.into_iter().filter_map(|m| match m {
        More::Unit => Some(s.unit.to_owned()),
        More::Encoding => Some(if s.binary { tr!("export.summary.binary") } else { "ASCII".to_owned() }),
        More::Facets if only || s.refinement == Refinement::Custom => {
            let f = s.faceting.clamped();
            Some(format!("{} mm / {}°", number(f.surface_deviation), number(f.normal_deviation)))
        }
        More::Facets => None,
        More::Tolerance => Some(format!("{} mm", number(s.tolerance))),
    });
    parts.collect::<Vec<_>>().join(", ")
}

pub fn quality_note(s: &ExportSettings) -> String {
    let off = number(s.faceting.clamped().surface_deviation);
    if s.refinement == Refinement::Custom {
        tr!("export.quality.own", off = off)
    } else {
        tr!("export.quality.off", off = off)
    }
}

/// Every body or only the selected ones, one file or each its own kept as it was.
pub fn with_selected(scope: &BodyScope, start: &ExportStart, selected: bool) -> BodyScope {
    let each = in_files(scope);
    match (selected, start.selected.as_slice()) {
        (true, [one]) => BodyScope::Body(one.clone()),
        (true, _) if each => BodyScope::SelectedSeparate,
        (true, _) => BodyScope::Selected,
        (false, _) if each => BodyScope::Separate,
        (false, _) => BodyScope::All,
    }
}

pub fn with_files(scope: &BodyScope, each: bool) -> BodyScope {
    match (scope, each) {
        (BodyScope::Body(_), _) => scope.clone(),
        (BodyScope::All | BodyScope::Separate, true) => BodyScope::Separate,
        (BodyScope::All | BodyScope::Separate, false) => BodyScope::All,
        (_, true) => BodyScope::SelectedSeparate,
        (_, false) => BodyScope::Selected,
    }
}

pub fn in_files(scope: &BodyScope) -> bool {
    matches!(scope, BodyScope::Separate | BodyScope::SelectedSeparate)
}

/// Whether the files of an export go into one zip where the picker hands over a single document to write. OBJ always
/// has its materials and pictures beside it.
pub fn zips(format: ExportFormat, scope: &BodyScope) -> bool {
    !format.is_flat() && (in_files(scope) || format == ExportFormat::Obj)
}

pub fn of_selected(scope: &BodyScope) -> bool {
    !matches!(scope, BodyScope::All | BodyScope::Separate)
}

pub fn number(v: f64) -> String {
    i18n::show_stored(&format!("{v}"), i18n::decimal_mark())
}

#[cfg(test)]
#[path = "export_rows_tests.rs"]
mod tests;
