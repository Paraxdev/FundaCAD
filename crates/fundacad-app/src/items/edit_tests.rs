use std::collections::{BTreeMap, HashMap};

use serde_json::{json, Map, Value};

use super::*;
use crate::items::{BodyRef, Category, Eye, Kind, Node, Rename};

fn doc() -> Map<String, Value> {
    json!({
        "features": [{"id": "s1", "type": "sketch"}, {"id": "s2", "type": "sketch", "name": "Old"}, {"id": "dp", "type": "datumPlane"}],
        "elements": [{"id": "e1", "name": "Rig"}],
        "bodyVisibility": {"body2": false},
    })
    .as_object()
    .unwrap()
    .clone()
}

fn built() -> Vec<BodyRef> {
    vec![BodyRef::new("body1", "Box"), BodyRef::new("body2", "Lid"), BodyRef::new("body3", "Pin")]
}

fn changes(v: &[(&str, bool)]) -> Vec<(String, bool)> {
    v.iter().map(|(k, b)| (k.to_string(), *b)).collect()
}

#[test]
fn each_category_writes_its_own_table() {
    let mut d = doc();
    set_visibility(&mut d, Category::Sketches, &changes(&[("s1", false)]), &HashMap::new()).unwrap();
    set_visibility(&mut d, Category::Datums, &changes(&[("dp", false)]), &HashMap::new()).unwrap();
    set_visibility(&mut d, Category::Bodies, &changes(&[("body1", false)]), &HashMap::new()).unwrap();
    assert_eq!(d["sketchVisibility"], json!({"s1": false}));
    assert_eq!(d["planeVisibility"], json!({"dp": false}));
    assert_eq!(d["bodyVisibility"], json!({"body1": false, "body2": false}));
}

#[test]
fn a_folder_head_stands_for_every_body_under_it() {
    let mut d = doc();
    let groups = HashMap::from([("g:e:e1".to_string(), vec!["body1".to_string(), "body3".to_string()])]);
    set_visibility(&mut d, Category::Bodies, &changes(&[("g:e:e1", false)]), &groups).unwrap();
    assert_eq!(d["bodyVisibility"], json!({"body1": false, "body2": false, "body3": false}));
}

#[test]
fn rows_cover_the_whole_category_with_its_defaults() {
    let d = doc();
    let rows = vis_rows(&d, &built(), Category::Bodies);
    assert_eq!(rows, BTreeMap::from([("body1".into(), true), ("body2".into(), false), ("body3".into(), true)]));
    let sketches = vis_rows(&d, &[], Category::Sketches);
    assert_eq!(sketches, BTreeMap::from([("s1".into(), true), ("s2".into(), true)]));
}

#[test]
fn show_only_hides_the_rest_and_invert_flips_each() {
    let rows = vis_rows(&doc(), &built(), Category::Bodies);
    let mut only = show_only(&rows, &["body2".to_string()]);
    only.sort();
    assert_eq!(only, changes(&[("body1", false), ("body2", true), ("body3", false)]));
    assert_eq!(invert(&rows), changes(&[("body1", false), ("body2", true), ("body3", false)]));
}

#[test]
fn a_second_alt_click_puts_the_rest_back() {
    let rows = BTreeMap::from([("a".to_string(), true), ("b".to_string(), false), ("c".to_string(), true)]);
    let mut solo = Solo::default();
    let mut first = solo.toggle(Category::Sketches, "b", &rows);
    first.sort();
    assert_eq!(first, changes(&[("a", false), ("b", true), ("c", false)]));
    let soloed = BTreeMap::from([("a".to_string(), false), ("b".to_string(), true), ("c".to_string(), false)]);
    assert_eq!(solo.toggle(Category::Sketches, "b", &soloed), changes(&[("a", true), ("b", false), ("c", true)]));
}

#[test]
fn an_ordinary_change_forgets_the_solo() {
    let rows = BTreeMap::from([("a".to_string(), true), ("b".to_string(), true)]);
    let mut solo = Solo::default();
    solo.toggle(Category::Sketches, "a", &rows);
    solo.forget(Category::Sketches);
    let mut again = solo.toggle(Category::Sketches, "a", &rows);
    again.sort();
    assert_eq!(again, changes(&[("a", true), ("b", false)]));
}

