use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::desk::{Ask, Desk, Kind, Mode};
use crate::flat::{self, Flat, P};
use crate::layout::{layout, Layout, Seen};
use crate::model::{read, Along, Anchor, Drawing, Hold, Projection, Side, Standard, Unit, What};
use crate::paper::{self, Rect};
use crate::{dims, tree, words};

const LOCALES: [&str; 6] = ["en", "de", "es", "fr", "ja", "zh-CN"];
const FONT: &[u8] = include_bytes!("../../assets/fonts/jetbrains-mono-400.ttf");

fn say(key: &str) -> String {
    words("en").get(key).cloned().unwrap_or_else(|| key.to_owned())
}

/// A plate with one round hole standing in it, as the engine tells of it.
#[derive(Clone, Copy)]
struct Plate {
    size: [f64; 3],
    hole: Option<[f64; 3]>,
}

const PLATE: Plate = Plate { size: [100.0, 60.0, 20.0], hole: Some([30.0, 20.0, 8.0]) };

impl Plate {
    fn view(&self, side: Side) -> Value {
        let [w, d, h] = self.size;
        let (a, b) = match side {
            Side::Front | Side::Back => (w, h),
            Side::Left | Side::Right => (d, h),
            Side::Top | Side::Bottom => (w, d),
            Side::Iso => ((w + d) * 0.7, h + (w + d) * 0.4),
        };
        let edges = [[0.0, 0.0, a, 0.0], [a, 0.0, a, b], [a, b, 0.0, b], [0.0, b, 0.0, 0.0]];
        let mut visible: Vec<Value> = edges.iter().map(|e| json!(["line", e[0], e[1], e[2], e[3]])).collect();
        let (mut hidden, mut centers, mut axes) = (Vec::new(), Vec::new(), Vec::new());
        if let Some([x, y, r]) = self.hole {
            match side {
                Side::Top | Side::Bottom => {
                    visible.push(json!(["circle", x, y, r]));
                    centers.push(json!([x, y, r]));
                }
                Side::Iso => {}
                _ => {
                    let m = if matches!(side, Side::Front | Side::Back) { x } else { y };
                    hidden.extend([m - r, m + r].map(|x| json!(["line", x, 0.0, x, h])));
                    axes.push(json!([m, 0.0, m, h]));
                }
            }
        }
        json!({"visible": visible, "smooth": [], "hidden": hidden, "centers": centers, "axes": axes, "bounds": [0.0, 0.0, a, b], "exact": true})
    }

    fn reply(&self, sides: &[Side]) -> String {
        json!({"views": sides.iter().map(|s| self.view(*s)).collect::<Vec<_>>()}).to_string()
    }

    fn seen(&self, d: &Drawing) -> Seen {
        let sides: Vec<Side> = d.views.iter().map(|v| v.side).collect();
        let flats = flat::views(&self.reply(&sides)).unwrap();
        Seen { sides, flats }
    }
}

fn answer(desk: &mut Desk, id: u64, plate: Plate) {
    desk.asked(id);
    let sides = desk.waiting.clone().unwrap().1;
    assert!(desk.answered(id, true, &plate.reply(&sides)));
}

/// The form of a new drawing is up.
fn asking(new: Drawing) -> Desk {
    let mut desk = Desk::default();
    desk.new = Some(new);
    desk
}

fn opened(standard: Standard) -> Desk {
    let mut desk = asking(Drawing::new(standard));
    let asks = desk.panel("create", "press", &Value::Null);
    assert!(matches!(asks.as_slice(), [Ask::Store("step.create"), Ask::Outline(_)]), "{asks:?}");
    answer(&mut desk, 1, PLATE);
    desk
}

fn rect(l: &Layout, side: Side) -> Rect {
    l.views.iter().find(|v| v.side == side).unwrap().rect
}

/// The page point of a model point in a view of the open drawing.
fn page_point(desk: &Desk, side: Side, p: P) -> P {
    let l = layout(desk.drawing().unwrap(), &desk.seen);
    let placed = l.views.iter().find(|v| v.side == side).unwrap();
    placed.to_page(&desk.seen.flats[placed.view], p)
}

fn press(desk: &mut Desk, at: P) -> Vec<Ask> {
    desk.sheet("press", &json!({"area": "", "at": at, "reach": 2.0, "clicks": 1})).0
}

