use glam::Vec3;
use serde_json::{json, Value};

use super::*;
use crate::tools::run::Run;
use crate::tools::{insert, started, tool};

/// A plane off the origin, turned out of every world plane.
fn slanted() -> Value {
    json!({"origin": [-21.0, 33.0, 12.0], "normal": [2.0 / 3.0, -2.0 / 3.0, 1.0 / 3.0],
        "xdir": [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0]})
}

fn line(id: &str, a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"id": id, "type": "line", "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]})
}

/// `open` a bent line, `closed` a rectangle, `both` the two, `guide` a line that is construction only.
fn doc() -> Doc {
    let rect = json!({"id": "a", "type": "rectangle", "x": 40, "y": 4, "width": 10, "height": 6});
    let bent = [line("l1", [0.0, 30.0], [30.0, 0.0]), line("l2", [30.0, 0.0], [34.0, 0.0])];
    let mut guide = line("g", [1.0, 2.0], [9.0, 2.0]);
    guide["construction"] = json!(true);
    let sketch = |id: &str, ents: Value| json!({"id": id, "type": "sketch", "plane": slanted(), "entities": ents});
    json!({"features": [
        sketch("open", json!(bent)),
        sketch("closed", json!([rect])),
        sketch("both", json!([rect, bent[0], bent[1]])),
        sketch("guide", json!([guide])),
    ]})
    .as_object()
    .unwrap()
    .clone()
}

fn start_with(kind: &str, d: &Doc, picks: Vec<Pick>) -> Result<Start, String> {
    started(tool(kind).unwrap(), d, &Selection { picks }).map(|(_, s)| s)
}

fn sketch(id: &str) -> Pick {
    Pick::Sketch { feature: id.into() }
}

#[test]
fn a_picked_open_sketch_starts_the_wall_and_without_one_it_is_asked_for() {
    let d = doc();
    for kind in ["rib", "web"] {
        let mut want = json!({"id": "f1", "type": "rib", "kind": kind, "thickness": 2, "side": "center"});
        let s = start_with(kind, &d, vec![]).unwrap();
        want["id"] = s.feature["id"].clone();
        assert_eq!(s.feature, want);
        assert_eq!(s.arm(), Some(LINE));
        for id in ["open", "both"] {
            want["sketch"] = json!(id);
            assert_eq!(start_with(kind, &d, vec![sketch(id)]).unwrap().feature, want);
        }
    }
}

#[test]
fn closed_areas_and_a_document_without_a_line_say_what_is_needed() {
    let d = doc();
    let only_areas = "This sketch has only closed areas, a rib or web needs an open line";
    let none = "A rib or web follows an open sketch line, draw one first";
    let area = Pick::Area { sketch: "closed".into(), point: [1.0, 2.0, 3.0] };
    let why = |d: &Doc, picks| start_with("rib", d, picks).err().unwrap();
    assert_eq!(why(&d, vec![sketch("closed")]), only_areas);
    assert_eq!(why(&d, vec![area]), only_areas);
    assert_eq!(why(&d, vec![sketch("guide")]), none);
    let mut no_line = d.clone();
    no_line["features"].as_array_mut().unwrap().retain(|f| f["id"] == "closed" || f["id"] == "guide");
    assert_eq!(why(&no_line, vec![]), none);
    assert!(start_with("web", &Doc::new(), vec![]).is_err());
}

#[test]
fn a_click_on_closed_areas_is_refused_and_one_on_a_line_is_taken() {
    let d = doc();
    let (fid, s) = started(tool("web").unwrap(), &d, &Selection { picks: vec![] }).unwrap();
    let mut now = d.clone();
    insert(&mut now, s.feature.clone()).unwrap();
    let mut r = Run::new(d, "web".into(), "Add web".into(), fid.clone(), s.need.clone());
    r.set_arm(&mut now, s.arm());
    let refused = |id: &str| crate::tools::build::fits(&now, &fid, LINE.field, &sketch(id));
    assert!(refused("closed").unwrap_err().contains("only closed areas"));
    assert_eq!(refused("open"), Ok(()));
    assert!(r.missing(&now).is_some(), "no line, nothing to keep");
    r.pick(&mut now, json!("open"), None).unwrap();
    assert_eq!(r.missing(&now), None);
    assert_eq!(crate::tools::feature(&now, &fid).unwrap()["sketch"], json!("open"));
}

