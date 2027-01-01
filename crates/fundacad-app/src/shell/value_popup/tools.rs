//! Which feature tools take the value popup in place of the docked card, the fields and switch each shows, and the
//! prompt line each puts in the pill, as FundaCAD 1's extrude, pressPull, faceOffset (shell), draft and pattern tools.

#[cfg(test)]
#[path = "gizmo_tools_tests.rs"]
mod gizmo_tests;

use serde_json::{json, Value};

use super::blend;
use crate::i18n::{self, tr};
use crate::inspector::Row;
use crate::selection::PickKind;
use crate::tools::Target;

/// A number the popup shows: the feature field, its name, and an icon drawn in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSpec {
    pub field: &'static str,
    pub label: Label,
    pub icon: Option<&'static str>,
}

/// A value's name, a key of the catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    Key(&'static str),
}

impl Label {
    pub fn text(self) -> String {
        match self {
            Label::Key(k) => i18n::t(k),
        }
    }
}

/// The switch ahead of the tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipSpec {
    /// Extrude's Symmetric, on and off.
    Symmetric,
    /// Push/Pull's operation, FC1's MODES cycled by each press.
    Mode,
    /// A fillet's section shape, FC1's profile chip.
    Profile,
    /// A fillet's continuity, FC1's G1 and G2 toggle with FundaCAD 2's G3.
    Continuity,
    /// Move's Copy, on while the move leaves the originals in place.
    Copy,
    /// Offset Face's Total, a setting of the session the feature never holds.
    Total,
    /// A thread's hand, right or left.
    Hand,
    /// Which side of its line a rib or web lies on.
    WallSide,
    Flip,
    /// Text on Face's Engrave, cutting the letters in instead of standing them up.
    Engrave,
    /// Text on Face's alignment about the clicked point, a press walks left, centre and right.
    Align,
    /// Text on Face's letter style, a press walks regular, bold, italic and both.
    Style,
    /// A pipe's bore, on while it has a wall thickness.
    Hollow,
    /// Split's side to keep, a press walks both, top and bottom.
    Keep,
    /// Whether a drag of a joint or a drive stops where two parts touch, a preference the feature never holds.
    StopAtContact,
}

const fn f(field: &'static str, label: Label, icon: Option<&'static str>) -> FieldSpec {
    FieldSpec { field, label, icon }
}

const ANGLE: Option<&str> = Some("angle");