#[test]
fn renames_write_where_each_row_keeps_its_name() {
    let mut d = doc();
    rename(&mut d, &Rename::Body("body1".into()), "  Base ").unwrap();
    assert_eq!(d["bodyNames"], json!({"body1": "Base"}));
    rename(&mut d, &Rename::Body("body1".into()), " ").unwrap();
    assert!(!d.contains_key("bodyNames"));
    rename(&mut d, &Rename::Feature("s1".into()), "Profile").unwrap();
    assert_eq!(d["features"][0]["name"], "Profile");
    rename(&mut d, &Rename::Feature("s2".into()), "").unwrap();
    assert!(d["features"][1].get("name").is_none());
    rename(&mut d, &Rename::Element("e1".into()), "").unwrap();
    rename(&mut d, &Rename::Element("e1".into()), "Frame").unwrap();
    assert_eq!(d["elements"][0]["name"], "Frame");
    assert!(rename(&mut d, &Rename::Feature("gone".into()), "x").is_err());
}

const ORDER: [&str; 5] = ["a", "b", "c", "d", "e"];

fn order() -> Vec<String> {
    ORDER.map(String::from).to_vec()
}

const PLAIN: Mods = Mods { toggle: false, range: false };
const CTRL: Mods = Mods { toggle: true, range: false };
const SHIFT: Mods = Mods { toggle: false, range: true };

fn keys(s: &Selection) -> Vec<&str> {
    s.keys.iter().map(String::as_str).collect()
}

#[test]
fn a_plain_click_selects_one_and_ctrl_toggles() {
    let one = select_row(&Selection::default(), &order(), "b", PLAIN);
    assert_eq!((keys(&one), one.anchor.as_deref()), (vec!["b"], Some("b")));
    let two = select_row(&one, &order(), "d", CTRL);
    assert_eq!((keys(&two), two.anchor.as_deref()), (vec!["b", "d"], Some("d")));
    let back = select_row(&two, &order(), "b", CTRL);
    assert_eq!((keys(&back), back.anchor.as_deref()), (vec!["d"], Some("b")));
}

#[test]
fn shift_runs_from_the_same_anchor_either_way() {
    let anchored = select_row(&Selection::default(), &order(), "b", PLAIN);
    let wide = select_row(&anchored, &order(), "e", SHIFT);
    assert_eq!(keys(&wide), ["b", "c", "d", "e"]);
    let narrow = select_row(&wide, &order(), "c", SHIFT);
    assert_eq!((keys(&narrow), narrow.anchor.as_deref()), (vec!["b", "c"], Some("b")));
    let up = select_row(&select_row(&Selection::default(), &order(), "d", PLAIN), &order(), "a", SHIFT);
    assert_eq!(keys(&up), ["a", "b", "c", "d"]);
    assert_eq!(keys(&select_row(&Selection::default(), &order(), "c", SHIFT)), ["c"]);
}

#[test]
fn ctrl_shift_adds_the_run() {
    let mut sel = select_row(&Selection::default(), &order(), "a", PLAIN);
    sel = select_row(&sel, &order(), "c", CTRL);
    sel = select_row(&sel, &order(), "e", Mods { toggle: true, range: true });
    assert_eq!(keys(&sel), ["a", "c", "d", "e"]);
}

#[test]
fn a_folder_click_takes_adds_or_removes_its_members() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(select_group(&s(&["x"]), &s(&["a", "b"]), PLAIN), s(&["a", "b"]));
    assert_eq!(select_group(&s(&["x", "a"]), &s(&["a", "b"]), CTRL), s(&["x", "a", "b"]));
    assert_eq!(select_group(&s(&["x", "a", "b"]), &s(&["a", "b"]), CTRL), s(&["x"]));
    assert_eq!(act_on(&s(&["a", "b"]), "b"), s(&["a", "b"]));
    assert_eq!(act_on(&s(&["a", "b"]), "c"), s(&["c"]));
}

