//! The Script node's script: what its row says about it, and the window it is written in or read from a file.

#[cfg(test)]
#[path = "script_node_tests.rs"]
mod tests;

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use fundacad_osl::{self as osl, Given, Script};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{
    Editor as CodeEditor, EditorState, InputEvent, TextDecoration, TextDecorationCollection,
};
use serde_json::json;

use super::picture_node::FileRow;
use super::shader_editor;
use crate::files::dialog::{file_dialog, may_replace, write_whole};
use crate::i18n::{t as t_, tr};
use crate::overlay::{self, Choice, Toast};
use crate::shell::modal::{action, button, modal_wide};
use crate::theme::{Theme, FS_SMALL, MONO_FONT, R_MD, S_1, S_2, S_4};
use crate::ui::select::Select;
use crate::ui::tokens::FS_12;
use crate::ui::{icon, text};
use crate::viewport::shader_graph::{Edit, Graph, Node};
use crate::viewport::shader_program::script;
use crate::viewport::Viewport;

const EXT: &str = "osl";
const W: f32 = 760.;
const H: f32 = 420.;
const PICK_W: f32 = 220.;
/// The unit the patterns to pick from are written in.
const PATTERN_UNIT: f32 = 1.0;

struct Open {
    vp: WeakEntity<Viewport>,
    /// The document it was opened in, another one closes it.
    opened: u64,
    material: String,
    node: String,
    input: Entity<EditorState>,
    /// What the node holds.
    start: String,
    /// What the text reads as.
    read: osl::Result<Script>,
    /// The unit that goes with the text, None to leave the node's.
    unit: Option<f32>,
    /// The unit each text so far went with, by its hash: undo and redo in the text go past a pattern.
    units: HashMap<u64, Option<f32>>,
    marks: TextDecorationCollection,
    focus: FocusHandle,
    back: Option<FocusHandle>,
    _events: Subscription,
}

#[derive(Default)]
struct Writer(Option<Open>);

impl Global for Writer {}

fn now(cx: &App) -> Option<&Open> {
    cx.try_global::<Writer>()?.0.as_ref()
}

/// A script with its loops and calls worked out as a node just added would.
fn check(source: &str) -> osl::Result<Script> {
    let s = Script::read(source)?;
    s.flat(&|_| Given::Default)?;
    Ok(s)
}

/// Why a script is not drawn, in the user's language, with the line it is on.
pub fn said(e: &osl::Error) -> String {
    // What a missing part was called, where it is words and not a sign of the language.
    let word = |w: &str| match w {
        "a name" => t_("shader.script.word.name"),
        "a type" => t_("shader.script.word.type"),
        "a shader or a function" => t_("shader.script.word.shader"),
        "the end of the line" => t_("shader.script.word.endOfLine"),
        "the end of the file" => t_("shader.script.word.endOfFile"),
        sign => sign.to_string(),
    };
    let (kind, a, b) = e.why.parts();
    let why = tr!(&format!("shader.script.error.{kind}"), a = word(a), b = word(b));
    tr!("shader.script.line", line = e.line as usize, why = why)
}

/// What the row of the script shows: its name, or that it is not drawn.
pub fn row(g: &Graph, n: &Node) -> FileRow {
    let name = script::of(n).and_then(|r| Some(r.script.as_ref().ok()?.name.clone()));
    match script::trouble(g, n) {
        Some(e) => {
            let text = tr!("shader.script.failed", line = e.line as usize);
            FileRow { text, warns: true, note: Some(said(&e)) }
        }
        None => {
            let name = name.unwrap_or_default();
            FileRow { text: name, warns: false, note: Some(t_("shader.script.edit")) }
        }
    }
}

