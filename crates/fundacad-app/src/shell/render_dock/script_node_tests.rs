use gpui::TestAppContext;
use serde_json::json;

use super::{line_span, now, pattern, put, row, said, text_of, with_ext, Writer};
use crate::i18n::t as t_;
use crate::shell::render_dock::shader_editor::pointer_tests::{rig, Rig, MATERIAL};
use crate::viewport::shader_graph::Edit;
use crate::viewport::shader_program::script::{CODE, STARTER, UNIT, UNIT_MM};

const RED: &str = "shader Red(output color c = 0) { c = color(1, 0, 0); }";

#[test]
fn a_line_is_marked_without_the_blanks_around_it() {
    let s = "one\n   two  \n\nfour";
    let of = |l| &s[line_span(s, l)];
    assert_eq!([of(1), of(2), of(3), of(4), of(9)], ["one", "two", "", "four", ""]);
    let ends = "a\n    ";
    assert_eq!(&ends[line_span(ends, 2)], "");
}

#[test]
fn a_saved_script_ends_in_osl() {
    for (from, to) in [("a", "a.osl"), ("a.osl", "a.osl"), ("a.OSL", "a.OSL"), ("a.b", "a.b.osl")] {
        assert_eq!(with_ext(from.into()), std::path::PathBuf::from(to));
    }
}

