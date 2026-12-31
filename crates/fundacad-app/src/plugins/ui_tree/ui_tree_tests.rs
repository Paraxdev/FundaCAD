use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use serde_json::{json, Map, Value};

use super::draw::{dropped, format_number, number_of, stepped};
use super::{
    flatten, parse, ButtonStyle, ChoiceStyle, Kind, Node, NumKind, Strings, SummaryRow, Tone, MAX_DEPTH,
    MAX_DRAG_LABEL, MAX_NODES, MAX_THREADS, MAX_TREE_BYTES,
};

fn values(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

#[test]
fn every_node_of_the_table_reads() {
    let tree = json!({"type": "column", "id": "root", "children": [
        {"type": "section", "id": "s", "title": "t.s", "collapsed": true, "children": [
            {"type": "row", "id": "r", "children": [{"type": "label", "id": "l", "text": "t.l", "tone": "warn"}]}
        ]},
        {"type": "help", "id": "h", "text": "t.h"},
        {"type": "number", "id": "n", "label": "t.n", "field": "depth", "kind": "length", "min": 0, "max": 5, "step": 0.5, "bindable": true, "default": 1},
        {"type": "slider", "id": "sl", "label": "t.sl", "field": "amp", "min": 0, "max": 1},
        {"type": "choice", "id": "c", "label": "t.c", "field": "kind", "style": "segmented", "options": [{"value": "a", "label": "t.a"}]},
        {"type": "toggle", "id": "tg", "label": "t.tg", "field": "invert"},
        {"type": "text", "id": "tx", "label": "t.tx", "field": "key", "secret": true},
        {"type": "target", "id": "tr", "label": "t.tr", "field": "faces", "pick": "edges", "min": 1},
        {"type": "file", "id": "f", "label": "t.f", "field": "img", "filter": ["png"]},
        {"type": "button", "id": "b", "label": "t.b", "style": "danger"},
        {"type": "list", "id": "li", "items": [{"id": "1", "label": "One", "detail": "d"}], "selected": "1", "reorder": true},
        {"type": "grid", "id": "g", "items": []},
        {"type": "image", "id": "im", "asset": "a.png"},
        {"type": "progress", "id": "p", "value": 2.0, "label": "t.p"},
        {"type": "text", "id": "find", "label": "t.find", "field": "find", "search": true},
        {"type": "column", "id": "sc", "scroll": true, "children": [{"type": "label", "id": "l2", "text": "t.l"}]},
        {"type": "shape", "id": "sh", "label": "M4x12", "generator": "bolt", "params": {"d": 4}, "drag": true,
         "threads": [{"diameter": 4, "pitch": 0.7, "from": -12, "to": 0, "left": true}]}
    ]});
    let root = parse(&tree.to_string()).unwrap();
    assert_eq!(root.children().len(), 17);
    let Kind::Section { collapsed: Some(true), children, .. } = &root.children()[0].kind else { panic!() };
    let Kind::Label { tone: Tone::Warn, .. } = &children[0].children()[0].kind else { panic!() };
    let Kind::Number { kind: NumKind::Length, step: Some(s), bindable: true, .. } = root.children()[2].kind else {
        panic!()
    };
    assert_eq!(s, 0.5);
    let Kind::List { grid: true, .. } = root.children()[11].kind else { panic!() };
    let Kind::Progress { value } = root.children()[13].kind else { panic!() };
    assert_eq!(value, 1.0, "progress is clamped");
    let Kind::Text { search: true, secret: false, .. } = root.children()[14].kind else { panic!() };
    let Kind::Scroll(c) = &root.children()[15].kind else { panic!() };
    assert_eq!(c.len(), 1);
    let ask = root.shape().unwrap();
    assert_eq!((ask.generator.as_str(), &ask.params), ("bolt", &json!({"d": 4})));
    let thread = ask.threads[0];
    assert_eq!((thread.diameter, thread.pitch, thread.from, thread.to, thread.left), (4.0, 0.7, -12.0, 0.0, true));
}

#[test]
fn a_shape_says_what_is_wrong_with_it_and_a_hidden_one_is_not_shown() {
    let shape = |with: Value| {
        let mut o = json!({"type": "shape", "id": "s", "label": "l", "generator": "g"});
        o.as_object_mut().unwrap().extend(values(with));
        parse(&o.to_string())
    };
    assert_eq!(shape(json!({})).unwrap().shape().unwrap().params, json!({}));
    let thread = json!({"diameter": 4, "pitch": 0.7, "from": 0, "to": 1});
    let with = |k: &str, v: Value| {
        let mut t = thread.clone();
        t[k] = v;
        json!({"threads": [t]})
    };
    for (bad, says) in [
        (json!({"generator": 3}), "generator"),
        (json!({"threads": {}}), "threads"),
        (json!({"threads": vec![thread.clone(); MAX_THREADS + 1]}), "at most"),
        (json!({"threads": [{"diameter": 4}]}), "pitch"),
        (with("pitch", json!(0)), "above zero"),
        (with("turns", json!(3)), "turns"),
        (json!({"label": null}), "label"),
    ] {
        let e = shape(bad.clone()).unwrap_err();
        assert!(e.contains(says), "{bad}: {e}");
    }
    let hidden = json!({"type": "column", "id": "r", "children": [
        {"type": "shape", "id": "s", "label": "l", "generator": "g", "visible": false}]});
    assert!(parse(&hidden.to_string()).unwrap().shape().is_none());
    let row = json!({"type": "row", "id": "r", "scroll": true, "children": []});
    assert!(parse(&row.to_string()).unwrap_err().contains("scroll"), "only a column scrolls");
}

/// `tree` drawn in a window of its own, and every action it sent.
fn drawn(app: &mut gpui::TestAppContext, tree: Value) -> (&mut gpui::VisualTestContext, Rc<RefCell<Vec<Value>>>) {
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let node = parse(&tree.to_string()).unwrap();
    let picked = Rc::new(RefCell::new(Vec::new()));
    let log = picked.clone();
    let (view, cx) = app.add_window_view(|_, cx| Chips { focus: cx.focus_handle(), node, picked: log });
    let root = cx.read(|cx| view.read(cx).focus.clone());
    cx.update(|window, cx| {
        window.activate_window();
        window.focus(&root, cx);
    });
    (cx, picked)
}

#[test]
fn a_placing_button_stays_a_plain_press_without_a_document() {
    let mut app = gpui::TestAppContext::single();
    let tree = json!({"type": "button", "id": "go", "label": "k.go", "place": true, "drag": true});
    let (cx, picked) = drawn(&mut app, tree);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.simulate_click(gpui::point(gpui::px(12.0), gpui::px(12.0)), gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(*picked.borrow(), [Value::Null]);
}

#[test]
fn unknown_types_and_keys_are_refused() {
    assert!(parse(r#"{"type":"column","id":"r"}"#).is_ok());
    assert!(parse(r#"{"type":"webview","id":"r"}"#).unwrap_err().contains("unknown type"));
    assert!(parse(r#"{"type":"label","id":"r","text":"x","color":"red"}"#).unwrap_err().contains("unknown key"));
    assert!(parse(r#"{"type":"label","id":"r","text":"x","tone":"loud"}"#).unwrap_err().contains("not known"));
    assert!(parse(r#"{"type":"target","id":"r","label":"l","field":"f","pick":"vertices"}"#).is_err());
}

#[test]
fn ids_are_required_and_unique() {
    assert!(parse(r#"{"type":"column"}"#).unwrap_err().contains("needs `id`"));
    let twice = r#"{"type":"column","id":"a","children":[{"type":"column","id":"a"}]}"#;
    assert!(parse(twice).unwrap_err().contains("used twice"));
}

#[test]
fn fields_and_buttons_need_an_accessible_label() {
    assert!(parse(r#"{"type":"button","id":"b","label":"go"}"#).is_ok());
    for ty in ["button", "toggle", "number", "text", "target", "file"] {
        let mut j = json!({"type": ty, "id": "x", "field": "f"});
        if ty == "button" {
            j.as_object_mut().unwrap().remove("field");
        }
        let j = j.to_string();
        assert!(parse(&j).unwrap_err().contains("accessible"), "{ty}");
    }
    assert!(parse(r#"{"type":"label","id":"l","text":"plain"}"#).is_ok(), "a caption is its own label");
}

#[test]
fn number_limits_are_checked() {
    let n = |extra: Value| {
        let mut j = json!({"type": "number", "id": "n", "label": "l", "field": "f"});
        j.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        parse(&j.to_string())
    };
    assert!(n(json!({"min": 1, "max": 2})).is_ok());
    assert!(n(json!({"min": 3, "max": 2})).unwrap_err().contains("min is above max"));
    assert!(n(json!({"step": 0})).unwrap_err().contains("step"));
    assert!(n(json!({"min": "1"})).is_err());
    assert!(parse(r#"{"type":"slider","id":"s","label":"l","field":"f","min":0}"#)
        .unwrap_err()
        .contains("min and max"));
}

#[test]
fn a_choice_needs_options() {
    let base = r#"{"type":"choice","id":"c","label":"l","field":"f","options":[]}"#;
    assert!(parse(base).unwrap_err().contains("no options"));
    let no_value = r#"{"type":"choice","id":"c","label":"l","field":"f","options":[{"label":"x"}]}"#;
    assert!(parse(no_value).unwrap_err().contains("value"));
}

#[test]
fn a_list_items_label_and_detail_take_data_from_its_label_args() {
    let tree = |args: Value| {
        json!({"type": "list", "id": "l", "items": [
            {"id": "n7", "label": "k.node", "detail": "k.size", "labelArgs": args}, {"id": "n2", "label": "k.node"}]})
        .to_string()
    };
    let n = parse(&tree(json!({"place": "3", "size": "{place}"}))).unwrap();
    let Kind::List { items, .. } = &n.kind else { panic!("{n:?}") };
    let s = Strings::from_maps(
        BTreeMap::new(),
        BTreeMap::from([("k.node".into(), "Node {place}".into()), ("k.size".into(), "{size} mm".into())]),
    );
    assert_eq!(s.fill(&items[0].label, &items[0].label_args), "Node 3");
    assert_eq!(s.fill(items[0].detail.as_deref().unwrap(), &items[0].label_args), "{place} mm", "data is never filled");
    assert!(items[1].label_args.is_empty());
    assert!(parse(&tree(json!({"place": 3}))).unwrap_err().contains("not a string"));
    assert!(parse(&tree(json!(["3"]))).unwrap_err().contains("not an object"));
}

#[test]
fn size_depth_and_count_are_capped() {
    let mut deep = json!({"type": "column", "id": "leaf"});
    for i in 0..MAX_DEPTH {
        deep = json!({"type": "column", "id": format!("c{i}"), "children": [deep]});
    }
    assert!(parse(&deep.to_string()).is_ok());
    let deeper = json!({"type": "column", "id": "top", "children": [deep]});
    assert!(parse(&deeper.to_string()).unwrap_err().contains("deeper"));
    let kids = |n: usize| -> Vec<Value> {
        (0..n).map(|i| json!({"type": "label", "id": format!("l{i}"), "text": "x"})).collect()
    };
    assert!(parse(&json!({"type": "column", "id": "r", "children": kids(MAX_NODES - 1)}).to_string()).is_ok());
    let many = json!({"type": "column", "id": "r", "children": kids(MAX_NODES)}).to_string();
    assert!(parse(&many).unwrap_err().contains("more than"));
    let items: Vec<Value> = (0..MAX_NODES).map(|i| json!({"id": i.to_string(), "label": "x"})).collect();
    let list = json!({"type": "list", "id": "l", "items": items}).to_string();
    assert!(parse(&list).unwrap_err().contains("more than"), "list items count");
    let big = format!(r#"{{"type":"label","id":"l","text":"{}"}}"#, "x".repeat(MAX_TREE_BYTES));
    assert!(parse(&big).unwrap_err().contains("1 MB"));
    let long = format!(r#"{{"type":"label","id":"l","text":"{}"}}"#, "x".repeat(5000));
    assert!(parse(&long).unwrap_err().contains("longer"));
    assert!(parse("not json").unwrap_err().contains("not JSON"));
}

#[test]
fn conditions_show_rows_and_change_labels() {
    let j = r#"{"type":"number","id":"a","label":"t.angle","field":"angle",
        "visibleWhen":{"field":"kind","not":["image","noise"]},
        "labelWhen":[{"when":{"field":"kind","is":"ribs"},"label":"t.pitch"}]}"#;
    let n = parse(j).unwrap();
    assert!(n.shown(&values(json!({"kind": "knurl"}))));
    assert!(!n.shown(&values(json!({"kind": "image"}))));
    assert!(n.shown(&Map::new()), "a missing field is none of the refused ones");
    assert_eq!(n.label_now(&values(json!({"kind": "ribs"}))), Some("t.pitch"));
    assert_eq!(n.label_now(&values(json!({"kind": "hex"}))), Some("t.angle"));
    let hidden = parse(r#"{"type":"label","id":"l","text":"x","visible":false}"#).unwrap();
    assert!(!hidden.shown(&Map::new()));
    let only = parse(r#"{"type":"label","id":"l","text":"x","visibleWhen":{"field":"k","is":["a"]}}"#).unwrap();
    assert!(only.shown(&values(json!({"k": "a"}))));
    assert!(!only.shown(&values(json!({"k": "b"}))));
    assert!(parse(r#"{"type":"label","id":"l","text":"x","visibleWhen":{"field":"k","when":1}}"#).is_err());
}

#[test]
fn defaults_seed_a_surface_without_overwriting() {
    let j = r#"{"type":"column","id":"r","children":[
        {"type":"toggle","id":"t","label":"l","field":"invert","default":true},
        {"type":"number","id":"n","label":"l","field":"depth","default":0.4}]}"#;
    let mut v = values(json!({"depth": 2}));
    parse(j).unwrap().defaults(&mut v);
    assert_eq!(v, values(json!({"depth": 2, "invert": true})));
}

#[test]
fn strings_fall_back_to_english_then_the_key() {
    let s = Strings::from_maps(
        BTreeMap::from([("a".into(), "Ein".into())]),
        BTreeMap::from([("a".into(), "One".into()), ("b".into(), "Two".into())]),
    );
    assert_eq!(s.t("a"), "Ein");
    assert_eq!(s.t("b"), "Two");
    assert_eq!(s.t("Printer 3"), "Printer 3");
    let flat = flatten(&json!({"tool": {"name": "Texture", "n": 3}, "x": "y"}));
    assert_eq!(flat, BTreeMap::from([("tool.name".into(), "Texture".into()), ("x".into(), "y".into())]));
}

#[test]
fn a_note_fills_its_places_with_data_once() {
    let en = BTreeMap::from([("insert.failed".to_owned(), "Could not insert {name}: {why}".to_owned())]);
    let s = Strings::from_maps(BTreeMap::new(), en);
    let args = [("name".to_owned(), "M5 {why}".to_owned()), ("why".to_owned(), "no engine".to_owned())];
    assert_eq!(s.fill("insert.failed", &args), "Could not insert M5 {why}: no engine");
    assert_eq!(s.fill("insert.failed", &[]), "Could not insert {name}: {why}", "a place without a value stays");
    assert_eq!(s.fill("Odd { brace", &args), "Odd { brace", "a key with no text shows as written");
}

#[test]
fn strings_read_the_package_locales() {
    let d = std::env::temp_dir().join(format!("fc2-ui-strings-{}", std::process::id()));
    std::fs::create_dir_all(d.join("locales")).unwrap();
    std::fs::write(d.join("locales/en.json"), r#"{"a":"One","b":"Two"}"#).unwrap();
    std::fs::write(d.join("locales/de.json"), r#"{"a":"Ein"}"#).unwrap();
    let de = Strings::read(&d, "de");
    assert_eq!((de.t("a"), de.t("b")), ("Ein", "Two"));
    assert_eq!(Strings::read(&d, "en").t("a"), "One");
    assert_eq!(Strings::read(&d, "fr").t("a"), "One", "a missing locale falls back");
}

#[test]
fn number_rows_step_within_their_limits() {
    let n = parse(r#"{"type":"number","id":"n","label":"l","field":"d","default":1}"#).unwrap();
    assert_eq!(number_of(&n, &values(json!({"d": 3}))), 3.0);
    assert_eq!(number_of(&n, &Map::new()), 1.0);
    let bare = parse(r#"{"type":"number","id":"n","label":"l","field":"d"}"#).unwrap();
    assert_eq!(number_of(&bare, &Map::new()), 0.0);
    assert_eq!(stepped(1.0, 1.0, Some(0.5), None, Some(1.2)), 1.2);
    assert_eq!(stepped(1.0, -1.0, None, Some(0.5), None), 0.5);
    assert_eq!(stepped(1.0, 1.0, None, None, None), 2.0);
    assert_eq!(format_number(2.0), "2");
    assert_eq!(format_number(0.25), "0.25");
    assert_eq!(format_number(1.0 / 3.0), "0.333");
}

#[test]
fn list_ids_and_choice_values_are_unique_and_counted() {
    let opts = |vals: &[i64]| -> Vec<Value> { vals.iter().map(|v| json!({"value": v, "label": "x"})).collect() };
    let choice = |o: Vec<Value>| json!({"type":"choice","id":"c","label":"l","field":"f","options": o}).to_string();
    assert!(parse(&choice(opts(&[1, 2]))).is_ok());
    assert!(parse(&choice(opts(&[1, 1]))).unwrap_err().contains("repeats"));
    let many: Vec<i64> = (0..MAX_NODES as i64).collect();
    assert!(parse(&choice(opts(&many))).unwrap_err().contains("more than"), "choice options count");
    let list = |ids: &[&str]| {
        let items: Vec<Value> = ids.iter().map(|i| json!({"id": i, "label": "x"})).collect();
        json!({"type": "list", "id": "l", "items": items}).to_string()
    };
    assert!(parse(&list(&["a", "b"])).is_ok());
    assert!(parse(&list(&["a", "a"])).unwrap_err().contains("repeats"));
}

fn with_cond(c: &str) -> Result<Node, String> {
    parse(&format!(
        r#"{{"type":"column","id":"r","children":[{{"type":"toggle","id":"t","field":"t","label":"T","visibleWhen":{c}}}]}}"#
    ))
}

#[test]
fn conditions_take_all_and_any() {
    let c =
        r#"{"all":[{"field":"kind","is":["a","b"]},{"any":[{"field":"p","not":["x"]},{"field":"kind","not":["b"]}]}]}"#;
    let root = with_cond(c).unwrap();
    let t = &root.children()[0];
    let v = |kind: &str, p: &str| serde_json::json!({"kind": kind, "p": p}).as_object().cloned().unwrap();
    assert!(t.shown(&v("a", "x")) && t.shown(&v("b", "y")));
    assert!(!t.shown(&v("b", "x")) && !t.shown(&v("c", "y")));
}

#[test]
fn conditions_are_capped_and_all_or_any_stands_alone() {
    let nest = |n: usize| (0..n).fold(r#"{"field":"k","is":1}"#.to_string(), |c, _| format!(r#"{{"all":[{c}]}}"#));
    assert!(with_cond(&nest(super::MAX_COND_DEPTH - 1)).is_ok());
    assert!(with_cond(&nest(super::MAX_COND_DEPTH)).is_err());
    let many = |n: usize| format!(r#"{{"any":[{}]}}"#, vec![r#"{"field":"k","is":1}"#; n].join(","));
    assert!(with_cond(&many(super::MAX_COND_PARTS - 1)).is_ok());
    assert!(with_cond(&many(super::MAX_COND_PARTS)).is_err());
    assert!(with_cond(r#"{"all":[{"field":"k","is":1}],"field":"k"}"#).is_err());
    assert!(with_cond(r#"{"all":[]}"#).is_err());
}

#[test]
fn form_keys_are_read() {
    let root = parse(
        r#"{"type":"column","id":"r","children":[
        {"type":"number","id":"d","field":"d","label":"D","positive":true},
        {"type":"target","id":"f","field":"f","label":"F","empty":"whole"},
        {"type":"file","id":"i","field":"i","label":"I","filter":["png"],"filterName":"Images"}]}"#,
    )
    .unwrap();
    let c = root.children();
    assert!(matches!(c[0].kind, Kind::Number { positive: true, .. }));
    assert!(matches!(&c[1].kind, Kind::Target { empty: Some(e), .. } if e == "whole"));
    assert!(matches!(&c[2].kind, Kind::File { filter_name: Some(n), .. } if n == "Images"));
    assert!(parse(r#"{"type":"toggle","id":"t","field":"t","label":"T","positive":true}"#).is_err());
}

#[test]
fn a_choice_caption_shows_unless_hidden_and_its_label_is_still_needed() {
    let choice = |extra: &str| {
        format!(r#"{{"type":"choice","id":"c","field":"c","label":"L","options":[{{"value":1,"label":"A"}}]{extra}}}"#)
    };
    assert!(matches!(parse(&choice("")).unwrap().kind, Kind::Choice { caption: true, .. }));
    assert!(matches!(parse(&choice(r#","caption":false"#)).unwrap().kind, Kind::Choice { caption: false, .. }));
    assert!(parse(&choice(r#","caption":"no""#)).is_err());
    let unlabelled = r#"{"type":"choice","id":"c","field":"c","caption":false,"options":[{"value":1,"label":"A"}]}"#;
    assert!(parse(unlabelled).is_err(), "a hidden caption still names the control");
    assert!(parse(r#"{"type":"toggle","id":"t","field":"t","label":"T","caption":false}"#).is_err());
}

#[test]
fn a_choice_reads_as_chips_and_a_summary_holds_label_value_rows() {
    let tree = json!({"type": "column", "id": "root", "children": [
        {"type": "choice", "id": "c", "label": "t.c", "field": "size", "style": "chips", "options": [{"value": "M3", "label": "M3"}]},
        {"type": "summary", "id": "s", "rows": [{"label": "t.pitch", "value": "0.8 mm"}]},
        {"type": "button", "id": "b", "label": "t.b", "style": "primary"}
    ]});
    let root = parse(&tree.to_string()).unwrap();
    let Kind::Choice { style: ChoiceStyle::Chips, .. } = root.children()[0].kind else { panic!() };
    let Kind::Summary { rows } = &root.children()[1].kind else { panic!() };
    assert_eq!(rows, &vec![SummaryRow { label: "t.pitch".into(), value: "0.8 mm".into() }]);
    let Kind::Button { style: ButtonStyle::Primary, drag: false, .. } = root.children()[2].kind else { panic!() };
}

#[test]
fn a_summary_row_needs_label_and_value_and_nothing_else() {
    for (rows, says) in [
        (json!([{"label": "a"}]), "needs `value`"),
        (json!([{"value": "a"}]), "needs `label`"),
        (json!([{"label": "a", "value": "b", "tone": "warn"}]), "unknown key `tone`"),
        (json!({"label": "a"}), "rows is not a list"),
        (json!([{"label": "a", "value": 5}]), "is not a string"),
    ] {
        let tree = json!({"type": "summary", "id": "s", "rows": rows});
        let e = parse(&tree.to_string()).unwrap_err();
        assert!(e.contains(says), "{e}");
    }
    let many: Vec<Value> = (0..MAX_NODES).map(|i| json!({"label": "a", "value": i.to_string()})).collect();
    let e = parse(&json!({"type": "summary", "id": "s", "rows": many}).to_string()).unwrap_err();
    assert!(e.contains("more than"), "rows count as nodes: {e}");
}

#[test]
fn a_choice_value_the_logic_holds_wins_over_the_hosts_copy_and_a_default_does_not() {
    let raw = |extra: &str| {
        format!(
            r#"{{"type":"column","id":"root","children":[{{"type":"choice","id":"size","label":"k","field":"size",
            "style":"chips","options":[{{"value":"M3","label":"M3"}},{{"value":"M5","label":"M5"}}]{extra}}}]}}"#
        )
    };
    let mut held = values(json!({"size": "M3"}));
    let t = parse(&raw(r#","value":"M5""#)).unwrap();
    t.defaults(&mut held);
    t.held(&mut held);
    assert_eq!(held["size"], "M5");
    let mut kept = values(json!({"size": "M3"}));
    let t = parse(&raw(r#","default":"M5""#)).unwrap();
    t.defaults(&mut kept);
    t.held(&mut kept);
    assert_eq!(kept["size"], "M3");
    let label = r#"{"type":"label","id":"n","text":"x","value":"M5"}"#;
    assert!(parse(label).is_err(), "only a choice holds a value");
}

#[test]
fn a_button_or_list_drags_only_when_it_says_so_and_its_ghost_text_is_capped() {
    let tree = json!({"type": "column", "id": "root", "children": [
        {"type": "button", "id": "go", "label": "k.go", "drag": true, "dragLabel": "ISO 4762 M5x16"},
        {"type": "button", "id": "plain", "label": "k.go"},
        {"type": "list", "id": "rows", "label": "k.rows", "drag": true, "items": [{"id": "a", "label": "k.a"}]}
    ]});
    let root = parse(&tree.to_string()).unwrap();
    let Kind::Button { drag: true, drag_label: Some(l), .. } = &root.children()[0].kind else { panic!() };
    assert_eq!(l, "ISO 4762 M5x16");
    let Kind::Button { drag: false, drag_label: None, .. } = &root.children()[1].kind else { panic!() };
    let Kind::List { drag: true, .. } = &root.children()[2].kind else { panic!() };
    for (node, says) in [
        (json!({"type": "button", "id": "b", "label": "k", "drag": "yes"}), "drag"),
        (json!({"type": "button", "id": "b", "label": "k", "dragLabel": "x".repeat(MAX_DRAG_LABEL + 1)}), "dragLabel"),
        (json!({"type": "button", "id": "b", "label": "k", "dragLabel": 3}), "dragLabel"),
        (json!({"type": "choice", "id": "c", "label": "k", "field": "f", "options": [], "drag": true}), "drag"),
    ] {
        let e = parse(&node.to_string()).unwrap_err();
        assert!(e.contains(says), "{e}");
    }
}

#[test]
fn a_drop_tells_where_it_landed_and_which_item() {
    use crate::viewport::placing::Placement;
    let at = Placement { origin: glam::Vec3::new(1.0, 2.0, 3.0), z: glam::Vec3::Z };
    assert_eq!(dropped(Some(at), None), json!({"placement": {"origin": [1.0, 2.0, 3.0], "zAxis": [0.0, 0.0, 1.0]}}));
    assert_eq!(dropped(None, Some("a")), json!({"placement": null, "item": "a"}));
}

#[test]
fn a_repeat_holds_plain_number_rows_that_alone_may_carry_label_args() {
    let row = r#"{"type":"number","id":"x","field":"x","label":"l","labelArgs":{"axis":"X"}}"#;
    let tree =
        parse(&format!(r#"{{"type":"repeat","id":"r","field":"nodes","key":"id","children":[{row}]}}"#)).unwrap();
    let Kind::Repeat { field, key, children } = &tree.kind else { panic!("not a repeat") };
    assert_eq!((field.as_str(), key.as_str()), ("nodes", "id"));
    assert_eq!(children[0].label_args, [("axis".to_owned(), "X".to_owned())]);
    assert!(tree.children().is_empty());
    let column = parse(r#"{"type":"column","id":"c","children":[{"type":"repeat","id":"r","field":"n","key":"id"}]}"#);
    let column = column.unwrap();
    let mut found = Vec::new();
    column.repeats(&mut found);
    assert_eq!(found.len(), 1);
    let bad = |children: &str, field: &str| {
        parse(&format!(r#"{{"type":"repeat","id":"r","field":"{field}","key":"id","children":[{children}]}}"#))
    };
    assert!(bad(r#"{"type":"toggle","id":"t","field":"t","label":"l"}"#, "nodes").is_err());
    assert!(bad(r#"{"type":"number","id":"t","field":"a.b","label":"l"}"#, "nodes").is_err());
    assert!(bad("", "no.des").is_err());
    assert!(bad(r#"{"type":"repeat","id":"q","field":"f","key":"id"}"#, "nodes").unwrap_err().contains("another"));
    assert!(bad(r#"{"type":"number","id":"t","field":"t","label":"l","labelArgs":{"a":1}}"#, "nodes").is_err());
    assert!(parse(r#"{"type":"number","id":"x","field":"x","label":"l","labelArgs":{"axis":"X"}}"#)
        .unwrap_err()
        .contains("unknown key"));
}

#[test]
fn options_stand_abreast_only_where_the_card_has_room() {
    let options = |labels: &[&str]| labels.iter().map(|l| (json!(l), l.to_string())).collect::<Vec<_>>();
    let fits = |labels: &[&str], room: f32| super::draw::abreast(&options(labels), 4, room, &Strings::default());
    let titled = ["Front view", "Side view", "Base plate"];
    assert!(fits(&titled, 360.));
    assert!(!fits(&titled, 260.), "a phone's card is narrower");
    assert!(fits(&["1", "2", "3"], 124.));
    assert!(!fits(&["1", "2", "3"], 123.), "short options keep their least width and the gaps");
    assert!(!fits(&["1", "2", "3", "4", "5"], 360.));
}

struct Chips {
    focus: gpui::FocusHandle,
    node: Node,
    picked: std::rc::Rc<std::cell::RefCell<Vec<Value>>>,
}

impl gpui::Render for Chips {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use crate::theme::ActiveTheme as _;
        use gpui::{InteractiveElement as _, ParentElement as _};
        let (strings, picked) = (Strings::default(), self.picked.clone());
        let emit: super::draw::Emit = std::rc::Rc::new(move |a, _, _| picked.borrow_mut().push(a.value));
        let surface = super::draw::Surface {
            key: "t",
            strings: &strings,
            values: &Map::new(),
            emit,
            placing: Default::default(),
            width: crate::ui::tokens::PLUGIN_PANEL_W,
        };
        let drawn = super::draw::draw(cx.theme(), &self.node, &surface);
        crate::ui::reach::dialog(&self.focus, gpui::div().track_focus(&self.focus).child(drawn))
    }
}

#[test]
fn chip_choices_are_tab_stops_in_a_dialog_unless_disabled() {
    let picks = |enabled: bool| {
        let mut app = gpui::TestAppContext::single();
        app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
        let mut node = parse(
            &json!({"type": "choice", "id": "size", "field": "size", "label": "l", "style": "chips",
            "options": [{"value": "s", "label": "a"}, {"value": "m", "label": "b"}]})
            .to_string(),
        )
        .unwrap();
        node.enabled = enabled;
        let picked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = picked.clone();
        let (view, cx) = app.add_window_view(|_, cx| Chips { focus: cx.focus_handle(), node, picked: log });
        let root = cx.read(|cx| view.read(cx).focus.clone());
        cx.update(|window, cx| {
            window.activate_window();
            window.focus(&root, cx);
        });
        for _ in 0..2 {
            cx.update(|window, cx| {
                window.refresh();
                crate::ui::reach::step(Some(&root), false, window, cx);
            });
            cx.run_until_parked();
            cx.simulate_keystrokes("enter");
            cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("enter").unwrap() });
            cx.run_until_parked();
        }
        let got = picked.borrow().clone();
        got
    };
    assert_eq!(picks(true), [json!("s"), json!("m")]);
    assert!(picks(false).is_empty());
}

#[test]
fn a_text_is_said_before_the_button_that_is_pressed_next() {
    use gpui::AppContext as _;
    let mut app = gpui::TestAppContext::single();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        crate::theme::kit::bind(cx);
    });
    let node = parse(
        r#"{"type":"column","id":"r","children":[
            {"type":"text","id":"c","label":"x","field":"name"},
            {"type":"button","id":"go","label":"y"}]}"#,
    )
    .unwrap();
    let said = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = said.clone();
    let (_, cx) = app.add_window_view(|window, cx| {
        let chips = cx.new(|cx| Chips { focus: cx.focus_handle(), node, picked: log });
        gpui_kit::base::Root::new(chips, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let press = |cx: &mut gpui::VisualTestContext, y: f32| {
        cx.simulate_click(gpui::point(gpui::px(30.), gpui::px(y)), gpui::Modifiers::none());
        cx.run_until_parked();
    };
    let field = (4..80).step_by(4).find(|y| {
        press(cx, *y as f32);
        cx.simulate_input("a");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let hit = !said.borrow().is_empty();
        said.borrow_mut().clear();
        hit
    });
    let field = field.expect("the field takes text") as f32;
    press(cx, field);
    cx.simulate_input("b");
    for y in (field as i32 + 24..200).step_by(4) {
        press(cx, y as f32);
        if said.borrow().len() > 1 {
            break;
        }
    }
    let said = said.borrow();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].as_str().is_some_and(|s| s.contains('b')) && said[1].is_null(), "{said:?}");
}

#[test]
fn a_toggle_and_a_text_may_hold_the_plugins_value() {
    let t = parse(
        r#"{"type":"column","id":"r","children":[
            {"type":"toggle","id":"a","label":"x","field":"on","value":true},
            {"type":"row","id":"b","children":[{"type":"text","id":"c","label":"x","field":"name","value":"Plate"}]},
            {"type":"toggle","id":"d","label":"x","field":"free"}]}"#,
    )
    .unwrap();
    let mut held = Default::default();
    t.held(&mut held);
    assert_eq!(json!(held), json!({"name": "Plate", "on": true}));
}

#[test]
fn a_sheet_stands_alone_at_the_root() {
    let sheet = r#"{"type":"sheet","id":"s","width":297,"height":210,"marks":[{"line":[0,0,1,1]}]}"#;
    assert!(matches!(parse(sheet).unwrap().kind, Kind::Sheet(_)));
    let inside = format!(r#"{{"type":"column","id":"r","children":[{sheet}]}}"#);
    assert!(parse(&inside).unwrap_err().contains("alone"));
    let bad = r#"{"type":"sheet","id":"s","width":297,"height":210,"marks":[{"star":1}]}"#;
    assert!(parse(bad).unwrap_err().contains("marks[0]"));
}