#[test]
fn showing_what_is_shown_writes_nothing() {
    let mut d = doc();
    let before = d.clone();
    set_visibility(&mut d, Category::Bodies, &changes(&[("body1", true), ("body2", false)]), &HashMap::new()).unwrap();
    set_visibility(&mut d, Category::Sketches, &changes(&[("s1", true)]), &HashMap::new()).unwrap();
    assert_eq!(d, before);
}

#[test]
fn a_reference_image_rename_writes_its_name_and_ignores_a_blank_one() {
    let mut d = doc();
    d.insert("referenceImages".into(), json!([{"id": "ri1", "name": "a.png", "image": "0".repeat(32), "keep": 1}]));
    rename(&mut d, &Rename::RefImage("ri1".into()), "  Mat ").unwrap();
    assert_eq!(d["referenceImages"][0]["name"], "Mat");
    assert_eq!(d["referenceImages"][0]["keep"], 1);
    rename(&mut d, &Rename::RefImage("ri1".into()), " ").unwrap();
    assert_eq!(d["referenceImages"][0]["name"], "Mat");
    assert!(rename(&mut d, &Rename::RefImage("gone".into()), "x").is_err());
}

fn eyed(k: &str, category: Category, key: &str, ids: &[&str]) -> Node {
    let mut n = Node::row(k.to_string(), 1, k.to_string(), "body");
    let ids = ids.iter().map(|s| s.to_string()).collect();
    n.eye = Some(Eye { category, key: key.to_string(), ids, visible: true });
    n
}

fn drawn() -> Vec<Node> {
    vec![
        eyed("g:e:1", Category::Bodies, "g:e:1", &["b4", "b9"]),
        eyed("b:b2", Category::Bodies, "b2", &[]),
        eyed("b:b7", Category::Bodies, "b7", &[]),
        Node::row("j:j3".to_string(), 1, "Base → Arm".to_string(), "joint"),
        eyed("s:sk5", Category::Sketches, "sk5", &[]),
        eyed("p:dp8", Category::Planes, "dp8", &[]),
    ]
}

fn picked(keys: &[&str]) -> Selection {
    Selection { keys: keys.iter().map(|k| k.to_string()).collect(), anchor: keys.first().map(|k| k.to_string()) }
}

#[test]
fn hiding_nothing_selected_writes_nothing() {
    assert_eq!(hide_selected(&drawn(), &picked(&[])), Vec::<VisEdit>::new());
    assert_eq!(hide_selected(&[], &picked(&["b:b2"])), Vec::<VisEdit>::new());
}

#[test]
fn one_selected_sketch_hides_only_it() {
    assert_eq!(
        hide_selected(&drawn(), &picked(&["s:sk5"])),
        vec![(Category::Sketches, changes(&[("sk5", false)]), HashMap::new())]
    );
}

#[test]
fn mixed_categories_hide_in_drawn_order_with_their_groups() {
    let sel = picked(&["p:dp8", "b:b7", "g:e:1", "b:b2"]);
    let groups = HashMap::from([("g:e:1".to_string(), vec!["b4".to_string(), "b9".to_string()])]);
    assert_eq!(
        hide_selected(&drawn(), &sel),
        vec![
            (Category::Bodies, changes(&[("g:e:1", false), ("b2", false), ("b7", false)]), groups),
            (Category::Planes, changes(&[("dp8", false)]), HashMap::new()),
        ]
    );
}

#[test]
fn stale_keys_and_rows_without_an_eye_are_skipped() {
    let sel = picked(&["b:gone", "j:j3", "s:sk5", "s:old"]);
    assert_eq!(hide_selected(&drawn(), &sel), vec![(Category::Sketches, changes(&[("sk5", false)]), HashMap::new())]);
    assert_eq!(hide_selected(&drawn(), &picked(&["j:j3", "b:gone"])), Vec::<VisEdit>::new());
}

#[test]
fn a_plain_eye_edits_its_key_and_a_group_eye_carries_its_bodies() {
    let plain = Eye { category: Category::Lights, key: "l7".to_string(), ids: vec![], visible: false };
    assert_eq!(eye_edit(&plain, true), (Category::Lights, changes(&[("l7", true)]), HashMap::new()));
    assert_eq!(flat_ids(&plain), vec!["l7".to_string()]);
    let group = Eye {
        category: Category::Bodies,
        key: "g:n:f2/3".to_string(),
        ids: vec!["b5".to_string(), "b11".to_string(), "b12".to_string()],
        visible: true,
    };
    assert_eq!(
        eye_edit(&group, false),
        (
            Category::Bodies,
            changes(&[("g:n:f2/3", false)]),
            HashMap::from([("g:n:f2/3".to_string(), group.ids.clone())])
        )
    );
    assert_eq!(flat_ids(&group), group.ids);
}

