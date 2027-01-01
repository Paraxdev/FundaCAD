use std::collections::HashMap;

use glam::DVec2;
use serde_json::{json, Map, Value};

use super::*;
use crate::sketch::{add_sketch, Editor, Tool};

fn editor() -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    let id = add_sketch(&mut d, json!("XY")).unwrap();
    let f = crate::sketch::feature_mut(&mut d, &id).unwrap();
    f.insert(
        "entities".into(),
        json!([{"type": "circle", "id": "c", "x": 10, "y": 0, "radius": 2},
               {"type": "rectangle", "id": "r", "x": 0, "y": 0, "width": 4, "height": 2}]),
    );
    Editor::open(&d, &id).unwrap()
}

fn none() -> HashMap<String, f64> {
    HashMap::new()
}

#[test]
fn the_presets_lay_out_fc1s_hole_counts() {
    let c = DVec2::ZERO;
    let n = |kind: &str| expand(&defaults(kind, "p", c, &[]), &[], &none()).len();
    assert_eq!(n("boltCircle"), 6);
    assert_eq!(n("gridHoles"), 9);
    assert_eq!(n("hexHoles"), 19);
    assert_eq!(n("honeycomb"), 19 * 6);
}

#[test]
fn a_bolt_circle_puts_its_holes_on_the_bolt_diameter() {
    let pat = json!({"id": "p", "type": "boltCircle", "cx": 5, "cy": 0, "bcd": 40, "count": 4, "diameter": 6});
    let out = expand(&pat, &[], &none());
    assert_eq!(out[0]["id"], "p#0");
    assert!((out[0]["x"].as_f64().unwrap() - 25.).abs() < 1e-9);
    assert!((out[1]["y"].as_f64().unwrap() - 20.).abs() < 1e-9);
    assert_eq!(out[0]["radius"], 3.0);
}

#[test]
fn a_rect_pattern_copies_its_sources_and_skips_the_original() {
    let ents = [json!({"type": "circle", "id": "c", "x": 0, "y": 0, "radius": 1})];
    let pat = json!({"id": "p", "type": "patternRect", "sources": ["c"], "countX": 3, "countY": 2, "spacingX": 10,
        "spacingY": "s"});
    let params = HashMap::from([("s".to_string(), 5.)]);
    let out = expand(&pat, &ents, &params);
    assert_eq!(out.len(), 5);
    assert!(out.iter().any(|e| e["x"] == 20.0 && e["y"] == 5.0));
}

#[test]
fn a_circular_pattern_turns_a_rectangle_into_lines() {
    let ents = [json!({"type": "rectangle", "id": "r", "x": 10, "y": 0, "width": 4, "height": 2})];
    let pat =
        json!({"id": "p", "type": "patternCircular", "sources": ["r"], "cx": 0, "cy": 0, "count": 4, "angle": 360});
    let out = expand(&pat, &ents, &none());
    assert_eq!(out.len(), 12);
    assert_eq!(out[0]["type"], "line");
    assert_eq!(out[0]["id"], "p#0.0");
}

#[test]
fn the_sweep_snaps_to_steps_and_to_a_full_turn() {
    let c = DVec2::ZERO;
    let src = DVec2::new(10., 0.);
    assert_eq!(sweep(c, src, DVec2::new(0., 10.), None), Some(90.));
    assert_eq!(sweep(c, src, DVec2::from_angle(47f64.to_radians()) * 10., None), Some(45.));
    assert_eq!(sweep(c, src, DVec2::from_angle(-3f64.to_radians()) * 10., Some(350.)), Some(360.));
    assert_eq!(sweep(c, c, DVec2::X, None), None);
}

#[test]
fn a_typed_count_is_rounded_and_held_at_its_floor() {
    let mut q = Pending {
        pat: defaults("hexHoles", "p", DVec2::ZERO, &[]),
        centre: DVec2::ZERO,
        original: None,
        sweep: None,
        typed: Vec::new(),
        slot: None,
        centre_drag: false,
        grip: None,
        keep_step: true,
    };
    assert!(q.set("rings", -2.4));
    assert_eq!(q.value("rings"), Some(0.));
    assert!(!q.set("diameter", 0.));
    q.follow(DVec2::new(20., 0.), None, 0.);
    assert_eq!(q.value("spacing"), Some(10.));
}

