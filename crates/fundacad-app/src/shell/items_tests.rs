use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use fundacad_client::Doc;
use serde_json::json;

use super::{build_nodes, vis_label, Category, NodesKey};
use crate::i18n::{self, Catalog};
use crate::items::{self, BodyRef, Collapse, Filter, Inputs, Memo, Node, Same};
use crate::viewport::lights::{self, Kind, Light};
use crate::viewport::scene::Body;

#[test]
fn a_visibility_change_is_worded_for_undo() {
    let edit = |c: &[bool]| (Category::Bodies, c.iter().map(|v| ("b".to_string(), *v)).collect(), HashMap::new());
    assert_eq!(vis_label(&[edit(&[false])]), "Hide 1 item");
    assert_eq!(vis_label(&[edit(&[true, true])]), "Show 2 items");
    assert_eq!(vis_label(&[edit(&[true]), edit(&[false])]), "Visibility");
}

fn built(id: &str, name: &str) -> Arc<Body> {
    Arc::new(Body { id: id.into(), name: name.into(), ..Body::default() })
}

struct Base {
    bodies: Vec<Arc<Body>>,
    language: Arc<Catalog>,
}

impl Base {
    fn new() -> Self {
        Self { bodies: vec![built("b7", "Arm"), built("b12", "Base")], language: i18n::current() }
    }

    fn key(&self) -> NodesKey {
        let mut collapse = Collapse::default();
        collapse.toggle("f:Sketches");
        NodesKey {
            doc: 4,
            bodies: Same(self.bodies.clone()),
            collapse,
            filter: Filter::All,
            errors: HashSet::from(["f3".to_string()]),
            props: false,
            language: Same(vec![self.language.clone()]),
        }
    }
}

#[test]
fn the_same_inputs_make_an_equal_key() {
    let base = Base::new();
    assert!(base.key() == base.key());
}

#[test]
fn each_key_field_changed_alone_makes_a_different_key() {
    let base = Base::new();
    let changed: Vec<(&str, NodesKey)> = vec![
        ("doc", NodesKey { doc: 5, ..base.key() }),
        ("a third body", {
            let mut more = base.bodies.clone();
            more.push(built("b31", "Lid"));
            NodesKey { bodies: Same(more), ..base.key() }
        }),
        ("the same bodies rebuilt", {
            let copies = base.bodies.iter().map(|b| Arc::new((**b).clone())).collect();
            NodesKey { bodies: Same(copies), ..base.key() }
        }),
        ("another fold", {
            let mut key = base.key();
            key.collapse.toggle("f:Bodies");
            key
        }),
        ("filter", NodesKey { filter: Filter::Bodies, ..base.key() }),
        ("no errors", NodesKey { errors: HashSet::new(), ..base.key() }),
        ("two errors", NodesKey { errors: HashSet::from(["f3".to_string(), "f9".to_string()]), ..base.key() }),
        ("Render", NodesKey { props: true, ..base.key() }),
        ("language", NodesKey { language: Same(vec![Arc::new(Catalog::english())]), ..base.key() }),
    ];
    for (what, key) in changed {
        assert!(base.key() != key, "{what} left the key equal");
    }
}

fn plain_key(doc: u64, bodies: Vec<Arc<Body>>) -> NodesKey {
    NodesKey {
        doc,
        bodies: Same(bodies),
        collapse: Collapse::default(),
        filter: Filter::All,
        errors: HashSet::new(),
        props: false,
        language: Same(vec![i18n::current()]),
    }
}

fn direct(doc: &Doc, bodies: &[Arc<Body>]) -> Vec<Node> {
    let refs: Vec<BodyRef> = bodies.iter().map(|b| BodyRef::of(b)).collect();
    let errors = HashSet::new();
    items::nodes(&Inputs { doc, bodies: &refs, collapse: &Collapse::default(), filter: Filter::All, errors: &errors })
}

#[test]
fn a_second_document_keeps_nothing_of_the_first() {
    let first = json!({
        "features": [{"id": "s4", "type": "sketch", "name": "Profile"}, {"id": "ex2", "type": "extrude"}],
        "bodyIds": {"ex2:0": "b7"},
        "bodyNames": {"b7": "Arm"},
    });
    let first: Doc = first.as_object().unwrap().clone();
    let mut second = Doc::new();
    lights::put(&mut second, &Light::new(Kind::Spot, "light3", "Key"));
    let arm = vec![built("b7", "Arm")];

    let memo: Memo<NodesKey, Vec<Node>> = Memo::default();
    let a = memo.get(plain_key(1, arm.clone()), |k| build_nodes(&first, k));
    assert_eq!(*a, direct(&first, &arm));
    assert!(a.iter().any(|n| n.k == "b:b7") && a.iter().any(|n| n.k == "s:s4"));

    let b = memo.get(plain_key(2, vec![]), |k| build_nodes(&second, k));
    assert_eq!(*b, direct(&second, &[]));
    assert!(b.iter().any(|n| n.k == "l:light3"));
    let rows_of = |nodes: &[Node]| -> Vec<String> {
        nodes.iter().filter(|n| matches!(n.kind, items::Kind::Row)).map(|n| n.k.clone()).collect()
    };
    assert_eq!(rows_of(&a), ["o:XY", "o:XZ", "o:YZ", "b:b7", "s:s4"]);
    assert_eq!(rows_of(&b), ["o:XY", "o:XZ", "o:YZ", "l:light3"]);
}