#[test]
fn a_file_is_read_as_the_editor_holds_text() {
    let dir = std::env::temp_dir().join(format!("fundacad-script-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let at = dir.join("a.osl");
    std::fs::write(&at, "\u{feff}a\r\nb").unwrap();
    assert_eq!(text_of(&at).unwrap(), "a\nb");
    std::fs::write(&at, vec![b' '; fundacad_osl::MAX_SOURCE + 1]).unwrap();
    assert!(text_of(&at).is_err());
    let wide = |of: fn(u16) -> [u8; 2]| "\u{feff}a\r\n\u{e4}".encode_utf16().flat_map(of).collect::<Vec<u8>>();
    for bytes in [wide(u16::to_le_bytes), wide(u16::to_be_bytes)] {
        std::fs::write(&at, bytes).unwrap();
        assert_eq!(text_of(&at).unwrap(), "a\n\u{e4}");
    }
    for bytes in [&b"caf\xe9"[..], b"\x7fELF\0\0", b"\xff\xfe\x00\xd8"] {
        std::fs::write(&at, bytes).unwrap();
        assert_eq!(text_of(&at).unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_way_to_fail_is_said_in_full() {
    use fundacad_osl::{Error, Script, Why};
    let bad = |s: &str| Script::read(s).err().unwrap();
    let of = |s: &str| s.to_string();
    let all = vec![bad("shader S(output color c = 0) { c = 1 }"), bad(""), bad("shader S(output color c = 0) { c = ")];
    let whys = vec![
        Why::Expected(of("a name"), of("the end of the line")),
        Why::Unexpected(of(")")),
        Why::Unknown(of("a")),
        Why::Arguments(of("a")),
        Why::Kind(of("a")),
        Why::Unsupported(of("a")),
        Why::Closure(of("a")),
        Why::Texture(of("a")),
        Why::Constant(of("a")),
        Why::Endless,
        Why::Long,
        Why::NoShader,
        Why::NoOutputs,
    ];
    for e in all.into_iter().chain(whys.into_iter().map(|why| Error { line: 3, why })) {
        let s = said(&e);
        assert!(!s.contains("shader.script") && !s.contains('{') && s.contains(&e.line.to_string()), "{s}");
    }
}

fn with_script<'a>(app: &'a mut TestAppContext) -> Option<(Rig<'a>, String)> {
    let mut r = rig(app)?;
    let vp = r.vp.clone();
    let add = Edit::Add { kind: "script".into(), pos: (-350., 300.) };
    r.cx.update(|_, cx| crate::shell::render_dock::shader_editor::edit(&vp, MATERIAL, add, None, cx));
    r.redraw();
    let id = r.id("script");
    Some((r, id))
}

impl Rig<'_> {
    fn write(&mut self, id: &str) {
        let vp = self.vp.clone();
        let id = id.to_string();
        self.cx.update(|window, cx| super::open(&vp, MATERIAL, &id, window, cx));
        self.redraw();
    }
    fn type_all(&mut self, s: &str) {
        let input = self.cx.update(|_, cx| now(cx).unwrap().input.clone());
        self.cx.update(|window, cx| {
            input.update(cx, |i, cx| {
                i.select_all(window, cx);
                i.replace(s.to_string(), window, cx);
            })
        });
        self.redraw();
    }
    fn writing(&mut self) -> bool {
        self.cx.update(|_, cx| now(cx).is_some())
    }
    fn code(&mut self, id: &str) -> String {
        self.graph().node(id).unwrap().text(CODE).unwrap_or(STARTER).to_string()
    }
}

#[gpui::test]
fn a_script_is_written_to_its_node_in_one_step(app: &mut TestAppContext) {
    let Some((mut r, id)) = with_script(app) else { return };
    let before = r.doc();
    r.write(&id);
    assert!(r.cx.debug_bounds("script-text").is_some(), "the window is drawn");
    r.type_all(RED);
    r.keys("ctrl-enter");
    assert!(!r.writing());
    assert_eq!(r.code(&id), RED);
    let g = r.graph();
    assert_eq!(row(&g, g.node(&id).unwrap()).text, "Red");
    r.undo();
    assert_eq!(r.doc(), before);
}

#[gpui::test]
fn text_that_does_not_read_stays_in_the_window(app: &mut TestAppContext) {
    let Some((mut r, id)) = with_script(app) else { return };
    r.write(&id);
    r.type_all("shader Red(output color c = 0) { c = nothing; }");
    r.keys("ctrl-enter");
    assert!(r.writing(), "there is nothing to draw yet");
    assert_eq!(r.code(&id), STARTER);
    r.type_all(RED);
    r.keys("ctrl-enter");
    assert_eq!(r.code(&id), RED);
}

#[gpui::test]
fn esc_closes_text_left_alone_and_asks_about_changed_text(app: &mut TestAppContext) {
    let Some((mut r, id)) = with_script(app) else { return };
    r.write(&id);
    r.keys("escape");
    assert!(!r.writing());
    r.write(&id);
    r.type_all(RED);
    r.keys("escape");
    assert!(r.writing(), "it asks first");
    assert_eq!(r.code(&id), STARTER);
}

#[gpui::test]
fn the_window_goes_with_its_node(app: &mut TestAppContext) {
    let Some((mut r, id)) = with_script(app) else { return };
    r.write(&id);
    r.undo();
    assert!(!r.has("script"));
    r.redraw();
    assert!(!r.writing());
}

#[gpui::test]
fn a_broken_script_warns_on_its_row(app: &mut TestAppContext) {
    let Some((mut r, id)) = with_script(app) else { return };
    let vp = r.vp.clone();
    let put = Edit::Params { id: id.clone(), values: vec![(CODE.into(), json!("shader S(\n"))] };
    r.cx.update(|_, cx| crate::shell::render_dock::shader_editor::edit(&vp, MATERIAL, put, None, cx));
    r.redraw();
    let g = r.graph();
    let shown = row(&g, g.node(&id).unwrap());
    assert!(shown.warns && shown.note.unwrap() != t_("shader.script.edit"));
    r.cx.update(|_, cx| assert!(cx.try_global::<Writer>().is_none_or(|w| w.0.is_none())));
}

#[gpui::test]
fn a_pattern_that_is_picked_brings_its_unit_along(app: &mut TestAppContext) {
    let Some((mut r, id)) = with_script(app) else { return };
    let before = r.doc();
    r.write(&id);
    assert!(r.cx.debug_bounds("script-pattern").is_some(), "the patterns are offered");
    for (name, _) in fundacad_osl::PATTERNS {
        let label = t_(&format!("shader.script.pattern.{name}"));
        assert!(!label.starts_with("shader."), "{name}");
        r.cx.update(|window, cx| put(pattern(name).unwrap(), Some(1.0), window, cx));
        r.redraw();
        assert!(r.cx.update(|_, cx| now(cx).unwrap().read.is_ok()), "{name} reads");
    }
    r.keys("ctrl-enter");
    let last = fundacad_osl::PATTERNS.last().unwrap().0;
    assert_eq!(r.code(&id), pattern(last).unwrap());
    let g = r.graph();
    assert_eq!(g.node(&id).unwrap().number(UNIT, UNIT_MM), 1.0);
    assert!(crate::viewport::shader_program::report(&g).undrawn.is_empty());
    r.undo();
    assert_eq!(r.doc(), before, "one step");
}

#[gpui::test]
fn a_pattern_taken_back_leaves_the_unit_of_the_script(app: &mut TestAppContext) {
    let Some((mut r, id)) = with_script(app) else { return };
    r.write(&id);
    r.cx.update(|window, cx| put(pattern("weave").unwrap(), Some(1.0), window, cx));
    r.redraw();
    r.type_all(&STARTER.replace("\r\n", "\n"));
    r.type_all(RED);
    r.keys("ctrl-enter");
    assert_eq!(r.code(&id), RED);
    assert!(r.graph().node(&id).unwrap().params.get(UNIT).is_none());
}

#[gpui::test]
fn undo_in_the_text_past_a_pattern_brings_back_the_unit_of_text_written_before_it(app: &mut TestAppContext) {
    let Some((mut r, id)) = with_script(app) else { return };
    r.write(&id);
    r.type_all(RED);
    r.cx.update(|window, cx| put(pattern("weave").unwrap(), Some(1.0), window, cx));
    r.redraw();
    let text = |r: &mut Rig| r.cx.update(|_, cx| now(cx).unwrap().input.read(cx).value().to_string());
    assert_eq!(text(&mut r), pattern("weave").unwrap());
    r.keys(if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" });
    assert_eq!(text(&mut r), RED);
    r.keys("ctrl-enter");
    assert_eq!(r.code(&id), RED);
    assert!(r.graph().node(&id).unwrap().params.get(UNIT).is_none());
}