#[test]
fn an_entity_pattern_picks_shapes_then_places_and_commits() {
    let mut e = editor();
    e.arm(Tool::Pattern("patternRect"));
    assert_eq!(e.pattern_click(DVec2::new(12., 0.), DVec2::new(12., 0.), 0.5), None);
    assert_eq!(e.selected, ["c"]);
    assert!(e.pattern_prompt().unwrap().contains('1'));
    e.pattern_click(DVec2::new(50., 50.), DVec2::new(50., 50.), 0.5);
    assert!(e.pattern.is_some());
    e.pattern_grab_grip(gizmo::Grip::Spacing(0));
    e.pattern_follow(DVec2::new(10., 15.), 0.);
    e.pattern_release();
    let label = e.pattern_click(DVec2::new(50., 70.), DVec2::new(50., 70.), 0.5);
    assert!(label.is_some());
    assert_eq!(e.tool, Tool::Select);
    assert_eq!(e.patterns.len(), 1);
    assert_eq!(e.patterns[0]["sources"], json!(["c"]));
    assert_eq!(e.patterns[0]["angle"], 90.0);
    assert_eq!(e.derived().len(), 2);
}

#[test]
fn circular_pattern_armed_with_a_selection_starts_about_its_centre() {
    let mut e = editor();
    e.selected = vec!["c".into(), "r".into()];
    e.arm(Tool::Pattern("patternCircular"));
    let q = e.pattern.as_ref().unwrap();
    assert_eq!(q.centre, DVec2::new(5., 0.));
    assert_eq!(q.pat["count"], 6);
}

#[test]
fn esc_restores_an_edited_pattern_and_delete_removes_it() {
    let mut e = editor();
    e.patterns.push(defaults("boltCircle", "pattern1", DVec2::ZERO, &[]));
    e.pattern_edit("pattern1");
    assert!(e.patterns.is_empty());
    e.pattern.as_mut().unwrap().set("count", 3.);
    assert_eq!(e.pattern_escape(), Some(None));
    assert_eq!(e.patterns[0]["count"], 6);
    e.pattern_edit("pattern1");
    assert!(e.delete_selected().is_some());
    assert!(e.patterns.is_empty());
}

#[test]
fn another_tool_keeps_an_edited_pattern_and_asks_to_save_it() {
    let mut e = editor();
    e.patterns.push(defaults("boltCircle", "pattern1", DVec2::ZERO, &[]));
    e.pattern_edit("pattern1");
    e.pattern.as_mut().unwrap().set("count", 3.);
    assert!(e.arm_command(Tool::Line, true).is_some());
    assert_eq!(e.tool, Tool::Line);
    assert!(e.pattern.is_none());
    assert_eq!(e.patterns.len(), 1);
    assert_eq!(e.patterns[0]["count"], 3.0);
}

#[test]
fn another_tool_keeps_a_fresh_pattern() {
    let mut e = editor();
    e.arm(Tool::Pattern("boltCircle"));
    e.pattern_click(DVec2::new(30., 30.), DVec2::new(30., 30.), 0.5);
    assert!(e.pattern.is_some());
    e.set_tool(Tool::Select);
    assert_eq!(e.patterns.len(), 1);
    assert_eq!(e.patterns[0]["type"], "boltCircle");
    assert_eq!(e.arm_command(Tool::Line, false), None);
}

#[test]
fn a_constraint_key_that_keeps_a_pending_pattern_makes_its_undo_step() {
    for key in ["horizontal", "coincident"] {
        let mut e = editor();
        e.arm(Tool::Pattern("boltCircle"));
        e.pattern_click(DVec2::new(30., 30.), DVec2::new(30., 30.), 0.5);
        let label = if key == "horizontal" { e.rule_key(key) } else { e.pick_key(key) };
        assert!(label.is_some(), "{key}");
        assert_eq!(e.patterns.len(), 1, "{key}");
    }
}