/// The popup of a feature type, None for a tool that keeps the docked card.
pub fn spec(ty: &str) -> Option<(&'static [FieldSpec], Option<ChipSpec>)> {
    use Label::Key;
    Some(match ty {
        "extrude" => (
            const { &[f("distance", Key("field.depth"), None), f("taper", Key("field.angle"), ANGLE)] },
            Some(ChipSpec::Symmetric),
        ),
        "press-pull" => (
            const { &[f("distance", Key("field.distance"), None), f("taper", Key("field.angle"), ANGLE)] },
            Some(ChipSpec::Mode),
        ),
        "shell" => (const { &[f("thickness", Key("field.thickness"), None)] }, None),
        "offsetFace" => (const { &[f("distance", Key("field.distance"), None)] }, None),
        "thicken" => (const { &[f("thickness", Key("field.thickness"), None)] }, Some(ChipSpec::Symmetric)),
        "rib" => (const { &[f("thickness", Key("field.thickness"), None)] }, Some(ChipSpec::WallSide)),
        "pipe" => (const { &[f("diameter", Key("field.outerDiameter"), None)] }, Some(ChipSpec::Hollow)),
        "thread" => (
            const { &[f("pitch", Key("field.pitch"), None), f("length", Key("field.length"), None)] },
            Some(ChipSpec::Hand),
        ),
        "emboss" => (
            const {
                &[
                    f("depth", Key("field.depth"), None),
                    f("scale", Key("tool.scale"), None),
                    f("angle", Key("field.angle"), ANGLE),
                ]
            },
            Some(ChipSpec::Engrave),
        ),
        "textOnFace" => (
            const {
                &[
                    f("text", Key("tool.text"), None),
                    f("height", Key("textTool.size"), None),
                    f("depth", Key("field.depth"), None),
                    f("angle", Key("field.angle"), ANGLE),
                ]
            },
            Some(ChipSpec::Engrave),
        ),
        "draft" => (const { &[f("angle", Key("field.angle"), ANGLE)] }, None),
        "patternLinear" => {
            (const { &[f("spacing", Key("field.spacing"), None), f("count", Key("tool.pattern.copies"), None)] }, None)
        }
        "patternCircular" => {
            (const { &[f("angle", Key("field.angle"), None), f("count", Key("tool.pattern.copies"), None)] }, None)
        }
        "patternPath" => {
            (const { &[f("spacing", Key("field.spacing"), None), f("count", Key("tool.pattern.copies"), None)] }, None)
        }
        "fillet" => (const { &[f("radius", Key("field.radius"), None)] }, Some(ChipSpec::Profile)),
        "chamfer" => (const { &[f("distance", Key("field.distance"), None)] }, None),
        // moveTool.ts: Move, Angle and Scale along the handle last grabbed, the Copy switch. Scale opens the same.
        "move" | "duplicate" => (
            const {
                &[
                    f("gizmo.move", Key("tool.move"), None),
                    f("gizmo.turn", Key("field.angle"), None),
                    f("gizmo.size", Key("tool.scale"), None),
                ]
            },
            Some(ChipSpec::Copy),
        ),
        // planeOffsetTool.ts, the cutting plane's offset.
        "split" => (const { &[f("offset", Key("field.offset"), None)] }, Some(ChipSpec::Keep)),
        "joint" => (const { &[f("offset", Key("field.offset"), None), f("angle", Key("field.angle"), ANGLE)] }, None),
        "mechanism" => {
            (const { &[f("offset", Key("field.driveOffset"), None), f("angle", Key("field.driveAngle"), ANGLE)] }, None)
        }
        // datumPoseTool.ts, Shift X and Y stay with the History inspector.
        "datumPlane" => (
            const {
                &[
                    f("offset", Key("field.offset"), None),
                    f("tiltX", Key("field.tiltX"), None),
                    f("tiltY", Key("field.tiltY"), None),
                    f("spin", Key("field.spin"), None),
                ]
            },
            None,
        ),
        _ => return None,
    })
}

/// The switches after `spec`'s own, in order.
pub fn more_chips(ty: &str) -> &'static [ChipSpec] {
    match ty {
        "fillet" => &[ChipSpec::Continuity],
        "offsetFace" => &[ChipSpec::Total],
        "rib" | "emboss" => &[ChipSpec::Flip],
        "textOnFace" => &[ChipSpec::Align, ChipSpec::Style],
        "joint" | "mechanism" => &[ChipSpec::StopAtContact],
        _ => &[],
    }
}

/// Whether the settings card shows a row of a tool whose value popup is up. What the popup sets already is left out.
pub fn beside(ty: &str, row: &Row) -> bool {
    let Some((fields, chip)) = spec(ty) else { return true };
    let valued = |field: &str| fields.iter().any(|f| f.field == field);
    let chipped = |field: &str| {
        chip.iter().chain(more_chips(ty)).any(|c| match c {
            ChipSpec::Profile => field == "profile",
            ChipSpec::Continuity => field == "continuity",
            c => chip_press(*c, &json!({ "type": ty })).is_some_and(|(set, _)| set == field),
        })
    };
    match row {
        Row::Number(n) => !valued(&n.field) && !chipped(&n.field),
        Row::Text { field, .. } => !valued(field),
        Row::Toggle { field, .. } => !chipped(field),
        // A chip walks more than two choices one press at a time, the card shows them all.
        Row::Choice(c) => c.options.len() > 2 && c.field != "continuity" || !chipped(c.field),
        _ => true,
    }
}