#[test]
fn a_document_change_alone_rebuilds_the_rows() {
    let mut doc = Doc::new();
    lights::put(&mut doc, &Light::new(Kind::Point, "light1", "Fill"));
    // One catalog for all keys, as a test beside this one may load the languages again.
    let language = i18n::current();
    let key = |doc| NodesKey { language: Same(vec![language.clone()]), ..plain_key(doc, vec![]) };
    let memo: Memo<NodesKey, Vec<Node>> = Memo::default();
    let before = memo.get(key(6), |k| build_nodes(&doc, k));
    lights::put(&mut doc, &Light::new(Kind::Sun, "light2", "Sky"));
    let stale = memo.get(key(6), |k| build_nodes(&doc, k));
    assert!(std::rc::Rc::ptr_eq(&before, &stale));
    let after = memo.get(key(7), |k| build_nodes(&doc, k));
    assert_eq!(*after, direct(&doc, &[]));
    assert_eq!(after.iter().filter(|n| n.k.starts_with("l:")).count(), 2);
}

#[test]
fn clicking_an_assembly_head_marks_it_and_every_folder_and_body_inside_selected() {
    let doc: Doc = json!({"features": [{"id": "f1", "type": "import", "nodes": [
        {"name": "SV08", "parent": null}, {"name": "Toolhead", "parent": 0}, {"name": "Frame", "parent": 0}]}]})
    .as_object()
    .unwrap()
    .clone();
    let under = |id: &str, name: &str, node: &str| {
        let mut b = Body { id: id.into(), name: name.into(), ..Body::default() };
        b.fields.insert("nodeRef".into(), json!(node));
        Arc::new(b)
    };
    let bodies = vec![
        under("body4", "Fan", "f1/1"),
        under("body9", "Nozzle", "f1/1"),
        under("body13", "Rail", "f1/2"),
        under("body21", "Belt", "f1/2"),
    ];
    let refs: Vec<BodyRef> = bodies.iter().map(|b| BodyRef::of(b)).collect();
    let mut open = Collapse::default();
    for k in ["n:f1/0", "n:f1/1", "n:f1/2"] {
        open.toggle(k);
    }
    let errors = HashSet::new();
    let rows =
        items::nodes(&Inputs { doc: &doc, bodies: &refs, collapse: &open, filter: Filter::All, errors: &errors });
    let at = |label: &str| rows.iter().find(|n| n.label == label).unwrap_or_else(|| panic!("no row {label}"));
    let members = |n: &Node| match &n.kind {
        items::Kind::Folder { members, .. } => members.iter().map(|id| format!("b:{id}")).collect::<Vec<_>>(),
        _ => panic!("{} is not a folder", n.k),
    };
    let shown = |sel: &items::Selection| -> Vec<(String, bool)> {
        let p = items::Picked::new(sel);
        rows.iter()
            .filter(|n| n.k.starts_with("b:") || n.k.starts_with("n:"))
            .map(|n| (n.label.clone(), p.row(n)))
            .collect()
    };
    let head = at("SV08");
    let keys = items::select_group(&[], &members(head), items::Mods::default());
    let sel = items::Selection { keys, anchor: None };
    assert!(!sel.has(&head.k));
    let all = |on: bool| -> Vec<(String, bool)> {
        ["SV08", "Toolhead", "Fan", "Nozzle", "Frame", "Rail", "Belt"].iter().map(|l| (l.to_string(), on)).collect()
    };
    assert_eq!(shown(&sel), all(true));

    let keys = items::select_group(&[], &members(at("Toolhead")), items::Mods::default());
    let want: Vec<(String, bool)> = [
        ("SV08", false),
        ("Toolhead", true),
        ("Fan", true),
        ("Nozzle", true),
        ("Frame", false),
        ("Rail", false),
        ("Belt", false),
    ]
    .iter()
    .map(|(l, on)| (l.to_string(), *on))
    .collect();
    assert_eq!(shown(&items::Selection { keys, anchor: None }), want);
    let mut keys = items::select_group(&[], &members(head), items::Mods::default());
    keys.retain(|k| k != "b:body21");
    let want: Vec<(String, bool)> = [
        ("SV08", false),
        ("Toolhead", true),
        ("Fan", true),
        ("Nozzle", true),
        ("Frame", false),
        ("Rail", true),
        ("Belt", false),
    ]
    .iter()
    .map(|(l, on)| (l.to_string(), *on))
    .collect();
    assert_eq!(shown(&items::Selection { keys, anchor: None }), want);
    assert_eq!(shown(&items::Selection::default()), all(false));
}