fn lengths(desk: &Desk) -> Vec<f64> {
    desk.live().iter().map(|d| dims::length(&d.what)).collect()
}

#[test]
fn both_projections_put_each_view_on_its_side_of_the_front_view() {
    for (projection, below) in [(Projection::First, true), (Projection::Third, false)] {
        let mut d = Drawing { projection, paper: "A2".into(), ..Drawing::default() };
        d.toggle(Side::Right);
        d.toggle(Side::Bottom);
        let l = layout(&d, &PLATE.seen(&d));
        assert!(l.fits);
        let front = rect(&l, Side::Front).middle();
        let (top, bottom) = (rect(&l, Side::Top).middle(), rect(&l, Side::Bottom).middle());
        let (left, right) = (rect(&l, Side::Left).middle(), rect(&l, Side::Right).middle());
        assert_eq!((top[1] > front[1], bottom[1] < front[1]), (below, below));
        assert_eq!((left[0] > front[0], right[0] < front[0]), (below, below));
        for (a, b) in [(top[0], front[0]), (bottom[0], front[0]), (left[1], front[1]), (right[1], front[1])] {
            assert!((a - b).abs() < 1e-9, "the views line up");
        }
    }
}

#[test]
fn views_of_any_size_stay_in_the_frame_apart_and_off_the_title_block() {
    let shapes = [[100.0, 60.0, 20.0], [4.0, 3.0, 900.0], [2500.0, 40.0, 40.0], [0.6, 0.4, 0.2], [80.0, 80.0, 80.0]];
    for standard in [Standard::Iso, Standard::Ansi] {
        for size in shapes {
            for (paper, ..) in paper::sizes(standard) {
                for upright in [false, true] {
                    let d = Drawing { paper: (*paper).into(), upright, ..Drawing::new(standard) };
                    let seen = Plate { size, hole: None }.seen(&d);
                    let l = layout(&d, &seen);
                    assert!(l.fits, "{standard:?} {paper} {upright} {size:?}");
                    let (frame, title) = (paper::frame(&d), paper::title_block(&d));
                    for (i, v) in l.views.iter().enumerate() {
                        assert!(frame.holds(&v.rect) && !v.rect.meets(&title), "{paper} {upright} {size:?} {v:?}");
                        assert!(l.views[i + 1..].iter().all(|o| !o.rect.meets(&v.rect)));
                    }
                    let all = paper::scales(standard);
                    let i = all.iter().position(|s| *s == l.scale).unwrap();
                    if i > 0 {
                        let larger = Drawing { scale: Some(all[i - 1]), ..d.clone() };
                        assert!(!layout(&larger, &seen).fits, "{paper} {size:?} takes the largest scale");
                    }
                }
            }
        }
    }
}

#[test]
fn a_scale_too_large_for_the_sheet_still_draws_and_says_so() {
    let d = Drawing { scale: Some([50, 1]), ..Drawing::default() };
    let l = layout(&d, &PLATE.seen(&d));
    assert!(!l.fits);
    assert_eq!((l.views.len(), l.scale), (4, [50, 1]));
}

#[test]
fn lengths_are_written_as_the_standard_wants_them() {
    let iso = Drawing::default();
    let ansi = Drawing::new(Standard::Ansi);
    for (mm, want) in [(12.0, "12"), (12.5, "12.5"), (0.5, "0.5"), (12.345, "12.35"), (100.0, "100")] {
        assert_eq!(dims::written(mm, &iso), want);
    }
    assert_eq!(dims::written(0.5, &Drawing { comma: true, ..iso.clone() }), "0,5");
    assert_eq!(dims::written(100.0, &Drawing { precision: 0, ..iso }), "100");
    for (mm, want) in [(25.4, "1.000"), (12.7, ".500"), (38.1, "1.500")] {
        assert_eq!(dims::written(mm, &ansi), want);
    }
}