/// Whether any of the rows can be changed. Notes and names alone do not make a card.
pub fn changes(rows: &[Row]) -> bool {
    rows.iter().any(|r| !matches!(r, Row::Readout(_) | Row::Note { .. } | Row::Repeats { .. }))
}

fn ty(f: &Value) -> &str {
    f.get("type").and_then(Value::as_str).unwrap_or_default()
}

/// pressPullTool.ts MODES, the order a press of the switch walks.
const MODES: [&str; 5] = ["auto", "join", "cut", "new", "intersect"];
const ALIGNS: [&str; 3] = ["left", "center", "right"];
const KEEPS: [&str; 3] = ["both", "top", "bottom"];

fn after(f: &Value, key: &str, all: &[&'static str], absent: &str) -> &'static str {
    let now = f.get(key).and_then(Value::as_str).unwrap_or(absent);
    all[(all.iter().position(|v| *v == now).unwrap_or(0) + 1) % all.len()]
}

fn mode_word(mode: &str) -> String {
    i18n::t(match mode {
        "join" => "field.option.join",
        "cut" => "field.option.cut",
        "new" => "field.option.newBody",
        "intersect" => "field.option.intersect",
        _ => "field.option.auto",
    })
}

/// The switch's word and whether it is lit: Symmetric lit while on, the operation lit off Auto as FC1's modeToggle.
pub fn chip_face(chip: ChipSpec, f: &Value) -> (String, bool) {
    match chip {
        ChipSpec::Symmetric => (i18n::t("field.symmetric"), f.get("symmetric").and_then(Value::as_bool) == Some(true)),
        ChipSpec::Mode => {
            let mode = f.get("mode").and_then(Value::as_str).unwrap_or("auto");
            (mode_word(mode), mode != "auto")
        }
        ChipSpec::Profile => blend::profile_face(f),
        ChipSpec::Continuity => {
            let level = super::continuity_chip::level_of(f);
            (level.to_string(), level != "G1")
        }
        ChipSpec::Copy => (i18n::t("field.copy"), ty(f) == "duplicate"),
        ChipSpec::Total => (i18n::t("field.total"), crate::shell::offset_total::on()),
        ChipSpec::Hand => {
            let left = f.get("hand").and_then(Value::as_str) == Some("left");
            (i18n::t(if left { "field.option.left" } else { "field.option.right" }), left)
        }
        ChipSpec::Engrave => (i18n::t("field.option.engrave"), engraved(f)),
        ChipSpec::WallSide => {
            let word = match wall_side(f) {
                "inside" => "field.option.inside",
                "outside" => "field.option.outside",
                _ => "field.option.centered",
            };
            (i18n::t(word), wall_side(f) != "center")
        }
        ChipSpec::Flip => (i18n::t("shell.section.flip"), flipped(f)),
        ChipSpec::Align => {
            let align = f.get("align").and_then(Value::as_str).unwrap_or("center");
            let word = match align {
                "left" => "textTool.align.left",
                "right" => "textTool.align.right",
                _ => "textTool.align.center",
            };
            (i18n::t(word), align != "center")
        }
        ChipSpec::Style => {
            let style = f.get("style").and_then(Value::as_str).unwrap_or("regular");
            let word = match style {
                "bold" => i18n::t("textTool.bold"),
                "italic" => i18n::t("textTool.italic"),
                "bolditalic" => i18n::t("textTool.boldItalic"),
                _ => i18n::t("textTool.regular"),
            };
            (word, style != "regular")
        }
        ChipSpec::Hollow => (i18n::t("field.hollow"), hollow(f)),
        ChipSpec::Keep => {
            let keep = f.get("keep").and_then(Value::as_str).unwrap_or("both");
            let word = match keep {
                "top" => "tool.split.top",
                "bottom" => "tool.split.bottom",
                _ => "tool.split.both",
            };
            (i18n::t(word), keep != "both")
        }
        ChipSpec::StopAtContact => (i18n::t("tool.joint.contact"), crate::viewport::contact_stop::on()),
    }
}

fn hollow(f: &Value) -> bool {
    f.get("thickness").is_some_and(|v| !v.is_null())
}

/// The order a press of the side switch walks.
const WALL_SIDES: [&str; 3] = ["center", "inside", "outside"];

fn wall_side(f: &Value) -> &str {
    f.get("side").and_then(Value::as_str).unwrap_or(WALL_SIDES[0])
}

fn flipped(f: &Value) -> bool {
    f.get("flip").and_then(Value::as_bool) == Some(true)
}

fn engraved(f: &Value) -> bool {
    f.get("operation").and_then(Value::as_str) == Some("cut")
}

/// What hovering the switch says, faceOffsetTool.ts totalToggle's title for Total. A switch that walks options explains
/// the one it is at.
pub fn chip_tip(chip: ChipSpec, f: &Value) -> Option<String> {
    let ty = ty(f);
    let at = |field: &str, unset: &str| {
        let value = f.get(field).and_then(Value::as_str).unwrap_or(unset);
        crate::inspector::tips::option(ty, field, value).map(i18n::t)
    };
    match chip {
        ChipSpec::Mode => at("mode", "auto"),
        ChipSpec::Hand => at("hand", "right"),
        ChipSpec::Copy => Some(i18n::t("tool.move.copyTip")),
        ChipSpec::Symmetric if ty == "thicken" => Some(i18n::t("tool.thicken.symmetricTip")),
        ChipSpec::Total => Some(i18n::t("field.total.tip")),
        ChipSpec::Symmetric if ty == "extrude" => Some(i18n::t("tool.extrude.symmetricTip")),
        ChipSpec::Engrave if ty == "emboss" => Some(i18n::t("tool.emboss.engraveTip")),
        ChipSpec::Flip if ty == "emboss" => Some(i18n::t("tool.emboss.flipTip")),
        ChipSpec::Engrave => Some(i18n::t("tool.textOnFace.engraveTip")),
        ChipSpec::WallSide => at("side", WALL_SIDES[0]),
        ChipSpec::Flip => Some(i18n::t("tool.rib.flipTip")),
        ChipSpec::Align => Some(i18n::t("textTool.alignment")),
        ChipSpec::Style => Some(i18n::t("textTool.style")),
        ChipSpec::Keep => at("keep", "both"),
        ChipSpec::StopAtContact => Some(i18n::t("tool.joint.contactTip")),
        _ => None,
    }
}

/// The icon a switch shows alone in place of its word, as dimInput.ts optionButton.
pub fn chip_icon(chip: ChipSpec) -> Option<&'static str> {
    (chip == ChipSpec::Symmetric).then_some("symmetric")
}

/// extrudeTool.ts PINNED_CYCLE, the order Alt+O walks.
const PINNED_CYCLE: [&str; 3] = ["new", "join", "cut"];

/// Alt+O's next operation for an extrude, None for any other feature.
pub fn next_operation(f: &Value) -> Option<&'static str> {
    (ty(f) == "extrude").then(|| {
        let op = f.get("operation").and_then(Value::as_str).unwrap_or("new");
        PINNED_CYCLE
            .iter()
            .position(|o| *o == op)
            .map_or(PINNED_CYCLE[0], |i| PINNED_CYCLE[(i + 1) % PINNED_CYCLE.len()])
    })
}

