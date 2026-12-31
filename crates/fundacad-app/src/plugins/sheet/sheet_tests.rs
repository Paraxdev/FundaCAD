use serde_json::{json, Value};

use super::host::Look;
use super::paint::{chords, dashed};
use super::{flats, glyphs, parse, Anchor, Curve, Mark, Part, Pen, Sheet, Tone};

fn read(v: Value) -> Result<Sheet, String> {
    parse(v.as_object().unwrap(), "sheet")
}

fn with(marks: Value) -> Result<Sheet, String> {
    read(json!({"width": 297, "height": 210, "marks": marks}))
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn every_kind_of_mark_reads_with_its_defaults() {
    let s = with(json!([
        {"line": [0, 0, 10, 0, 10, 5], "close": true, "width": 0.5, "dash": [3, 1], "tone": "dim"},
        {"arc": [5, 5, 2, 0, 360]},
        {"fill": [0, 0, 1, 0, 1, 1], "tone": "accent"},
        {"text": "Ø16", "at": [4, 6], "size": 2.5, "turn": 90, "anchor": "middle"},
        {"outline": 7, "view": 1, "part": "hidden", "at": [50, 60], "scale": 2},
        {"area": "v:front", "at": [1, 2], "size": [3, 4], "picked": true},
        {"segments": [0, 0, 1, 0, 5, 5, 6, 5], "width": 0.3},
    ]))
    .unwrap();
    assert_eq!((s.width, s.height, s.track, s.marks.len()), (297., 210., false, 7));
    let Mark::Line { points, close: true, pen } = &s.marks[0] else { panic!("{:?}", s.marks[0]) };
    assert_eq!(points[2], [10., 5.]);
    assert_eq!((pen.width, pen.dash.as_slice(), pen.tone), (0.5, &[3., 1.][..], Tone::Dim));
    let Mark::Arc { pen, .. } = &s.marks[1] else { panic!() };
    assert_eq!((pen.width, pen.dash.len(), pen.tone), (0.25, 0, Tone::Ink));
    assert!(matches!(&s.marks[3], Mark::Text { anchor: Anchor::Middle, turn, .. } if *turn == 90.));
    assert!(matches!(&s.marks[4], Mark::Outline { request: 7, view: 1, part: Part::Hidden, .. }));
    assert!(matches!(&s.marks[6], Mark::Segments { ends, .. } if ends.len() == 4 && ends[2] == [5., 5.]));
}

#[test]
fn a_page_of_too_many_dashes_goes_on_in_whole_lines() {
    let pen = |dash: &[f32]| Pen { width: 0.25, dash: dash.to_vec(), tone: Tone::Ink };
    let mut left = 100.0;
    assert!(!dashed(&pen(&[]), 1e9, &mut left));
    assert!(dashed(&pen(&[3., 1.]), 100.0, &mut left));
    assert_eq!(left, 50.0);
    assert!(!dashed(&pen(&[0.1, 0.1]), 100.0, &mut left), "it would take 1000");
    assert!(dashed(&pen(&[3., 1.]), 100.0, &mut left), "a short one still fits");
}

#[test]
fn a_mark_that_does_not_read_refuses_the_page_and_says_where() {
    let bad = |m: Value| with(json!([{"arc": [0, 0, 1, 0, 90]}, m])).unwrap_err();
    for m in [
        json!({"line": [0, 0]}),
        json!({"line": [0, 0, 1]}),
        json!({"line": [0, 0, 1, "x"]}),
        json!({"line": [0, 0, 1, 1], "width": 0}),
        json!({"line": [0, 0, 1, 1], "dash": [1, 0]}),
        json!({"line": [0, 0, 1, 1], "dash": [1, 0.01]}),
        json!({"segments": [0, 0, 1, 1, 2, 2]}),
        json!({"segments": [0, 0, 1, 1], "close": true}),
        json!({"line": [0, 0, 1, 1], "tone": "red"}),
        json!({"line": [0, 0, 1, 1], "colour": "red"}),
        json!({"arc": [0, 0, 1]}),
        json!({"fill": [0, 0, 1, 1]}),
        json!({"text": "a", "at": [0, 0]}),
        json!({"text": "a", "at": [0, 0], "size": -1}),
        json!({"outline": -1, "view": 0, "at": [0, 0]}),
        json!({"area": "a", "at": [0, 0]}),
        json!({"star": 1}),
        json!(3),
    ] {
        let why = bad(m.clone());
        assert!(why.starts_with("sheet.marks[1]"), "{m} says {why}");
    }
}

#[test]
fn a_page_needs_a_size_that_a_screen_can_hold() {
    assert!(read(json!({"width": 0, "height": 10})).is_err());
    assert!(read(json!({"height": 10})).is_err());
    assert!(read(json!({"width": 10, "height": 5001})).is_err());
    assert!(read(json!({"width": 10, "height": 10, "marks": {}})).is_err());
    assert!(read(json!({"width": 10, "height": 10, "track": 1})).is_err());
    assert!(read(json!({"width": 10, "height": 10, "track": true})).unwrap().track);
}

#[test]
fn the_topmost_area_under_the_pointer_is_found() {
    let s = with(json!([
        {"area": "under", "at": [0, 0], "size": [20, 20]},
        {"area": "over", "at": [10, 10], "size": [20, 20]},
    ]))
    .unwrap();
    assert_eq!(s.area_at([5., 5.]), Some("under"));
    assert_eq!(s.area_at([15., 15.]), Some("over"));
    assert_eq!(s.area_at([40., 5.]), None);
}

#[test]
fn the_engines_answer_reads_and_skips_what_it_does_not_know() {
    let reply = json!({"views": [{
        "visible": [["line", 0, 0, 1, 0], ["circle", 1, 2, 3], ["arc", 0, 0, 1, 0.5, 1], ["spline", 1], ["line", 1]],
        "hidden": [["poly", 0, 0, 1, 1, 2, 0]],
    }, {}]});
    let f = flats(reply.as_object().unwrap());
    assert_eq!(f.len(), 2);
    assert_eq!(f[0].part(Part::Visible).len(), 3);
    assert_eq!(f[0].visible[1], Curve::Arc([1., 2., 3., 0., std::f32::consts::TAU]));
    assert_eq!(f[0].hidden[0], Curve::Poly(vec![[0., 0.], [1., 1.], [2., 0.]]));
    assert!(f[0].smooth.is_empty() && f[1].visible.is_empty());
    assert!(flats(json!({}).as_object().unwrap()).is_empty());
}

#[test]
fn the_whole_page_fits_what_stands_clear_of_the_stage() {
    let page = [420., 297.];
    let sides = [
        ([1200., 800.], [66., 324., 24., 24.]),
        ([1200., 400.], [66., 324., 12., 12.]),
        ([412., 846.], [66., 12., 440., 12.]),
    ];
    for (stage, [top, right, bottom, left]) in sides {
        let l = Look::fit(page, stage, gpui::Edges { top, right, bottom, left });
        let from = [l.from[0] + stage[0] / 2., l.from[1] + stage[1] / 2.];
        let to = [from[0] + page[0] * l.zoom, from[1] + page[1] * l.zoom];
        assert!(from[0] >= left - 0.1 && to[0] <= stage[0] - right + 0.1, "{stage:?}: {from:?} to {to:?}");
        assert!(from[1] >= top - 0.1 && to[1] <= stage[1] - bottom + 0.1, "{stage:?}: {from:?} to {to:?}");
        let gap = [stage[0] - right - left - page[0] * l.zoom, stage[1] - top - bottom - page[1] * l.zoom];
        assert!(gap[0].min(gap[1]).abs() < 0.1, "{stage:?} leaves {gap:?} on both sides");
    }
}

#[test]
fn a_zoom_keeps_the_point_under_the_pointer_and_has_two_ends() {
    let l = Look::fit([420., 297.], [1200., 800.], gpui::Edges::all(24.));
    let at = [130., -70.];
    let under = |l: Look| [(at[0] - l.from[0]) / l.zoom, (at[1] - l.from[1]) / l.zoom];
    let near_in = l.zoomed(0.7, at, 0.1);
    assert!(near_in.zoom > l.zoom);
    let (a, b) = (under(l), under(near_in));
    assert!((a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01, "{a:?} and {b:?}");
    assert!(near(l.zoomed(-50., at, 0.5).zoom, 0.5));
    assert!(near(l.zoomed(50., at, 0.5).zoom, 60.));
}

#[test]
fn a_page_pushed_away_keeps_a_corner_on_the_stage() {
    let (page, stage) = ([420., 297.], [1200., 800.]);
    let l = Look::fit(page, stage, gpui::Edges::all(24.));
    for by in [[9000., 0.], [-9000., 0.], [0., 9000.], [0., -9000.]] {
        let h = l.panned(by).held(page, stage);
        for k in 0..2 {
            let (from, to) = (h.from[k], h.from[k] + page[k] * h.zoom);
            assert!(from <= stage[k] / 2. - 23. && to >= 23. - stage[k] / 2., "{by:?} leaves {from} to {to}");
        }
    }
}

#[test]
fn a_larger_arc_takes_more_chords_within_bounds() {
    use std::f32::consts::TAU;
    assert!(chords(400., TAU) > chords(10., TAU));
    assert!(chords(0., TAU) >= 2 && chords(1e7, TAU) <= 256);
    assert!(chords(100., 0.) >= 2);
}

#[test]
fn the_bundled_face_letters_a_dimension_and_leaves_other_scripts_to_the_system() {
    assert_eq!(glyphs::glyphs("Ø16.5 ±0.1°").map(|g| g.len()), Some(11));
    assert!(glyphs::glyphs("鋼").is_none());
    let face = glyphs::face();
    let em = f32::from(face.units_per_em());
    let advance = f32::from(face.glyph_hor_advance(face.glyph_index('0').unwrap()).unwrap()) / em;
    assert!((advance - glyphs::ADVANCE).abs() < 0.005, "{advance}");
    let capital = f32::from(face.capital_height().unwrap()) / em;
    assert!((capital - glyphs::CAPITAL).abs() < 0.005, "{capital}");
}