fn menu_nodes() -> Vec<Node> {
    let mut group = eyed("g:e:4", Category::Bodies, "g:e:4", &["b6", "b8"]);
    group.kind = Kind::Folder { count: 2, collapsed: false, members: vec!["b6".to_string(), "b8".to_string()] };
    vec![
        group,
        eyed("b:b6", Category::Bodies, "b6", &[]),
        eyed("b:b8", Category::Bodies, "b8", &[]),
        eyed("s:sk5", Category::Sketches, "sk5", &[]),
        eyed("b:b3", Category::Bodies, "b3", &[]),
        eyed("l:l2", Category::Lights, "l2", &[]),
    ]
}

fn eye(k: &str) -> Eye {
    menu_nodes().into_iter().find(|n| n.k == k).and_then(|n| n.eye).unwrap()
}

#[test]
fn a_row_menu_picks_the_anchor_and_its_selected_category_in_drawn_order() {
    let sel = picked(&["b:b3", "s:sk5", "b:b8", "b:b6"]);
    assert_eq!(picked_eyes(&menu_nodes(), &sel, "b:b8", Category::Bodies), vec![eye("b:b6"), eye("b:b8"), eye("b:b3")]);
    assert_eq!(picked_eyes(&menu_nodes(), &sel, "s:sk5", Category::Sketches), vec![eye("s:sk5")]);
}

#[test]
fn a_selected_folder_is_picked_only_as_the_anchor() {
    let sel = picked(&["g:e:4", "b:b3"]);
    assert_eq!(picked_eyes(&menu_nodes(), &sel, "b:b3", Category::Bodies), vec![eye("b:b3")]);
    assert_eq!(picked_eyes(&menu_nodes(), &sel, "g:e:4", Category::Bodies), vec![eye("g:e:4"), eye("b:b3")]);
}

#[test]
fn the_pick_reads_the_selection_when_the_entry_is_clicked() {
    let at_open = picked(&["b:b6", "b:b8"]);
    assert_eq!(picked_eyes(&menu_nodes(), &at_open, "b:b6", Category::Bodies).len(), 2);
    let grown = picked(&["b:b6", "b:b8", "b:b3"]);
    assert_eq!(
        picked_eyes(&menu_nodes(), &grown, "b:b6", Category::Bodies),
        vec![eye("b:b6"), eye("b:b8"), eye("b:b3")]
    );
}

#[test]
fn a_gone_anchor_with_nothing_selected_picks_nothing() {
    assert_eq!(picked_eyes(&menu_nodes(), &picked(&[]), "b:b9", Category::Bodies), Vec::<Eye>::new());
    assert_eq!(picked_eyes(&[], &picked(&["b:b6"]), "b:b6", Category::Bodies), Vec::<Eye>::new());
}

#[test]
fn the_menu_count_is_the_pick_for_one_row_and_many() {
    let sel = picked(&["b:b6", "b:b3", "b:b8"]);
    let one = Selection { keys: act_on(&sel.keys, "s:sk5"), anchor: Some("s:sk5".to_string()) };
    assert_eq!(picked_eyes(&menu_nodes(), &one, "s:sk5", Category::Sketches).len(), 1);
    let many = Selection { keys: act_on(&sel.keys, "b:b3"), anchor: Some("b:b3".to_string()) };
    assert_eq!(picked_eyes(&menu_nodes(), &many, "b:b3", Category::Bodies).len(), 3);
}