/// dimInput.ts stepValue: the value `by` whole steps away on the step's lattice, a value between steps landing on the
/// next one.
pub fn step_value(value: f64, step: f64, by: i32) -> f64 {
    let k = value / step;
    let n = if by > 0 { (k + 1e-6).floor() + f64::from(by) } else { (k - 1e-6).ceil() + f64::from(by) };
    ((n * step) * 1e6).round() / 1e6 + 0.0
}

/// The option field a press of the switch sets and its new value, None for the profile and the continuity, whose chips
/// take their own presses, and for Total and StopAtContact, which the host toggles.
pub fn chip_press(chip: ChipSpec, f: &Value) -> Option<(&'static str, Value)> {
    Some(match chip {
        ChipSpec::Symmetric => ("symmetric", json!(f.get("symmetric").and_then(Value::as_bool) != Some(true))),
        ChipSpec::Mode => {
            let mode = f.get("mode").and_then(Value::as_str).unwrap_or("auto");
            let at = MODES.iter().position(|m| *m == mode).unwrap_or(0);
            ("mode", json!(MODES[(at + 1) % MODES.len()]))
        }
        ChipSpec::Profile => return None,
        ChipSpec::Continuity => return None,
        ChipSpec::Copy => ("copy", json!(ty(f) != "duplicate")),
        ChipSpec::Total | ChipSpec::StopAtContact => return None,
        ChipSpec::Hand => {
            let left = f.get("hand").and_then(Value::as_str) == Some("left");
            ("hand", json!(if left { "right" } else { "left" }))
        }
        ChipSpec::WallSide => {
            let at = WALL_SIDES.iter().position(|s| *s == wall_side(f)).unwrap_or(0);
            ("side", json!(WALL_SIDES[(at + 1) % WALL_SIDES.len()]))
        }
        ChipSpec::Flip => ("flip", json!(!flipped(f))),
        ChipSpec::Engrave => ("operation", json!(if engraved(f) { "join" } else { "cut" })),
        ChipSpec::Align => ("align", json!(after(f, "align", &ALIGNS, "center"))),
        ChipSpec::Style => ("style", json!(after(f, "style", &crate::shell::text_fonts::STYLES, "regular"))),
        ChipSpec::Hollow => ("hollow", json!(!hollow(f))),
        ChipSpec::Keep => ("keep", json!(after(f, "keep", &KEEPS, "both"))),
    })
}