#[test]
fn badges_sit_on_the_first_source_or_the_centre() {
    let ents = [json!({"type": "circle", "id": "c", "x": 3, "y": 4, "radius": 1})];
    let rect = json!({"id": "p", "type": "patternRect", "sources": ["gone", "c"], "countX": 2, "countY": 1,
        "spacingX": 1, "spacingY": 1});
    assert_eq!(badge(&rect, &ents, &none()), Some((DVec2::new(3., 4.), "patternRect")));
    let bolt: Value = defaults("boltCircle", "b", DVec2::new(1., 2.), &[]);
    assert_eq!(badge(&bolt, &ents, &none()), Some((DVec2::new(1., 2.), "patternCircular")));
}

fn square() -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    let id = add_sketch(&mut d, json!("XY")).unwrap();
    let f = crate::sketch::feature_mut(&mut d, &id).unwrap();
    let line = |id: &str, a: [f64; 2], b: [f64; 2]| json!({"type": "line", "id": id, "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]});
    f.insert(
        "entities".into(),
        json!([line("a", [0., 0.], [10., 0.]), line("b", [10., 0.], [10., 10.]), line("c", [10., 10.], [0., 10.]),
               line("d", [0., 10.], [0., 0.]), {"type": "circle", "id": "o", "x": 40, "y": 0, "radius": 2}]),
    );
    Editor::open(&d, &id).unwrap()
}

#[test]
fn a_click_inside_a_profile_with_nothing_picked_takes_its_curves() {
    let mut e = square();
    e.arm(Tool::Pattern("patternRect"));
    assert_eq!(e.pattern_click(DVec2::new(5., 5.), DVec2::new(5., 5.), 0.5), None);
    let mut got = e.selected.clone();
    got.sort();
    assert_eq!(got, ["a", "b", "c", "d"]);
    assert!(e.pattern.is_none());
    e.pattern_click(DVec2::new(5., 5.), DVec2::new(5., 5.), 0.5);
    assert!(e.pattern.is_some());
}

#[test]
fn a_click_inside_a_profile_with_a_pick_starts_the_pattern() {
    let mut e = square();
    e.arm(Tool::Pattern("patternCircular"));
    e.pattern_click(DVec2::new(40., 2.), DVec2::new(40., 2.), 0.5);
    assert_eq!(e.selected, ["o"]);
    e.pattern_click(DVec2::new(5., 5.), DVec2::new(5., 5.), 0.5);
    assert!(e.pattern.is_some());
    assert_eq!(e.selected, ["o"]);
}

#[test]
fn a_click_inside_a_rectangle_takes_the_rectangle() {
    let mut e = editor();
    e.arm(Tool::Pattern("patternCircular"));
    e.pattern_click(DVec2::new(1., 0.5), DVec2::new(1., 0.5), 0.2);
    assert_eq!(e.selected, ["r"]);
}

#[test]
fn an_edited_pattern_commits_as_an_edit_at_its_place() {
    let mut e = editor();
    e.patterns.push(defaults("boltCircle", "pattern1", DVec2::ZERO, &[]));
    e.patterns.push(defaults("gridHoles", "pattern2", DVec2::ZERO, &[]));
    e.pattern_edit("pattern1");
    e.pattern.as_mut().unwrap().set("count", 3.);
    assert_eq!(e.pattern_commit(), Some(tr!("step.label.editStep", step = t("tool.boltCircle"))));
    assert_eq!(e.patterns[0]["id"], "pattern1");
    assert_eq!(e.patterns[0]["count"], 3.0);
}

#[test]
fn an_edit_that_changed_nothing_makes_no_step_and_keeps_its_place() {
    let mut e = editor();
    e.patterns.push(defaults("boltCircle", "pattern1", DVec2::ZERO, &[]));
    e.patterns.push(defaults("gridHoles", "pattern2", DVec2::ZERO, &[]));
    e.pattern_edit("pattern1");
    e.pattern.as_mut().unwrap().set("count", 6.);
    assert_eq!(e.pattern_commit(), None);
    assert_eq!(e.patterns[0]["id"], "pattern1");
    e.pattern_edit("pattern1");
    assert_eq!(e.arm_command(Tool::Line, true), None);
    assert_eq!(e.patterns[0]["id"], "pattern1");
    e.pattern_edit("pattern1");
    assert_eq!(e.pattern_escape(), Some(None));
    assert_eq!(e.patterns[0]["id"], "pattern1");
}

#[test]
fn the_circular_centre_dot_drags_the_centre_and_restarts_the_sweep() {
    let mut e = editor();
    e.selected = vec!["c".into()];
    e.arm(Tool::Pattern("patternCircular"));
    e.pattern_follow(DVec2::new(10., 10.), 0.);
    assert!(!e.pattern_grab(DVec2::new(3., 0.), 1.));
    assert!(e.pattern_grab(DVec2::new(10.5, 0.), 1.));
    e.pattern_follow(DVec2::new(0., 0.), 0.);
    let q = e.pattern.as_ref().unwrap();
    assert_eq!(q.centre, DVec2::ZERO);
    assert_eq!((q.pat["cx"].as_f64(), q.pat["cy"].as_f64()), (Some(0.), Some(0.)));
    assert_eq!(q.sweep, q.value("angle"));
    assert!(e.pattern_release());
    assert!(!e.pattern_release());
    e.pattern_follow(DVec2::new(5., 5.), 0.);
    assert_eq!(e.pattern.as_ref().unwrap().centre, DVec2::ZERO);
}

#[test]
fn a_centre_drag_keeps_the_sweep_and_the_dot_reads_none() {
    let mut e = editor();
    e.selected = vec!["c".into()];
    e.arm(Tool::Pattern("patternCircular"));
    assert!(e.pattern_grab(DVec2::new(10., 0.), 1.));
    e.pattern_follow(DVec2::ZERO, 1.);
    e.pattern.as_mut().unwrap().pat["angle"] = json!(360.);
    e.pattern_follow(DVec2::ZERO, 1.);
    assert!(e.pattern_release());
    e.pattern_follow(DVec2::new(0.3, -0.4), 1.);
    assert_eq!(e.pattern.as_ref().unwrap().value("angle"), Some(360.));
    let away = DVec2::from_angle(-75f64.to_radians()) * 10.;
    e.pattern_follow(away, 1.);
    assert_eq!(e.pattern.as_ref().unwrap().value("angle"), Some(360.), "only the sweep handle turns it");
}

#[test]
fn a_symmetric_pattern_repeats_its_copies_on_the_other_side() {
    let src = [json!({"type": "circle", "id": "c", "x": 0, "y": 0, "radius": 1})];
    let xs = |pat: Value| {
        let mut v: Vec<f64> = expand(&pat, &src, &none()).iter().map(|e| e["x"].as_f64().unwrap().round()).collect();
        v.sort_by(f64::total_cmp);
        v
    };
    let row = json!({"id": "p", "type": "patternRect", "sources": ["c"], "countX": 3, "countY": 1,
                     "spacingX": 5, "spacingY": 5, "symmetric": true});
    assert_eq!(xs(row), [-10., -5., 5., 10.]);
    let ring = |angle: f64| {
        json!({"id": "p", "type": "patternCircular", "sources": ["c"], "cx": 0, "cy": -10, "count": 3,
               "angle": angle, "symmetric": true})
    };
    assert_eq!(xs(ring(90.)), [-10., -7., 7., 10.]);
    assert_eq!(expand(&ring(360.), &src, &none()).len(), 2, "a full turn has no other side");
    assert_eq!(xs(ring(180.)), [-10., 0., 10.], "a half turn's two ends meet in one copy");
    assert_eq!(ring_steps(4, 90., true), [1, 2, 3], "every back step of a 270 sweep lands on a forward one");
}

fn patterned(source: Value, pat: Value) -> Map<String, Value> {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    let id = add_sketch(&mut d, json!("XY")).unwrap();
    let f = crate::sketch::feature_mut(&mut d, &id).unwrap();
    f.insert("entities".into(), if source.is_array() { source } else { json!([source]) });
    if !pat.is_null() {
        f.insert("patterns".into(), json!([pat]));
    }
    d
}

fn ring_of_six(source: &str) -> Value {
    ring_of_six_of(&[source])
}

fn ring_of_six_of(sources: &[&str]) -> Value {
    json!({"id": "p", "type": "patternCircular", "sources": sources, "cx": 0, "cy": 0, "count": 6, "angle": 360})
}

fn regions_of(d: &Map<String, Value>) -> usize {
    Editor::open(d, d["features"][0]["id"].as_str().unwrap()).unwrap().regions().len()
}

/// Two lines from the centre and the arc between them, `deg` wide.
fn wedge(deg: f64) -> Value {
    let at = |a: f64| DVec2::from_angle(a.to_radians()) * 10.;
    let (b, m) = (at(deg), at(deg / 2.));
    json!([
        {"type": "line", "id": "l1", "x1": 0, "y1": 0, "x2": 10, "y2": 0},
        {"type": "line", "id": "l2", "x1": 0, "y1": 0, "x2": b.x, "y2": b.y},
        {"type": "arc", "id": "a", "x1": 10, "y1": 0, "x2": b.x, "y2": b.y, "mx": m.x, "my": m.y},
    ])
}

fn hole() -> Value {
    json!({"type": "circle", "id": "c", "x": 10, "y": 0, "radius": 2})
}

/// The areas after the sketch closes, alone and cut by a face outline that holds every copy.
fn closed_areas(d: &Map<String, Value>) -> (usize, usize) {
    let sketch = d["features"][0]["id"].as_str().unwrap().to_string();
    let face = vec![DVec2::new(-30., -30.), DVec2::new(30., -30.), DVec2::new(30., 30.), DVec2::new(-30., 30.)];
    let cuts = HashMap::from([(sketch, vec![face.iter().chain(face.first()).copied().collect()])]);
    let n = |s: Vec<crate::sketch::areas::Shown>| s.iter().map(|s| s.areas.len()).sum();
    (n(crate::sketch::areas::shown(d, true, None)), n(crate::sketch::areas::shown_cut(d, true, None, &cuts)))
}

#[test]
fn every_copy_of_a_circular_pattern_fills_in_the_sketch_and_after_it_closes() {
    let d = patterned(hole(), ring_of_six("c"));
    let e = Editor::open(&d, d["features"][0]["id"].as_str().unwrap()).unwrap();
    assert_eq!(e.regions().len(), 6);
    assert_eq!(e.fill_points().len(), 6);
    assert_eq!(closed_areas(&d), (6, 6));
    let shown = crate::sketch::areas::shown(&d, true, None);
    let circles = shown[0].lines.iter().filter(|(l, _)| l.len() > 8).count();
    assert_eq!(circles, 6, "every copy is drawn once the sketch closes");
}

#[test]
fn a_pending_pattern_fills_its_copies_while_it_is_placed() {
    let d = patterned(hole(), Value::Null);
    let mut e = Editor::open(&d, d["features"][0]["id"].as_str().unwrap()).unwrap();
    assert_eq!(e.regions().len(), 1);
    e.pattern = Some(Pending {
        pat: ring_of_six("c"),
        centre: DVec2::ZERO,
        original: None,
        sweep: None,
        typed: Vec::new(),
        slot: None,
        centre_drag: false,
        grip: None,
        keep_step: false,
    });
    assert_eq!(e.regions().len(), 6);
}

#[test]
fn every_copy_of_a_rect_pattern_fills_and_a_turned_rectangle_too() {
    let grid = json!({"id": "p", "type": "patternRect", "sources": ["c"], "countX": 3, "countY": 2, "spacingX": 8,
        "spacingY": 8});
    let d = patterned(hole(), grid);
    let e = Editor::open(&d, d["features"][0]["id"].as_str().unwrap()).unwrap();
    assert_eq!(e.regions().len(), 6);
    assert_eq!(closed_areas(&d), (6, 6));
    let rect = json!({"type": "rectangle", "id": "r", "x": 10, "y": 0, "width": 4, "height": 2});
    let d = patterned(rect, ring_of_six("r"));
    let e = Editor::open(&d, d["features"][0]["id"].as_str().unwrap()).unwrap();
    assert_eq!(e.regions().len(), 6);
    assert_eq!(closed_areas(&d), (6, 6));
}

#[test]
fn construction_copies_bound_no_area() {
    let mut c = hole();
    c["construction"] = json!(true);
    let d = patterned(c, ring_of_six("c"));
    let e = Editor::open(&d, d["features"][0]["id"].as_str().unwrap()).unwrap();
    assert!(e.regions().is_empty());
}

#[test]
fn a_ring_of_wedges_about_their_shared_corner_fills_every_wedge() {
    assert_eq!(regions_of(&patterned(wedge(30.), Value::Null)), 1);
    let apart = patterned(wedge(30.), ring_of_six_of(&["l1", "l2", "a"]));
    assert_eq!(regions_of(&apart), 6);
    assert_eq!(closed_areas(&apart), (6, 6));
    let touching = patterned(wedge(60.), ring_of_six_of(&["l1", "l2", "a"]));
    assert_eq!(regions_of(&touching), 6);
    assert_eq!(closed_areas(&touching), (6, 6));
}

#[test]
fn rectangles_of_lines_patterned_side_by_side_fill_every_cell() {
    let square = json!([
        {"type": "line", "id": "a", "x1": 0, "y1": 0, "x2": 10, "y2": 0},
        {"type": "line", "id": "b", "x1": 10, "y1": 0, "x2": 10, "y2": 5},
        {"type": "line", "id": "c", "x1": 10, "y1": 5, "x2": 0, "y2": 5},
        {"type": "line", "id": "d", "x1": 0, "y1": 5, "x2": 0, "y2": 0},
    ]);
    let grid = json!({"id": "p", "type": "patternRect", "sources": ["a", "b", "c", "d"], "countX": 3, "countY": 2,
        "spacingX": 10, "spacingY": 5});
    let d = patterned(square, grid);
    assert_eq!(regions_of(&d), 6);
    assert_eq!(closed_areas(&d), (6, 6));
}

#[test]
fn copies_of_a_point_get_their_marks_after_the_sketch_closes() {
    let d = patterned(json!({"type": "point", "id": "c", "x": 10, "y": 0}), ring_of_six("c"));
    assert_eq!(crate::sketch::areas::shown(&d, true, None)[0].marks.len(), 6);
}

#[test]
fn a_pattern_goes_with_its_last_source_and_a_new_shape_inherits_nothing() {
    let mut e = editor();
    let row = |id: &str, sources: &[&str]| {
        json!({"id": id, "type": "patternRect", "sources": sources, "countX": 3, "countY": 1, "spacingX": 10,
            "spacingY": 10, "angle": 0})
    };
    e.patterns = vec![row("pattern1", &["c"]), row("pattern2", &["c", "r"])];
    e.selected = vec!["c".into()];
    assert!(e.delete_shapes().is_some());
    assert_eq!(e.patterns.len(), 1, "{:?}", e.patterns);
    assert_eq!(e.patterns[0]["sources"], json!(["r"]));
    e.selected = vec!["r".into()];
    assert!(e.delete_shapes().is_some());
    assert!(e.patterns.is_empty());

    let mut e = editor();
    e.patterns = vec![row("pattern1", &["c"]), row("pattern2", &["r"])];
    e.selected = vec!["c".into(), "r".into()];
    assert!(e.delete_shapes().is_some());
    assert_eq!(e.notice, Some(tr!("sketch.mode.patternsRemoved", n = 2)));
}

#[test]
fn an_older_pattern_of_a_missing_shape_does_not_take_a_new_one() {
    let mut e = editor();
    e.entities.clear();
    e.patterns = vec![json!({"id": "pattern1", "type": "patternRect", "sources": ["circle1"], "countX": 3,
        "countY": 1, "spacingX": 10, "spacingY": 10, "angle": 0})];
    e.resolve(false);
    e.tool = Tool::Circle;
    e.click(DVec2::new(3., 4.), 10.);
    e.click(DVec2::new(8., 4.), 10.);
    assert_eq!(e.entities.len(), 1);
    assert_eq!(e.derived(), Vec::<Value>::new());
}

fn pending(pat: Value) -> Pending {
    Pending {
        pat,
        centre: DVec2::ZERO,
        original: None,
        sweep: None,
        typed: Vec::new(),
        slot: None,
        centre_drag: false,
        grip: None,
        keep_step: true,
    }
}

#[test]
fn a_count_beyond_any_sketch_stays_small_enough_to_draw() {
    for (kind, name) in
        [("boltCircle", "count"), ("gridHoles", "countX"), ("hexHoles", "rings"), ("honeycomb", "rings")]
    {
        let mut q = pending(defaults(kind, "p", DVec2::ZERO, &[]));
        q.set(name, 1e6);
        let n = expand(&q.pat, &[], &none()).len();
        assert!((1..=30_000).contains(&n), "{kind} {n}");
    }
    let c = [json!({"type": "circle", "id": "c", "x": 10, "y": 0, "radius": 1})];
    for (kind, name) in [("patternRect", "countX"), ("patternCircular", "count")] {
        let mut q = pending(defaults(kind, "p", DVec2::ZERO, &["c".into()]));
        q.set(name, 1e6);
        let n = expand(&q.pat, &c, &none()).len();
        assert!((1..=5_000).contains(&n), "{kind} {n}");
    }
}

#[test]
fn the_most_copies_a_count_makes_do_not_hold_the_sketch_up() {
    for (kind, name) in [("boltCircle", "count"), ("honeycomb", "rings")] {
        let mut e = editor();
        let mut q = pending(defaults(kind, "p", DVec2::ZERO, &[]));
        q.set(name, 1e6);
        e.patterns = vec![q.pat];
        e.resolve(false);
        let started = std::time::Instant::now();
        assert!(!crate::sketch::areas::of_outlines("s", e.plane, &e.regions()).is_empty());
        assert!(started.elapsed().as_secs() < 30, "{kind} {:?}", started.elapsed());
    }
}

/// A sketch whose document holds one bolt circle, with that one open for editing.
fn opened() -> (Map<String, Value>, String, Editor) {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    let id = add_sketch(&mut d, json!("XY")).unwrap();
    let pats = json!([defaults("boltCircle", "pattern1", DVec2::ZERO, &[])]);
    crate::sketch::feature_mut(&mut d, &id).unwrap().insert("patterns".into(), pats);
    let mut e = Editor::open(&d, &id).unwrap();
    e.pattern_edit("pattern1");
    e.pattern.as_mut().unwrap().set("count", 3.);
    (d, id, e)
}

#[test]
fn an_undo_that_changes_the_opened_pattern_closes_it_and_wins() {
    for with in [json!([]), json!([defaults("boltCircle", "pattern1", DVec2::new(7., 1.), &[])])] {
        let (mut d, id, mut e) = opened();
        crate::sketch::feature_mut(&mut d, &id).unwrap().insert("patterns".into(), with.clone());
        assert!(e.reload(&d));
        assert!(e.pattern.is_none());
        assert_eq!((e.pattern_commit(), json!(e.patterns)), (None, with));
    }
}

#[test]
fn an_opened_pattern_stays_open_and_keeps_its_place_when_another_one_changes() {
    let (mut d, id, mut e) = opened();
    let other = defaults("gridHoles", "pattern2", DVec2::new(20., 0.), &[]);
    let one = defaults("boltCircle", "pattern1", DVec2::ZERO, &[]);
    crate::sketch::feature_mut(&mut d, &id).unwrap().insert("patterns".into(), json!([other, one]));
    assert!(e.reload(&d));
    assert!(e.pattern_commit().is_some());
    assert_eq!((&e.patterns[0]["id"], &e.patterns[1]["count"]), (&json!("pattern2"), &json!(3.0)));
    assert_eq!(e.patterns.len(), 2);
}

#[test]
fn a_pattern_being_placed_gives_up_an_id_the_document_took() {
    let (mut d, id, mut e) = opened();
    e.pattern_escape();
    e.arm(Tool::Pattern("boltCircle"));
    e.pattern_click(DVec2::new(30., 30.), DVec2::new(30., 30.), 0.5);
    assert_eq!(e.pattern.as_ref().unwrap().pat["id"], "pattern2");
    let two = [DVec2::ZERO, DVec2::new(9., 9.)];
    let pats: Vec<Value> =
        two.iter().enumerate().map(|(i, c)| defaults("boltCircle", &format!("pattern{}", i + 1), *c, &[])).collect();
    crate::sketch::feature_mut(&mut d, &id).unwrap().insert("patterns".into(), json!(pats));
    assert!(e.reload(&d));
    assert_eq!(e.pattern.as_ref().unwrap().pat["id"], "pattern3");
}