#[test]
fn two_ends_a_round_shape_and_an_edge_are_measured() {
    let mut desk = opened(Standard::Iso);
    assert_eq!(desk.panel("mode", "change", &json!("measure")), Vec::new());
    let (a, b) = (page_point(&desk, Side::Front, [0.0, 0.0]), page_point(&desk, Side::Front, [100.0, 0.0]));
    assert_eq!(press(&mut desk, a), Vec::new());
    assert!(desk.first.is_some());
    assert_eq!(press(&mut desk, b), vec![Ask::Store("step.dimension")]);
    let rim = page_point(&desk, Side::Top, [30.0 + 8.0 * 0.6, 20.0 + 8.0 * 0.8]);
    assert_eq!(press(&mut desk, rim), vec![Ask::Store("step.dimension")]);
    let edge = page_point(&desk, Side::Left, [0.0, 7.0]);
    assert_eq!(press(&mut desk, edge), vec![Ask::Store("step.dimension")]);
    assert_eq!(lengths(&desk), vec![100.0, 16.0, 20.0]);
    let d = desk.drawing().unwrap();
    assert_eq!(dims::label(&d.dims[1].what, d), "Ø16");
    assert!(matches!(d.dims[0].what, What::Length { along: Along::X, .. }));
    let iso = rect(&layout(d, &desk.seen), Side::Iso).middle();
    assert_eq!(press(&mut desk, iso), vec![Ask::Tell("hint.pictorial")]);
}

#[test]
fn escape_steps_back_out_of_a_measurement_and_then_leaves() {
    let mut desk = opened(Standard::Iso);
    desk.panel("mode", "change", &json!("measure"));
    let a = page_point(&desk, Side::Front, [0.0, 0.0]);
    press(&mut desk, a);
    let key = json!({"key": "escape"});
    assert_eq!(desk.sheet("key", &key), (Vec::new(), true));
    assert!(desk.first.is_none() && desk.mode == Mode::Measure);
    assert_eq!(desk.sheet("key", &key), (Vec::new(), true));
    assert_eq!(desk.mode, Mode::Arrange);
    assert_eq!(desk.sheet("key", &key).0, vec![Ask::Close]);
}

#[test]
fn overall_dimensions_come_once_and_follow_the_model() {
    let mut desk = opened(Standard::Iso);
    assert_eq!(desk.panel("overall", "press", &Value::Null), vec![Ask::Store("step.dimension")]);
    let sorted = |desk: &Desk| {
        let mut l = lengths(desk);
        l.sort_by(f64::total_cmp);
        l
    };
    assert_eq!(sorted(&desk), vec![20.0, 60.0, 100.0]);
    let ids: BTreeSet<u32> = desk.live().iter().map(|d| d.id).collect();
    assert_eq!(ids.len(), 3);
    assert_eq!(desk.panel("overall", "press", &Value::Null), vec![Ask::Tell("hint.overallThere")]);

    let grown = Plate { size: [140.0, 75.0, 12.0], ..PLATE };
    answer(&mut desk, 2, grown);
    assert_eq!(sorted(&desk), vec![12.0, 75.0, 140.0]);
    assert!(desk.lost.is_empty());
}

#[test]
fn a_dimension_of_a_hole_follows_it_and_is_lost_with_it() {
    let mut desk = opened(Standard::Iso);
    desk.panel("mode", "change", &json!("measure"));
    let rim = page_point(&desk, Side::Top, [30.0 + 8.0 * 0.6, 20.0 + 8.0 * 0.8]);
    press(&mut desk, rim);
    answer(&mut desk, 2, Plate { hole: Some([31.0, 20.5, 9.0]), ..PLATE });
    assert_eq!(lengths(&desk), vec![18.0]);
    answer(&mut desk, 3, Plate { hole: None, ..PLATE });
    assert_eq!((lengths(&desk), desk.lost.clone()), (vec![], vec![1]));
    assert_eq!(desk.drawing().unwrap().dims.len(), 1, "it comes back when the hole does");
    answer(&mut desk, 4, PLATE);
    assert_eq!(lengths(&desk), vec![16.0]);
    answer(&mut desk, 5, Plate { hole: None, ..PLATE });
    assert_eq!(desk.panel("lostDelete", "press", &Value::Null), vec![Ask::Store("step.dimensionDelete")]);
    assert!(desk.drawing().unwrap().dims.is_empty() && desk.lost.is_empty());
}