fn count(f: &Value, field: &str) -> usize {
    match f.get(field) {
        Some(Value::Array(a)) => a.len(),
        Some(Value::Null) | None => 0,
        Some(_) => 1,
    }
}

fn number(f: &Value, field: &str, absent: f64) -> String {
    crate::shell::history::format_value(f.get(field).and_then(Value::as_f64).unwrap_or(absent))
}

fn spacing(f: &Value) -> String {
    crate::prefs::units::current().spell_length(f.get("spacing").and_then(Value::as_f64).unwrap_or(0.0))
}

fn axis_name(f: &Value) -> String {
    match f.get("axis") {
        Some(Value::String(a)) => a.clone(),
        _ => i18n::t("tool.pattern.axisPicked"),
    }
}

/// FundaCAD 1's line while the tool waits for what it acts on, None to keep the generic target line.
pub fn pick_prompt(f: &Value, arm: &Target) -> Option<String> {
    Some(match (ty(f), arm.kind) {
        ("extrude", PickKind::Area) => i18n::t("tool.extrude.pick"),
        ("press-pull", PickKind::Face) if arm.field == "upTo" => i18n::t("tool.pressPull.pickStop"),
        ("press-pull", PickKind::Face) => i18n::t("tool.pressPull.pickFace"),
        ("draft", PickKind::Face) => i18n::t("tool.draft.pick"),
        ("thread", PickKind::Face) => i18n::t("tool.thread.pick"),
        ("emboss", PickKind::Area) => i18n::t("tool.emboss.profile"),
        ("emboss", PickKind::Face) => i18n::t("tool.emboss.pick"),
        ("textOnFace", PickKind::Face) => i18n::t("tool.textOnFace.pick"),
        ("shell", PickKind::Face) => tr!("tool.offsetFace.pick", mode = "shell"),
        ("offsetFace", PickKind::Face) => tr!("tool.offsetFace.pick", mode = "offsetFace"),
        ("thicken", PickKind::Face) => tr!("tool.offsetFace.pick", mode = "thicken"),
        ("fillet" | "chamfer", PickKind::Edge) if crate::ui::touch_prompt() => i18n::t("tool.fillet.tapEdge"),
        ("fillet" | "chamfer", PickKind::Edge) => i18n::t("tool.fillet.pickEdgeEsc"),
        ("datumPlane", _) if f.get("offset").and_then(Value::as_f64).is_some_and(|o| o != 0.0) => {
            i18n::t("tool.datum.offsetFrom")
        }
        ("datumPlane", _) => i18n::t("tool.datum.planeFrom"),
        ("split", _) if arm.field == "cutters" => i18n::t("tool.split.cutWith"),
        ("split", PickKind::Plane) => i18n::t("tool.split.cutBy"),
        ("patternPath" | "pipe", PickKind::Edge) => {
            tr!("tool.pattern.pickPath", touch = if crate::ui::touch_prompt() { "yes" } else { "no" })
        }
        ("joint", _) if arm.field == "to" => i18n::t("tool.joint.pickTo"),
        ("joint", _) => i18n::t("tool.joint.pickMoving"),
        _ => return None,
    })
}