/// Opens the script of `node` for writing.
pub fn open(vp: &Entity<Viewport>, material: &str, node: &str, window: &mut Window, cx: &mut App) {
    let Some((g, _)) = shader_editor::graph_of(vp, material, cx) else { return };
    let Some(n) = g.node(node).filter(|n| n.kind == script::SCRIPT) else { return };
    let start = n.text(script::CODE).unwrap_or(script::STARTER).replace("\r\n", "\n");
    let input = cx.new(|cx| EditorState::new(window, cx).line_number(true).folding(false).default_value(&start));
    let events = cx.subscribe(&input, |input, e: &InputEvent, cx| match e {
        InputEvent::Change => reread(&input, cx),
        InputEvent::PressEnter { secondary: true, .. } => apply(cx),
        _ => {}
    });
    let marks = input.update(cx, |i, cx| i.create_decorations_collection(vec![], cx));
    let back = window.focused(cx);
    let first = input.clone();
    window.defer(cx, move |window, cx| first.update(cx, |i, cx| i.focus(window, cx)));
    cx.set_global(Writer(Some(Open {
        vp: vp.downgrade(),
        opened: vp.read(cx).opened(),
        material: material.into(),
        node: node.into(),
        read: check(&start),
        unit: None,
        units: HashMap::from([(hash_of(&start), None)]),
        start,
        input,
        marks,
        focus: cx.focus_handle(),
        back,
        _events: events,
    })));
    mark(cx);
    cx.refresh_windows();
}

fn hash_of(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

fn reread(input: &Entity<EditorState>, cx: &mut App) {
    let text = input.read(cx).value();
    let (read, picked) = (check(&text), written_as(&text).is_some());
    if let Some(o) = cx.global_mut::<Writer>().0.as_mut() {
        o.read = read;
        let goes_with = if picked { Some(PATTERN_UNIT) } else { o.unit };
        o.unit = *o.units.entry(hash_of(&text)).or_insert(goes_with);
    }
    mark(cx);
    cx.refresh_windows();
}

/// The bytes of line `line`, counted from 1, without the blanks before it.
fn line_span(source: &str, line: u32) -> std::ops::Range<usize> {
    let mut at = 0;
    for (k, l) in source.split('\n').enumerate() {
        if k + 1 == line as usize {
            return at + (l.len() - l.trim_start().len())..at + l.trim_end().len().max(l.len() - l.trim_start().len());
        }
        at += l.len() + 1;
    }
    source.len()..source.len()
}

/// Underlines the line the script fails on.
fn mark(cx: &mut App) {
    let ink = crate::theme::ActiveTheme::theme(cx).warn;
    let Some(o) = now(cx) else { return };
    let span = o.read.as_ref().err().map(|e| line_span(&o.input.read(cx).value(), e.line)).filter(|s| !s.is_empty());
    let under = UnderlineStyle { thickness: px(crate::ui::tokens::BORDER), color: Some(ink.into()), wavy: true };
    let look = HighlightStyle { underline: Some(under), ..HighlightStyle::default() };
    let marks = o.marks.clone();
    marks.set(span.into_iter().map(|s| TextDecoration::new(s, look)).collect(), cx);
}

fn changed(cx: &App) -> bool {
    now(cx).is_some_and(|o| o.input.read(cx).value().as_ref() != o.start)
}

/// Writes the text to its node, one undo step. Text that does not read or cannot be written now stays in the window.
fn apply(cx: &mut App) {
    let Some(o) = now(cx).filter(|o| o.read.is_ok()) else { return };
    let (vp, material, id) = (o.vp.upgrade(), o.material.clone(), o.node.clone());
    let (code, unit) = (o.input.read(cx).value().to_string(), o.unit);
    if changed(cx) {
        if let Some(vp) = vp {
            let mut values = vec![(script::CODE.to_string(), json!(code))];
            values.extend(unit.map(|u| (script::UNIT.to_string(), json!(u))));
            if !shader_editor::edit(&vp, &material, Edit::Params { id, values }, None, cx) {
                return overlay::toast(cx, Toast::error(t_("shader.script.busy")));
            }
            vp.update(cx, |v, _| v.close_step());
        }
    }
    forget(cx);
}

/// Closes the window with the text as it is.
pub fn forget(cx: &mut App) {
    if now(cx).is_none() {
        return;
    }
    let o = cx.global_mut::<Writer>().0.take();
    cx.refresh_windows();
    let Some(back) = o.and_then(|o| o.back) else { return };
    cx.defer(move |cx| {
        if let Some(w) = cx.active_window() {
            let _ = w.update(cx, |_, window, cx| window.focus(&back, cx));
        }
    });
}

/// Closes the window, after a question when there is text to lose.
fn leave(window: &mut Window, cx: &mut App) {
    if !changed(cx) {
        return forget(cx);
    }
    let choices =
        vec![Choice::danger(t_("document.discard.label")).icon("trash"), Choice::plain(t_("shader.script.keep"))];
    let answer = overlay::confirm(window, cx, t_("shader.script.discard"), choices);
    cx.spawn(async move |cx| {
        if answer.recv().await == Ok(Some(0)) {
            cx.update(forget);
        }
    })
    .detach();
}

fn failed(key: &str, path: &Path, e: &std::io::Error, cx: &mut App) {
    let why = tr!(key, path = path.display().to_string(), error = e.to_string());
    overlay::toast(cx, Toast::error(why));
}

/// The text of a script file, as an editor holds it.
pub fn text_of(path: &Path) -> std::io::Result<String> {
    let len = std::fs::metadata(path)?.len();
    if len > osl::MAX_SOURCE as u64 {
        return Err(std::io::Error::new(std::io::ErrorKind::FileTooLarge, t_("shader.script.tooLarge")));
    }
    let bytes = std::fs::read(path)?;
    let wide = |of: fn([u8; 2]) -> u16| -> Vec<u16> { bytes[2..].chunks_exact(2).map(|b| of([b[0], b[1]])).collect() };
    let text = match bytes.as_slice() {
        [0xff, 0xfe, ..] => String::from_utf16(&wide(u16::from_le_bytes)).ok(),
        [0xfe, 0xff, ..] => String::from_utf16(&wide(u16::from_be_bytes)).ok(),
        _ => String::from_utf8(bytes).ok(),
    };
    let text = text.filter(|t| !t.contains('\0'));
    let text = text.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, t_("shader.script.notText")))?;
    Ok(text.trim_start_matches('\u{feff}').replace("\r\n", "\n"))
}