#[test]
fn eyes_edit_merges_each_eye_and_its_group() {
    assert_eq!(eyes_edit(Category::Bodies, &[], false), (Category::Bodies, vec![], HashMap::new()));
    assert_eq!(
        eyes_edit(Category::Sketches, &[eye("s:sk5")], true),
        (Category::Sketches, changes(&[("sk5", true)]), HashMap::new())
    );
    let groups = HashMap::from([("g:e:4".to_string(), vec!["b6".to_string(), "b8".to_string()])]);
    assert_eq!(
        eyes_edit(Category::Bodies, &[eye("b:b3"), eye("g:e:4"), eye("b:b8")], false),
        (Category::Bodies, changes(&[("b3", false), ("g:e:4", false), ("b8", false)]), groups)
    );
}

#[test]
fn light_targets_follow_the_anchor_or_the_selection() {
    let sel: Vec<String> = ["l:l2", "b:b6", "l:l9", "l:l4"].iter().map(|s| s.to_string()).collect();
    let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(light_targets(&sel, Some("l:l9")), ids(&["l2", "l9", "l4"]));
    assert_eq!(light_targets(&sel, Some("l:l7")), ids(&["l7"]));
    assert_eq!(light_targets(&sel, None), ids(&["l2", "l9", "l4"]));
    assert_eq!(light_targets(&sel[1..2], None), Vec::<String>::new());
    assert_eq!(light_targets(&[], None), Vec::<String>::new());
}

fn folder(k: &str, members: &[&str]) -> Node {
    let members: Vec<String> = members.iter().map(|s| s.to_string()).collect();
    Node {
        kind: Kind::Folder { count: members.len(), collapsed: false, members },
        ..Node::row(k.into(), 1, k.into(), "assembly")
    }
}

fn picked_of(keys: &[&str]) -> Selection {
    Selection { keys: keys.iter().map(|s| s.to_string()).collect(), anchor: None }
}

#[test]
fn a_folder_reads_selected_only_when_every_body_under_it_is_picked() {
    let outer = folder("n:f1/0", &["b3", "b8", "b11", "b14"]);
    let inner = folder("n:f1/2", &["b11", "b14"]);
    let empty = folder("e:e5", &[]);
    let bodies = folder("f:Bodies", &[]);
    let rows = [
        outer,
        inner,
        empty,
        bodies,
        Node::row("b:b8".into(), 2, "Arm".into(), "body"),
        Node::row("l:k2".into(), 1, "Key".into(), "light"),
    ];
    let shown = |keys: &[&str]| -> Vec<bool> {
        let sel = picked_of(keys);
        let p = Picked::new(&sel);
        rows.iter().map(|n| p.row(n)).collect()
    };
    assert_eq!(shown(&[]), [false, false, false, false, false, false]);
    assert_eq!(shown(&["b:b14"]), [false, false, false, false, false, false]);
    assert_eq!(shown(&["b:b11", "b:b14"]), [false, true, false, false, false, false]);
    assert_eq!(shown(&["b:b3", "b:b11", "b:b14"]), [false, true, false, false, false, false]);
    assert_eq!(shown(&["b:b3", "b:b8", "b:b11", "b:b14"]), [true, true, false, false, true, false]);
    assert_eq!(shown(&["b:b3", "b:b8", "b:b11", "b:b14", "l:k2", "x:b3"]), [true, true, false, false, true, true]);
    // A bare id without its b: prefix is not a picked body.
    assert_eq!(shown(&["b3", "b8", "b11", "b14"]), [false, false, false, false, false, false]);
}

#[test]
fn a_folder_of_many_bodies_checks_its_selection_without_a_stall() {
    let ids: Vec<String> = (0..2400).map(|i| format!("body{}", 7 + 3 * i)).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let head = folder("n:f2/0", &refs);
    let keys: Vec<String> = ids.iter().map(|id| format!("b:{id}")).collect();
    let sel = Selection { keys, anchor: None };
    let rows: Vec<Node> =
        std::iter::once(head).chain(ids.iter().map(|id| Node::row(format!("b:{id}"), 2, id.clone(), "body"))).collect();
    let started = std::time::Instant::now();
    let p = Picked::new(&sel);
    let on = rows.iter().filter(|n| p.row(n)).count();
    // Measured about 2 ms in a debug build; the old per row scan of the keys took over a second here.
    assert!(started.elapsed().as_millis() < 2000, "{:?}", started.elapsed());
    assert_eq!(on, 2401);
}