/// FundaCAD 1's line once the popup is up: what to drag or type, the keys the tool answers, Enter and Esc. `pinned`
/// is an extrude whose operation Alt+O chose.
#[cfg(test)]
pub fn value_prompt(f: &Value, pinned: bool) -> Option<String> {
    carry_prompt(f, pinned, false)
}

/// `value_prompt` with `carry` set while the next pick carries on, FC1's promptProfile tail.
pub fn carry_prompt(f: &Value, pinned: bool, carry: bool) -> Option<String> {
    value_line(f, pinned, carry).map(|s| {
        let mut c = s.chars();
        c.next().map_or(String::new(), |h| h.to_uppercase().chain(c).collect())
    })
}

/// A Press/Pull resizing a round face, a full one asks for its diameter.
pub fn round_prompt(full: bool) -> String {
    match full {
        true => tr!("tool.pressPull.dragRound", q = "diameter", full = "no", removal = ""),
        false => i18n::t("tool.pressPull.dragSlant"),
    }
}

fn value_line(f: &Value, pinned: bool, carry: bool) -> Option<String> {
    let (on, profile) = if carry { ("yes", i18n::t("carry.promptProfile")) } else { ("no", String::new()) };
    let faces = count(f, "faces");
    let many = if faces > 1 { "yes" } else { "no" };
    Some(match ty(f) {
        "extrude" => {
            let op = match f.get("operation").and_then(Value::as_str).unwrap_or("new") {
                "join" => "join",
                "cut" => "cut",
                "intersect" => "intersect",
                _ => "new",
            };
            let sym = if f.get("symmetric").and_then(Value::as_bool) == Some(true) { "yes" } else { "no" };
            let key = if pinned { "tool.extrude.promptPinned" } else { "tool.extrude.prompt" };
            tr!(key, op = mode_word(op), sym = sym, carry = on, profile = profile.clone())
        }
        "press-pull" if count(f, "face") > 1 => {
            tr!("tool.pressPull.many", n = count(f, "face"), carry = on, profile = profile.clone())
        }
        "press-pull" => {
            let stop = match crate::tools::build::stop_pick(f, "t", false) {
                Some(_) => format!(" · {}", i18n::t("tool.pressPull.stopKey")),
                None => String::new(),
            };
            tr!("tool.pressPull.one", stop = stop, carry = on, profile = profile.clone())
        }
        "shell" => tr!("tool.offsetFace.prompt", many = many, n = faces, drag = "yes", q = "thickness", sym = "none"),
        "offsetFace" => {
            tr!("tool.offsetFace.prompt", many = many, n = faces, drag = "yes", q = "distance", sym = "none")
        }
        "thicken" => {
            let sym = if f.get("symmetric").and_then(Value::as_bool) == Some(true) { "on" } else { "off" };
            tr!("tool.offsetFace.prompt", many = many, n = faces, drag = "yes", q = "thickness", sym = sym)
        }
        "move" | "duplicate" => tr!("tool.move.bodyIdle", resize = ty(f) == "move"),
        "rib" => i18n::t("tool.rib.prompt"),
        "pipe" => i18n::t("tool.pipe.prompt"),
        "split" => tr!("tool.offsetFace.prompt", many = "no", n = 0, drag = "yes", q = "distance", sym = "none"),
        "joint" => i18n::t("tool.joint.prompt"),
        "mechanism" => match crate::tools::mechanism::drive_of(f)?.0 {
            "offset" => i18n::t("tool.mechanism.slide"),
            _ => i18n::t("tool.mechanism.turn"),
        },
        "thread" => return crate::tools::thread::prompt(f),
        "emboss" => i18n::t("tool.emboss.prompt"),
        "textOnFace" => {
            let text = f.get("text").and_then(Value::as_str).unwrap_or_default().trim();
            tr!("tool.textOnFace.typePrompt", mode = if engraved(f) { "engrave" } else { "emboss" }, text = text)
        }
        "datumPlane" => i18n::t("tool.datumPose.prompt"),
        "draft" => {
            let cycle = if crate::ui::fingers() { "no" } else { "yes" };
            tr!("tool.draft.prompt", many = many, n = faces, max = 60, axis = axis_name(f), cycle = cycle)
        }
        "patternLinear" => {
            let n = f.get("count").and_then(Value::as_f64).unwrap_or(1.0).round() as i64;
            let body = tr!("tool.pattern.linear", n = n, value = spacing(f), axis = axis_name(f));
            tr!("tool.pattern.promptLinear", lead = "no", sources = "", body = body, keys = "single")
        }
        "patternCircular" => {
            let n = f.get("count").and_then(Value::as_f64).unwrap_or(1.0).round() as i64;
            let picked = f.get("axisRef").is_some();
            let centre = matches!(f.get("axis"), Some(Value::Object(_)));
            let axis = if picked { i18n::t("tool.pattern.axisPicked") } else { axis_letter(f) };
            let body = tr!("tool.pattern.circular", n = n, value = number(f, "angle", 360.0), axis = axis);
            let where_ = if picked {
                "picked"
            } else if centre {
                "centre"
            } else {
                "origin"
            };
            let args: [(&str, i18n::Arg); 6] = [
                ("lead", "no".into()),
                ("sources", "".into()),
                ("note", "".into()),
                ("body", body.into()),
                ("where", where_.into()),
                ("keys", "single".into()),
            ];
            i18n::t_with("tool.pattern.promptCircular", &args)
        }
        "patternPath" => {
            let n = f.get("count").and_then(Value::as_f64).unwrap_or(1.0).round() as i64;
            let spread = if f.as_object().is_some_and(crate::tools::along::stepped) { "distance" } else { "even" };
            tr!("tool.pattern.promptPath", n = n, spread = spread, value = spacing(f))
        }
        "fillet" | "chamfer" if crate::ui::touch_prompt() => i18n::t("tool.fillet.tapValue"),
        kind @ ("fillet" | "chamfer") => {
            let profile = blend::prompt_profile(f);
            let args: [(&str, i18n::Arg); 7] = [
                ("kind", i18n::t(if kind == "fillet" { "tool.fillet" } else { "tool.chamfer" }).into()),
                ("n", crate::tools::treatment::edge_count(f).into()),
                ("field", crate::tools::treatment::size_field(kind).into()),
                ("profile", if profile.is_some() { "yes" } else { "no" }.into()),
                ("value", profile.unwrap_or_default().into()),
                ("param", "no".into()),
                ("name", "".into()),
            ];
            i18n::t_with("tool.fillet.popup", &args)
        }
        _ => return None,
    })
}

/// The world axis a circular pattern turns about, also when it runs through the part's middle.
fn axis_letter(f: &Value) -> String {
    match f.get("axis") {
        Some(Value::String(a)) => a.clone(),
        Some(Value::Object(o)) => {
            let dir: Vec<f64> =
                o.get("dir").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_f64).collect();
            ["X", "Y", "Z"]
                .iter()
                .enumerate()
                .find(|(k, _)| dir.get(*k).is_some_and(|d| d.abs() > 0.5))
                .map_or("Z".to_string(), |(_, n)| n.to_string())
        }
        _ => "Z".to_string(),
    }
}