/// Puts `text` in place of what is written, which Undo in the text brings back.
fn put(text: String, unit: Option<f32>, window: &mut Window, cx: &mut App) {
    let Some(o) = cx.global_mut::<Writer>().0.as_mut() else { return };
    o.unit = unit;
    let input = o.input.clone();
    input.update(cx, |i, cx| {
        i.select_all(window, cx);
        i.replace(text, window, cx);
        i.set_cursor_position(gpui_kit::component::input::Position::new(0, 0), window, cx);
    });
}

/// The pattern `name` of the ones to pick from.
fn pattern(name: &str) -> Option<String> {
    let (_, text) = osl::PATTERNS.iter().find(|p| p.0 == name)?;
    Some(text.replace("\r\n", "\n"))
}

/// The name of the pattern `text` is.
fn written_as(text: &str) -> Option<&'static str> {
    osl::PATTERNS.iter().map(|p| p.0).find(|p| pattern(p).is_some_and(|t| t == text))
}

/// The patterns to pick from, showing the one the text is.
fn patterns(written: &str) -> impl IntoElement {
    let all = osl::PATTERNS
        .iter()
        .map(|p| crate::ui::choice_list::Choice::new(p.0, t_(&format!("shader.script.pattern.{}", p.0))));
    let shown = written_as(written).map_or_else(|| t_("shader.script.pick"), str::to_string);
    let pick = |name: &SharedString, window: &mut Window, cx: &mut App| {
        if let Some(text) = pattern(name) {
            put(text, Some(PATTERN_UNIT), window, cx);
        }
    };
    div()
        .debug_selector(|| "script-pattern".into())
        .w(px(PICK_W))
        .child(Select::new("script-pattern", all.collect(), shown).on_change(pick))
}

fn load(window: &mut Window, cx: &mut App) {
    let Some(input) = now(cx).map(|o| o.input.clone()) else { return };
    let dialog = file_dialog(window).set_title(t_("shader.script.open")).add_filter(t_("shader.script.filter"), &[EXT]);
    let on = window.window_handle();
    cx.spawn(async move |cx| {
        let Some(picked) = dialog.pick_file().await else { return };
        let path = picked.path().to_path_buf();
        let from = path.clone();
        let read = cx.background_spawn(async move { text_of(&from) }).await;
        let _ = on.update(cx, |_, window, cx| match read {
            Ok(s) if now(cx).is_some_and(|o| o.input == input) => put(s, None, window, cx),
            Ok(_) => {}
            Err(e) => failed("files.readFailed", &path, &e, cx),
        });
    })
    .detach();
}

