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
    let memo: Memo<NodesKey, Vec<Node>> = Memo::default();
    let before = memo.get(plain_key(6, vec![]), |k| build_nodes(&doc, k));
    lights::put(&mut doc, &Light::new(Kind::Sun, "light2", "Sky"));
    let stale = memo.get(plain_key(6, vec![]), |k| build_nodes(&doc, k));
    assert!(std::rc::Rc::ptr_eq(&before, &stale));
    let after = memo.get(plain_key(7, vec![]), |k| build_nodes(&doc, k));
    assert_eq!(*after, direct(&doc, &[]));
    assert_eq!(after.iter().filter(|n| n.k.starts_with("l:")).count(), 2);
}