#[test]
fn a_dimension_pulled_past_a_corner_measures_the_other_way() {
    let d = Drawing::default();
    let seen = PLATE.seen(&d);
    let l = layout(&d, &seen);
    let placed = l.views.iter().find(|v| v.side == Side::Front).unwrap();
    let flat: &Flat = &seen.flats[placed.view];
    let end = |at| Anchor { hold: Hold::End, at };
    let mut dim = dims::new_length(1, end([0.0, 0.0]), end([100.0, 20.0]), placed, flat).unwrap();
    let ([x0, y0, x1, y1], m) = (placed.rect.0, placed.rect.middle());
    for (to, along, want) in [
        ([m[0], y0 - 9.0], Along::X, 100.0),
        ([x1 + 9.0, m[1]], Along::Y, 20.0),
        ([x0 - 9.0, y1 + 9.0], Along::Free, 100f64.hypot(20.0)),
    ] {
        dims::put(&mut dim, to, placed, flat);
        assert!(matches!(dim.what, What::Length { along: a, .. } if a == along), "{to:?}");
        assert!((dims::length(&dim.what) - want).abs() < 1e-9);
        let spot = dims::spot(&dim, placed, flat);
        assert!((spot[0] - to[0]).hypot(spot[1] - to[1]) < 1e-9, "the text stands where it was put");
    }
}

#[test]
fn dragging_moves_a_view_in_line_and_a_dimension_freely_as_one_step() {
    let mut desk = opened(Standard::Iso);
    let area = json!({"area": "view-top", "at": page_point(&desk, Side::Top, [50.0, 30.0]), "reach": 2.0});
    desk.sheet("press", &area);
    let by = |x: f64, y: f64| json!({"at": [0.0, 0.0], "by": [x, y]});
    assert_eq!(desk.sheet("drag", &by(4.0, 6.0)).0, Vec::new());
    assert_eq!(desk.sheet("drop", &by(5.0, 7.0)).0, vec![Ask::Store("step.viewMove")]);
    let top = desk.drawing().unwrap().views.iter().find(|v| v.side == Side::Top).unwrap().clone();
    assert_eq!(top.shift, [0.0, 7.0]);
    assert_eq!(desk.sheet("drag", &by(9.0, 9.0)).0, Vec::new(), "nothing is held");
    assert_eq!(desk.panel("arrangeReset", "press", &Value::Null), vec![Ask::Store("step.viewMove")]);

    desk.panel("overall", "press", &Value::Null);
    let id = desk.live()[0].id;
    desk.sheet("press", &json!({"area": format!("dim-{id}"), "at": [0.0, 0.0]}));
    assert_eq!(desk.picked, Some(id));
    assert_eq!(
        desk.sheet("drop", &json!({"at": [150.0, 30.0], "by": [1.0, 1.0]})).0,
        vec![Ask::Store("step.dimensionMove")]
    );
    assert_eq!(desk.sheet("key", &json!({"key": "delete"})).0, vec![Ask::Store("step.dimensionDelete")]);
    assert_eq!(desk.live().len(), 2);
}