#[test]
fn the_arrow_stands_on_the_line_and_points_where_the_wall_grows() {
    let d = doc();
    let (x, n) = (Vec3::new(1.0, 2.0, 2.0) / 3.0, Vec3::new(2.0, -2.0, 1.0) / 3.0);
    let (o, y) = (Vec3::new(-21.0, 33.0, 12.0), n.cross(x));
    let mid = o + x * 15.0 + y * 15.0;
    let left = (x + y).normalize();
    for (kind, side, way) in [
        ("rib", "center", n),
        ("rib", "inside", n),
        ("rib", "outside", -n),
        ("web", "center", left),
        ("web", "inside", left),
        ("web", "outside", -left),
    ] {
        let f = json!({"type": "rib", "kind": kind, "side": side, "sketch": "open"});
        let (at, grows) = frame(&d, &f).unwrap();
        assert!(at.abs_diff_eq(mid, 1e-4) && grows.abs_diff_eq(way, 1e-5), "{kind} {side}: {at} {grows}");
        assert_eq!(centred(&f), side == "center");
    }
    let second = json!({"type": "rib", "kind": "rib", "sketch": "both", "curves": ["l2"]});
    assert!(frame(&d, &second).unwrap().0.abs_diff_eq(o + x * 32.0, 1e-4));
    assert_eq!(frame(&d, &json!({"type": "rib", "sketch": "closed"})), None);
    assert_eq!(frame(&d, &json!({"type": "rib"})), None);
}

/// Where a web's arrow points inside, in the sketch, for lines `a`, `b`, ... drawn as given.
fn inside_way(lines: &[Value], curves: Value) -> [f64; 2] {
    let d = json!({"features": [{"id": "s", "type": "sketch", "plane": slanted(), "entities": lines}]});
    let f = json!({"type": "rib", "kind": "web", "side": "inside", "sketch": "s", "curves": curves});
    let way = frame(d.as_object().unwrap(), &f).unwrap().1;
    let (x, n) = (Vec3::new(1.0, 2.0, 2.0) / 3.0, Vec3::new(2.0, -2.0, 1.0) / 3.0);
    [way.dot(x), way.dot(n.cross(x))].map(|c| (f64::from(c) * 1e4).round() / 1e4 + 0.0)
}

#[test]
fn a_webs_inside_is_the_hollow_side_of_its_lines_however_they_are_drawn() {
    let (up, down) = ([0.0, 1.0], [0.0, -1.0]);
    let (p, q) = ([-30.0, 0.0], [0.0, 0.0]);
    let all = json!([]);
    for (end, want) in [([20.0, -20.0], down), ([20.0, 20.0], up)] {
        assert_eq!(inside_way(&[line("a", p, q), line("b", q, end)], all.clone()), want);
        assert_eq!(inside_way(&[line("a", q, p), line("b", end, q)], all.clone()), want);
        assert_eq!(inside_way(&[line("a", p, q), line("b", end, q)], json!(["a", "b"])), want);
        let arc = json!({"id": "b", "type": "arc", "x1": 0, "y1": 0, "mx": 7.0710678 , "my": want[1] * 2.9289322,
            "x2": 10, "y2": want[1] * 10.0});
        assert_eq!(inside_way(&[line("a", p, q), arc], all.clone()), want);
    }
    // Alone, or straight on, it is the left of the first one as drawn.
    let bent = [line("a", p, q), line("b", q, [20.0, -20.0])];
    assert_eq!(inside_way(&bent, json!(["a"])), up);
    assert_eq!(inside_way(&[line("a", q, p)], all.clone()), down);
    assert_eq!(inside_way(&[line("a", p, q), line("b", [9.0, 0.0], q)], all.clone()), up);
    // A third line inside the bend leaves it one wall, one on its outside ends all three there.
    let third = |to: [f64; 2]| [line("a", p, q), line("b", q, [0.0, -20.0]), line("c", q, to)];
    assert_eq!(inside_way(&third([-10.0, -10.0]), all.clone()), down);
    assert_eq!(inside_way(&third([10.0, 10.0]), all), up);
}