/// `path` ending in .osl, which a save dialog may have left off.
fn with_ext(path: PathBuf) -> PathBuf {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXT)) {
        return path;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    path.with_file_name(format!("{name}.{EXT}"))
}

fn save(window: &mut Window, cx: &mut App) {
    let Some(o) = now(cx) else { return };
    let source = o.input.read(cx).value().to_string();
    let name = o.read.as_ref().map_or("script", |s| s.name.as_str()).to_string();
    let dialog = file_dialog(window)
        .set_title(t_("shader.script.save"))
        .add_filter(t_("shader.script.filter"), &[EXT])
        .set_file_name(format!("{name}.{EXT}"));
    window
        .spawn(cx, async move |cx| {
            let Some(picked) = dialog.save_file().await else { return };
            let path = with_ext(picked.path().to_path_buf());
            if !may_replace(picked.path(), &path, cx).await {
                return;
            }
            let at = path.clone();
            let written = cx.background_spawn(async move { write_whole(&at, &source) }).await;
            if let Err(e) = written {
                let _ = cx.update(|_, cx| failed("files.writeFailed", &path, &e, cx));
            }
        })
        .detach();
}

/// Whether the node being written is still there in the document it was opened in.
fn lives(cx: &App) -> bool {
    let there = |o: &Open| {
        let vp = o.vp.upgrade()?;
        let (g, _) = shader_editor::graph_of(&vp, &o.material, cx)?;
        Some(vp.read(cx).opened() == o.opened && g.node(&o.node).is_some_and(|n| n.kind == script::SCRIPT))
    };
    now(cx).and_then(there).unwrap_or(false)
}

/// Drawn by the shell over everything but the questions.
pub fn view(t: &Theme, cx: &mut App) -> Option<AnyElement> {
    now(cx)?;
    if !lives(cx) {
        forget(cx);
        return None;
    }
    let dirty = changed(cx);
    let o = now(cx)?;
    let (glyph, ink, says) = match &o.read {
        Ok(s) => {
            let says =
                tr!("shader.script.reads", name = s.name.clone(), inputs = s.inputs.len(), outputs = s.outputs.len());
            ("check", t.text_mute, says)
        }
        Err(e) => ("warning", t.warn, said(e)),
    };
    let ready = o.read.is_ok();
    let code = div()
        .debug_selector(|| "script-text".into())
        .h(px(H))
        .min_h_0()
        .rounded(px(R_MD))
        .squircle()
        .border_1()
        .border_color(if ready { t.control_edge } else { t.warn })
        .bg(t.raised)
        .overflow_hidden()
        .child(
            CodeEditor::new(&o.input)
                .aria_label(t_("shader.node.script"))
                .appearance(false)
                .bordered(false)
                .h(relative(1.))
                .font_family(MONO_FONT)
                .text_size(px(FS_12)),
        );
    let line =
        div().flex().items_center().gap(px(S_2)).min_h(px(S_4)).child(icon(glyph, S_4, ink)).child(
            text(t, FS_SMALL).flex_1().min_w_0().text_color(if ready { t.text_dim } else { t.warn }).child(says),
        );
    let files = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(S_2))
        .child(patterns(&o.input.read(cx).value()))
        .child(action(t, "script-open", "open", t_("shader.script.open"), false, true).on_click(|_, w, cx| load(w, cx)))
        .child(
            action(t, "script-save", "save", t_("shader.script.save"), false, true).on_click(|_, w, cx| save(w, cx)),
        );
    let body = div().flex().flex_col().min_h_0().gap(px(S_2)).child(files).child(code).child(line.py(px(S_1)));
    let takes = ready && dirty;
    let buttons = vec![
        button(t, "script-cancel", t_("common.cancel"), false, true)
            .on_click(|_, window, cx| leave(window, cx))
            .into_any_element(),
        action(t, "script-apply", "check", t_("shader.script.apply"), true, takes)
            .when(takes, |b| b.on_click(|_, _, cx| apply(cx)))
            .into_any_element(),
    ];
    Some(modal_wide(t, W, &o.focus, t_("shader.node.script"), body, buttons, leave).into_any_element())
}