#[test]
fn what_the_document_keeps_opens_again_and_a_newer_one_is_refused() {
    let mut desk = opened(Standard::Ansi);
    desk.panel("overall", "press", &Value::Null);
    desk.panel("title", "change", &json!("Bracket <1>"));
    let kept = desk.stored().unwrap();
    let mut other = Desk::default();
    assert_eq!(other.load(Some(&kept)), Ok(true));
    assert_eq!(other.book.sheets, desk.book.sheets);
    assert_eq!(Desk::default().load(None), Ok(false));
    assert_eq!(read(Some(r#"{"version": 2, "sheets": []}"#)), Err("newer".into()));
    assert!(read(Some("[1")).is_err());
    let bare = read(Some(r#"{"version": 1, "sheets": [{"paper": "A4"}]}"#)).unwrap().unwrap();
    assert_eq!(bare.sheets[0].views.len(), 4);
}

#[test]
fn an_older_answer_and_an_engine_error_leave_the_page_alone() {
    let mut desk = opened(Standard::Iso);
    desk.asked(7);
    assert!(!desk.answered(6, true, "{}"));
    assert!(desk.answered(7, false, "it broke"));
    assert_eq!(desk.trouble.as_deref(), Some("it broke"));
    assert_eq!(desk.shown, Some(1));
    assert_eq!(desk.seen.flats.len(), 4);
}

#[test]
fn a_file_waits_for_the_page_to_show_the_model_as_it_is() {
    let mut desk = opened(Standard::Iso);
    assert_eq!(desk.unready(), None);
    let asks = desk.panel("view-back", "change", &json!(true));
    assert!(asks.iter().any(|a| matches!(a, Ask::Outline(_))));
    desk.asked(2);
    assert_eq!(desk.unready(), Some("hint.drawing"));
    assert!(desk.answered(2, false, "it broke"));
    assert_eq!(desk.unready(), Some("hint.trouble"));
}

#[test]
fn a_document_opened_again_never_shows_the_views_of_the_last_one() {
    let mut desk = opened(Standard::Iso);
    let kept = desk.stored().unwrap();
    assert_eq!(desk.open(Some(&kept)), Ok(true));
    assert_eq!((desk.shown, desk.seen.flats.len(), desk.unready()), (None, 0, Some("hint.drawing")));
    assert_eq!(desk.open(None), Ok(false));
}

#[test]
fn a_title_becomes_a_file_name_every_system_takes() {
    let named = |title: &str| {
        let mut desk = opened(Standard::Iso);
        desk.panel("title", "change", &json!(title));
        desk.export(Kind::Dxf, FONT, "en", &say).unwrap().0
    };
    assert_eq!(named("CON"), "_CON.dxf");
    assert_eq!(named("lpt1.old"), "_lpt1.old.dxf");
    assert_eq!(named("Bracket. ."), "Bracket.dxf");
    assert_eq!(named(".hidden"), "_.hidden.dxf");
    assert_eq!(named("Console"), "Console.dxf");
    let long = named(&"鋼".repeat(200));
    assert!(long.len() <= 200 && long.starts_with('鋼') && long.ends_with("鋼.dxf"), "{long}");
}

#[test]
fn a_plate_of_thousands_of_holes_stays_a_small_page() {
    let mut desk = asking(Drawing::new(Standard::Iso));
    desk.panel("create", "press", &Value::Null);
    desk.asked(1);
    let sides = desk.waiting.clone().unwrap().1;
    let big = Plate { size: [1000.0, 600.0, 20.0], hole: None };
    let views: Vec<Value> = sides
        .iter()
        .map(|s| {
            let mut v = big.view(*s);
            if *s == Side::Top {
                let holes =
                    (0..3000).map(|i| json!([10.0 + (i % 75) as f64 * 13.0, 10.0 + (i / 75) as f64 * 14.0, 4.0]));
                v["centers"] = holes.clone().chain(holes).collect();
            }
            v
        })
        .collect();
    assert!(desk.answered(1, true, &json!({ "views": views }).to_string()));
    let sheet = tree::sheet(&desk, &say).unwrap();
    let ends: usize =
        sheet["marks"].as_array().unwrap().iter().filter_map(|m| Some(m["segments"].as_array()?.len())).sum();
    assert!(ends >= 3000 * 4 * 4, "{ends}");
    assert!(ends < 3001 * 4 * 4 + 200, "a hole through two walls gets one cross, {ends}");
    assert!(sheet["marks"].as_array().unwrap().len() < 400);
    assert!(sheet.to_string().len() < 1_000_000, "{}", sheet.to_string().len());
}

#[test]
fn a_new_view_asks_the_engine_and_the_last_view_stays() {
    let mut desk = opened(Standard::Iso);
    let asks = desk.panel("view-back", "change", &json!(true));
    assert!(matches!(asks.as_slice(), [Ask::Store("step.change"), Ask::Outline(_)]), "{asks:?}");
    answer(&mut desk, 2, PLATE);
    for side in Side::ALL {
        desk.panel(&format!("view-{}", side.key()), "change", &json!(false));
    }
    assert_eq!(desk.drawing().unwrap().views.len(), 1);
    assert_eq!(desk.panel("hidden", "change", &json!(true)), Vec::new(), "nothing changed");
}

#[test]
fn a_view_turned_off_before_its_answer_does_not_mix_up_the_others() {
    let mut desk = opened(Standard::Iso);
    desk.panel("view-front", "change", &json!(false));
    let l = layout(desk.drawing().unwrap(), &desk.seen);
    for v in &l.views {
        assert_eq!(desk.seen.sides[v.view], v.side);
    }
    assert_eq!(l.views.len(), 3);
}

fn keys_of(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(o) => {
            for (k, v) in o {
                if matches!(k.as_str(), "label" | "title" | "text") {
                    out.extend(v.as_str().filter(|s| s.contains('.') && !s.contains(' ')).map(str::to_owned));
                }
                keys_of(v, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|v| keys_of(v, out)),
        _ => {}
    }
}

fn count(v: &Value) -> usize {
    match v {
        Value::Object(o) => usize::from(o.contains_key("type")) + o.values().map(count).sum::<usize>(),
        Value::Array(a) => a.iter().map(count).sum(),
        _ => 0,
    }
}

#[test]
fn every_word_of_the_panel_is_there_in_every_language() {
    let mut used = BTreeSet::new();
    let form = asking(Drawing::default());
    keys_of(&tree::panel(&form), &mut used);
    let mut desk = opened(Standard::Iso);
    keys_of(&tree::panel(&desk), &mut used);
    desk.panel("overall", "press", &Value::Null);
    desk.picked = Some(1);
    desk.lost = vec![9];
    desk.panel("scale", "change", &json!("50:1"));
    keys_of(&tree::panel(&desk), &mut used);
    desk.panel("mode", "change", &json!("measure"));
    keys_of(&tree::panel(&desk), &mut used);
    desk.trouble = Some("why".into());
    keys_of(&tree::panel(&desk), &mut used);
    used.remove("0.5");
    assert!(used.len() > 50, "{used:?}");
    let all: BTreeSet<String> = words("en").into_keys().collect();
    let missing: Vec<_> = used.difference(&all).collect();
    assert!(missing.is_empty(), "{missing:?}");
    for l in LOCALES {
        let own: BTreeSet<String> = {
            let path = format!("{}/../locales/{l}.json", env!("CARGO_MANIFEST_DIR"));
            let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            v.as_object().unwrap().keys().cloned().collect()
        };
        assert_eq!(own, all, "{l}");
    }
}

#[test]
fn every_word_named_in_the_code_exists() {
    let all = words("en");
    let code = [
        include_str!("desk.rs"),
        include_str!("lib.rs"),
        include_str!("compose.rs"),
        include_str!("../../manifest.json"),
    ];
    let heads = ["step.", "hint.", "error.", "export.", "command.", "file.", "title.", "value."];
    for word in code.iter().flat_map(|c| c.split('"').skip(1).step_by(2)) {
        if heads.iter().any(|h| word.starts_with(h) && word.len() > h.len()) && !word.contains(['{', ' ']) {
            assert!(all.contains_key(word), "{word}");
        }
    }
}

#[test]
fn the_trees_stay_small_and_the_page_names_the_outline_it_shows() {
    let mut desk = opened(Standard::Iso);
    desk.panel("overall", "press", &Value::Null);
    let (panel, sheet) = (tree::panel(&desk), tree::sheet(&desk, &say).unwrap());
    assert!(count(&panel) < 200 && panel.to_string().len() < 100_000);
    assert!(sheet.to_string().len() < 200_000);
    let marks = sheet["marks"].as_array().unwrap();
    let outlines: Vec<_> = marks.iter().filter(|m| m.get("outline").is_some()).collect();
    assert!(outlines.len() >= 4 && outlines.iter().all(|m| m["outline"] == 1 && m["scale"].as_f64() > Some(0.0)));
    let areas: BTreeSet<&str> = marks.iter().filter_map(|m| m["area"].as_str()).collect();
    assert!(areas.contains("view-front") && areas.contains("dim-1"));
    assert_eq!(tree::sheet(&Desk::default(), &say), None);
}

/// Everything there is to draw, in the languages that need another font too.
fn full(standard: Standard) -> Desk {
    let mut desk = opened(standard);
    desk.panel("overall", "press", &Value::Null);
    desk.panel("mode", "change", &json!("measure"));
    let rim = page_point(&desk, Side::Top, [30.0 + 8.0 * 0.6, 20.0 + 8.0 * 0.8]);
    press(&mut desk, rim);
    for (k, v) in [
        ("title", "Mounting plate <A> & more"),
        ("number", "FC-0012"),
        ("material", "鋼 S235JR"),
        ("tolerance", "ISO 2768-mK"),
        ("drawn", "J. Müller"),
        ("checked", "(a)"),
        ("date", "2026-12-28"),
        ("revision", "B"),
    ] {
        desk.panel(k, "change", &json!(v));
    }
    desk
}

/// Set DRAWINGS_OUT to a folder to look at the files.
fn written(desk: &Desk, kind: Kind, name: &str) -> Vec<u8> {
    let (file, bytes) = desk.export(kind, FONT, "en", &say).unwrap();
    assert_eq!(file, format!("Mounting plate _A_ & more.{}", kind.ending()));
    if let Ok(out) = std::env::var("DRAWINGS_OUT") {
        std::fs::write(format!("{out}/{name}.{}", kind.ending()), &bytes).unwrap();
    }
    bytes
}

#[test]
fn the_svg_is_well_formed_and_as_large_as_the_page() {
    for (standard, name) in [(Standard::Iso, "iso"), (Standard::Ansi, "ansi")] {
        let s = String::from_utf8(written(&full(standard), Kind::Svg, name)).unwrap();
        let mut open = Vec::new();
        for tag in s.split('<').skip(1).map(|t| t.split_once('>').expect("a tag ends").0) {
            match tag {
                t if t.starts_with(['?', '!']) || t.ends_with('/') => {}
                t if t.starts_with('/') => assert_eq!(open.pop(), Some(&t[1..])),
                t => open.push(t.split([' ', '\n']).next().unwrap()),
            }
        }
        assert!(open.is_empty(), "{open:?}");
        assert!(s.contains("&lt;A&gt; &amp; more") && !s.contains("NaN"));
        let [w, h] = paper::page(&Drawing::new(standard));
        assert!(s.contains(&format!("width=\"{w}mm\"")) && s.contains(&format!("height=\"{h}mm\"")));
    }
}

#[test]
fn the_pdf_points_at_each_of_its_objects() {
    for (standard, name) in [(Standard::Iso, "iso"), (Standard::Ansi, "ansi")] {
        let bytes = written(&full(standard), Kind::Pdf, name);
        let text: String = bytes.iter().map(|b| if b.is_ascii() { *b as char } else { '?' }).collect();
        assert!(text.starts_with("%PDF-1.5") && text.trim_end().ends_with("%%EOF"));
        let at: usize = text.rsplit("startxref").next().unwrap().split_whitespace().next().unwrap().parse().unwrap();
        let mut rows = text[at..].lines().skip(1);
        let n: usize = rows.next().unwrap().split(' ').nth(1).unwrap().parse().unwrap();
        for i in 1..n {
            let from: usize = rows.nth(usize::from(i == 1)).unwrap()[..10].parse().unwrap();
            assert!(text[from..].starts_with(&format!("{i} 0 obj")), "object {i}");
        }
        assert!(!text.contains("NaN"));
    }
}

#[test]
fn the_dxf_is_pairs_with_every_layer_it_uses() {
    let s = String::from_utf8(written(&full(Standard::Iso), Kind::Dxf, "iso")).unwrap();
    let lines: Vec<&str> = s.lines().collect();
    assert_eq!(lines.len() % 2, 0);
    let pairs: Vec<(i32, &str)> = lines.chunks(2).map(|p| (p[0].trim().parse().unwrap(), p[1])).collect();
    assert_eq!(pairs.last(), Some(&(0, "EOF")));
    let count = |w: &str| pairs.iter().filter(|p| **p == (0, w)).count();
    assert_eq!(count("SECTION"), count("ENDSEC"));
    let named: BTreeSet<&str> = pairs.windows(2).filter(|w| w[0] == (0, "LAYER")).map(|w| w[1].1).collect();
    let used: BTreeSet<&str> = pairs.iter().filter(|p| p.0 == 8).map(|p| p.1).collect();
    assert!(used.len() >= 4);
    let named: BTreeSet<&str> = named.into_iter().chain(pairs.iter().filter(|p| p.0 == 2).map(|p| p.1)).collect();
    assert!(used.iter().all(|l| *l == "0" || named.contains(l)), "{used:?} {named:?}");
}

#[test]
fn a_change_of_unit_brings_its_own_precision() {
    let mut desk = opened(Standard::Iso);
    desk.panel("unit", "change", &json!("in"));
    let d = desk.drawing().unwrap();
    assert_eq!((d.unit, d.precision), (Unit::In, 3));
}
