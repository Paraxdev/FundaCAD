use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

use super::*;

fn doc(v: Value) -> Map<String, Value> {
    v.as_object().expect("an object").clone()
}

fn node(name: &str, parent: Option<usize>) -> AsmNode {
    AsmNode { name: name.into(), parent }
}

/// A root with a subassembly instanced twice, each holding two products, as the engine emits asm_nested.step.
fn nested() -> Trees {
    let nodes = vec![
        node("Robot", None),
        node("Electronics", Some(0)),
        node("Board", Some(1)),
        node("MCU", Some(2)),
        node("Header (x2)", Some(2)),
        node("Board", Some(1)),
        node("MCU", Some(5)),
        node("Header (x2)", Some(5)),
        node("Chassis", Some(0)),
    ];
    HashMap::from([("f1".to_string(), nodes)])
}

fn body(id: &str, name: &str, node_ref: Option<&str>) -> BodyRef {
    BodyRef { id: id.into(), name: name.into(), node_ref: node_ref.map(str::to_string) }
}

#[test]
fn no_assembly_when_no_body_belongs_to_one() {
    assert!(assembly_groups(&[body("body1", "Body1", None)], &nested()).is_none());
}

#[test]
fn a_body_nests_under_its_products_whole_ancestor_chain() {
    let out = assembly_groups(&[body("body1", "MCU", Some("f1/3"))], &nested()).unwrap();
    assert_eq!(out.roots.len(), 1);
    assert_eq!(out.roots[0].label, "Robot");
    assert_eq!(out.roots[0].children[0].label, "Electronics");
    assert_eq!(out.roots[0].children[0].children[0].label, "Board");
    assert_eq!(out.ancestors["body1"], ["n:f1/0", "n:f1/1", "n:f1/2", "n:f1/3"]);
}

#[test]
fn two_occurrences_of_one_subassembly_stay_apart() {
    let out =
        assembly_groups(&[body("body1", "MCU", Some("f1/3")), body("body2", "MCU", Some("f1/6"))], &nested()).unwrap();
    let electronics = &out.roots[0].children[0];
    let labels: Vec<_> = electronics.children.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["Board", "Board"]);
    assert_ne!(electronics.children[0].key, electronics.children[1].key);
}

#[test]
fn every_solid_of_a_product_sits_under_one_node_and_counts_go_deep() {
    let bodies = [
        body("body1", "MCU", Some("f1/3")),
        body("body2", "Header (x2) 1", Some("f1/4")),
        body("body3", "Header (x2) 2", Some("f1/4")),
        body("body4", "MCU", Some("f1/6")),
        body("body5", "Chassis", Some("f1/8")),
    ];
    let out = assembly_groups(&bodies, &nested()).unwrap();
    let board = &out.roots[0].children[0].children[0];
    assert_eq!(board.children[1].bodies.len(), 2);
    assert_eq!(out.roots[0].total, 5);
    assert_eq!(out.roots[0].children[0].total, 4);
}

#[test]
fn an_unresolved_node_ref_keeps_its_body_loose() {
    let bodies = [
        body("body1", "MCU", Some("f1/3")),
        body("body2", "Orphan", Some("f1/999")),
        body("body3", "Wrong feature", Some("f9/0")),
        body("body4", "Malformed", Some("nonsense")),
    ];
    let out = assembly_groups(&bodies, &nested()).unwrap();
    let loose: Vec<_> = out.loose.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(loose, ["Orphan", "Wrong feature", "Malformed"]);
}

#[test]
fn a_cyclic_parent_chain_ends_and_files_the_body() {
    let trees = HashMap::from([("f1".to_string(), vec![node("A", Some(1)), node("B", Some(0))])]);
    let out = assembly_groups(&[body("body1", "x", Some("f1/0"))], &trees).unwrap();
    assert!(out.loose.is_empty());
    assert_eq!(out.roots.len(), 1);
}

#[test]
fn an_unnamed_product_reads_part() {
    let trees = HashMap::from([("f1".to_string(), vec![node("", None)])]);
    let out = assembly_groups(&[body("body1", "x", Some("f1/0"))], &trees).unwrap();
    assert_eq!(out.roots[0].label, "Part");
}

fn el(id: &str, name: &str, parent: Option<&str>) -> ElementDef {
    ElementDef { id: id.into(), name: name.into(), parent: parent.map(str::to_string) }
}

fn assigned(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[test]
fn elements_nest_count_and_keep_empty_ones() {
    let bodies = [body("body1", "A", None), body("body2", "B", None), body("body3", "C", None)];
    let elements = [el("e1", "Rig", None), el("e2", "Motor", Some("e1")), el("e3", "Empty", None)];
    let out = body_tree(&bodies, &Trees::new(), &elements, &assigned(&[("body1", "e1"), ("body2", "e2")]));
    assert_eq!(out.groups.len(), 2);
    assert_eq!((out.groups[0].label.as_str(), out.groups[0].total), ("Rig", 2));
    assert_eq!(out.groups[0].children[0].bodies[0].id, "body2");
    assert_eq!(out.groups[1].total, 0);
    assert_eq!(out.loose.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["body3"]);
    assert_eq!(out.ancestors["body2"], ["e:e1", "e:e2"]);
}

#[test]
fn a_filed_body_leaves_its_imported_node_and_elements_come_first() {
    let bodies = [body("body0", "Loose", None), body("body1", "MCU", Some("f1/3")), body("body2", "MCU", Some("f1/6"))];
    let out = body_tree(&bodies, &nested(), &[el("e1", "Spares", None)], &assigned(&[("body1", "e1")]));
    let kinds: Vec<_> = out.groups.iter().map(|g| (g.kind, g.total)).collect();
    assert_eq!(kinds, [(GroupKind::Element, 1), (GroupKind::Assembly, 1)]);
    assert_eq!(out.ancestors["body1"], ["e:e1"]);
    assert_eq!(out.ancestors["body2"][0], "n:f1/0");
    assert_eq!(out.loose[0].id, "body0");
}

#[test]
fn an_assignment_to_a_missing_element_is_ignored() {
    let out = body_tree(&[body("body1", "A", None)], &Trees::new(), &[], &assigned(&[("body1", "gone")]));
    assert!(out.groups.is_empty());
    assert_eq!(out.loose[0].id, "body1");
}

#[test]
fn an_element_cycle_counts_as_roots() {
    let kids = children_by_parent(&[el("a", "A", Some("b")), el("b", "B", Some("a")), el("c", "C", Some("a"))]);
    let roots: Vec<_> = kids[""].iter().map(|e| e.id.as_str()).collect();
    assert_eq!(roots, ["a", "b"]);
    assert_eq!(kids["a"][0].id, "c");
}

fn labels(bodies: &[(&str, &str)], user: &[(&str, &str)]) -> Vec<(String, String)> {
    let bodies: Vec<BodyRef> = bodies.iter().map(|(id, n)| BodyRef::new(id, n)).collect();
    let user: HashMap<&str, &str> = user.iter().copied().collect();
    let out = body_labels(&bodies, |id| user.get(id).map(|s| s.to_string()));
    let mut out: Vec<_> = out.into_iter().collect();
    out.sort();
    out
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut v: Vec<_> = v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    v.sort();
    v
}

#[test]
fn body_labels_number_repeats_in_order() {
    let got = labels(
        &[("body3", "Box"), ("body1", "Cylinder"), ("body8", "Box"), ("body2", "Box"), ("body5", "Cylinder")],
        &[],
    );
    let want = pairs(&[
        ("body3", "Box"),
        ("body1", "Cylinder"),
        ("body8", "Box 2"),
        ("body2", "Box 3"),
        ("body5", "Cylinder 2"),
    ]);
    assert_eq!(got, want);
}

#[test]
fn a_typed_name_wins_and_the_engines_twin_takes_the_number() {
    let got = labels(&[("body1", "Box"), ("body2", "Box"), ("body3", "Sphere")], &[("body2", "Lid"), ("body3", "Lid")]);
    assert_eq!(got, pairs(&[("body1", "Box"), ("body2", "Lid"), ("body3", "Lid 2")]));
    let got = labels(&[("body1", "Box"), ("body2", "Cylinder"), ("body3", "Box")], &[("body2", "Box")]);
    assert_eq!(got, pairs(&[("body1", "Box 2"), ("body2", "Box"), ("body3", "Box 3")]));
}

#[test]
fn body_labels_skip_a_taken_number_and_fall_back_to_the_id() {
    let got = labels(&[("body1", "Box"), ("body2", "Box"), ("body3", "Box")], &[("body3", "Box 2")]);
    assert_eq!(got, pairs(&[("body1", "Box"), ("body2", "Box 3"), ("body3", "Box 2")]));
    assert_eq!(labels(&[("body6", "")], &[]), pairs(&[("body6", "body6")]));
}

#[test]
fn filters_show_their_sections() {
    assert!(Filter::All.shows(Section::Sketches));
    assert!(Filter::Planes.shows(Section::Origin) && Filter::Planes.shows(Section::Planes));
    assert!(!Filter::Planes.shows(Section::Bodies));
    assert!(Filter::Bodies.shows(Section::Bodies) && !Filter::Bodies.shows(Section::Sketches));
    assert_eq!(FILTERS.map(Filter::label), ["All items", "Bodies", "Planes and axes", "Sketches"]);
}

#[test]
fn indents_step_by_twenty_and_cap() {
    assert_eq!(folder_indent(0), 4.);
    assert_eq!(row_indent(1), 44.);
    assert_eq!(folder_indent(9), folder_indent(6));
}

#[test]
fn a_body_two_features_build_is_listed_once_and_same_names_get_numbers() {
    let d = doc(json!({"bodyIds": {"box:0": "body1", "lid:0": "body2", "lip:0": "body2"}}));
    let inputs = |built: &[BodyRef]| {
        let rows = nodes(&Inputs {
            doc: &d,
            bodies: built,
            collapse: &Collapse::default(),
            filter: Filter::Bodies,
            errors: &HashSet::new(),
        });
        rows.iter().filter(|n| n.k.starts_with("b:")).map(|n| n.label.clone()).collect::<Vec<_>>()
    };
    assert_eq!(inputs(&[]), ["Body1", "Body2"]);
    assert_eq!(inputs(&[BodyRef::new("body1", "Box"), BodyRef::new("body2", "Box")]), ["Box", "Box 2"]);
}

fn sample() -> Map<String, Value> {
    doc(json!({
        "features": [
            {"id": "s1", "type": "sketch", "name": "Base"},
            {"id": "ex", "type": "extrude"},
            {"id": "s2", "type": "sketch"},
            {"id": "dp", "type": "datumPlane"},
            {"id": "ax", "type": "datumAxis"},
            {"id": "j1", "type": "joint", "moving": "body2", "to": {"body": "body1"}},
            {"id": "m1", "type": "mechanism"},
        ],
        "suppressed": ["s2"],
        "bodyIds": {"ex:0": "body1", "ex:1": "body2"},
        "bodyNames": {"body2": "Lid"},
        "bodyVisibility": {"body1": false},
        "sketchVisibility": {"s1": true, "s2": false},
        "elements": [{"id": "e1", "name": "Rig"}],
        "bodyElement": {"body2": "e1"},
    }))
}

fn keys(nodes: &[Node]) -> Vec<&str> {
    nodes.iter().map(|n| n.k.as_str()).collect()
}

#[test]
fn the_document_reads_as_folders_and_rows() {
    let d = sample();
    let built = [BodyRef::new("body1", "Box"), BodyRef::new("body2", "Box")];
    let errors = HashSet::from(["s1".to_string()]);
    let nodes = nodes(&Inputs {
        doc: &d,
        bodies: &built,
        collapse: &Collapse::default(),
        filter: Filter::All,
        errors: &errors,
    });
    assert_eq!(
        keys(&nodes),
        [
            "f:Origin",
            "o:XY",
            "o:XZ",
            "o:YZ",
            "f:Planes",
            "p:dp",
            "f:Datums",
            "d:ax",
            "f:Bodies",
            "e:e1",
            "b:body2",
            "b:body1",
            "f:Joints",
            "j:j1",
            "f:Mechanisms",
            "m:m1",
            "f:Sketches",
            "s:s1",
            "s:s2",
        ]
    );
    let by = |k: &str| nodes.iter().find(|n| n.k == k).unwrap();
    assert_eq!(by("p:dp").label, "Plane1");
    assert_eq!(by("d:ax").label, "Axis1");
    assert_eq!(by("b:body2").label, "Lid");
    assert_eq!(by("b:body2").depth, 2);
    assert_eq!(by("b:body1").eye.as_ref().unwrap().visible, false);
    assert_eq!(by("j:j1").label, "Lid → Box");
    assert_eq!(by("m:m1").label, "Mechanism 1");
    assert_eq!(by("s:s2").label, "Sketch2");
    assert!(by("s:s1").error && by("s:s1").eye.as_ref().unwrap().visible);
    assert!(by("s:s2").suppressed && !by("s:s2").eye.as_ref().unwrap().visible);
    assert!(matches!(by("f:Bodies").kind, Kind::Folder { count: 2, .. }));
    let head = by("e:e1");
    assert_eq!(head.eye.as_ref().unwrap().key, "g:e:e1");
    assert_eq!(head.eye.as_ref().unwrap().ids, ["body2"]);
    assert_eq!(head.rename, Some(Rename::Element("e1".into())));
}

#[test]
fn a_folded_folder_and_a_filter_leave_rows_out() {
    let d = sample();
    let mut collapse = Collapse::default();
    collapse.toggle("f:Sketches");
    let errors = HashSet::new();
    let nodes = nodes(&Inputs { doc: &d, bodies: &[], collapse: &collapse, filter: Filter::Sketches, errors: &errors });
    assert_eq!(keys(&nodes), ["f:Sketches"]);
    assert!(matches!(nodes[0].kind, Kind::Folder { count: 2, collapsed: true, .. }));
}

#[test]
fn empty_folders_say_so_and_bodies_fall_back_to_the_documents_ids() {
    let empty = doc(json!({"features": []}));
    let errors = HashSet::new();
    let c = Collapse::default();
    let nodes = nodes(&Inputs { doc: &empty, bodies: &[], collapse: &c, filter: Filter::All, errors: &errors });
    let notes: Vec<_> = nodes.iter().filter(|n| n.kind == Kind::Empty).map(|n| n.label.as_str()).collect();
    assert_eq!(notes, ["No bodies yet", "No sketches yet"]);
    let d = sample();
    let list = body_list(&d, &[]);
    assert_eq!(
        list.iter().map(|b| (b.id.as_str(), b.name.as_str())).collect::<Vec<_>>(),
        [("body1", "Body1"), ("body2", "Body2")]
    );
}

#[test]
fn assembly_nodes_start_folded_and_a_lone_part_reads_as_its_body() {
    let d = doc(json!({"features": [{"id": "f1", "type": "import", "nodes": [
        {"name": "Robot", "parent": null}, {"name": "Arm", "parent": 0}, {"name": "Base", "parent": 0}]}]}));
    let built = [body("body1", "Arm", Some("f1/1")), body("body2", "Base", Some("f1/2"))];
    let errors = HashSet::new();
    let mut collapse = Collapse::default();
    let list =
        |c: &Collapse| nodes(&Inputs { doc: &d, bodies: &built, collapse: c, filter: Filter::Bodies, errors: &errors });
    assert_eq!(keys(&list(&collapse)), ["f:Bodies", "n:f1/0"]);
    collapse.toggle("n:f1/0");
    assert_eq!(keys(&list(&collapse)), ["f:Bodies", "n:f1/0", "b:body1", "b:body2"]);
}

#[test]
fn every_glyph_is_in_the_icon_pack() {
    use gpui::AssetSource as _;
    let missing: Vec<_> = GLYPHS
        .iter()
        .chain(&["caretDown", "caretRight", "visible", "hidden", "more", "check"])
        .filter(|g| crate::assets::Assets.load(&crate::ui::icon_path(g)).ok().flatten().is_none())
        .collect();
    assert!(missing.is_empty(), "missing icons: {missing:?}");
}

#[test]
fn a_sketch_shows_until_a_feature_builds_from_it_as_fc1() {
    let d = json!({
        "features": [
            {"id": "s1", "type": "sketch"}, {"id": "s2", "type": "sketch"}, {"id": "s3", "type": "sketch"},
            {"id": "s4", "type": "sketch"}, {"id": "s5", "type": "sketch"},
            {"id": "x1", "type": "extrude", "sketch": "s2"},
            {"id": "w1", "type": "sweep", "profile": "s3", "path": "s5"},
            {"id": "l1", "type": "loft", "profiles": [{"sketch": "s4"}]},
            {"id": "i1", "type": "imprint", "sketch": "s1"},
        ],
        "sketchVisibility": {"s2": true, "s1": false},
    })
    .as_object()
    .unwrap()
    .clone();
    let seen: Vec<bool> = ["s1", "s2", "s3", "s4", "s5"].iter().map(|id| sketch_visible(&d, id)).collect();
    assert_eq!(seen, [false, true, false, false, false]);
    assert!(!sketch_consumed(&d, "s1"), "an imprint keeps its sketch shown");
    let mut fresh = d.clone();
    fresh.remove("sketchVisibility");
    assert!(sketch_visible(&fresh, "s1"));
    assert!(!sketch_visible(&fresh, "s2"));
}

fn all_rows(d: &Map<String, Value>) -> Vec<Node> {
    let built = [BodyRef::new("body1", "Box"), BodyRef::new("body2", "Box")];
    let errors = HashSet::new();
    nodes(&Inputs { doc: d, bodies: &built, collapse: &Collapse::default(), filter: Filter::All, errors: &errors })
}

#[test]
fn a_double_click_opens_a_sketch_and_renames_a_body_as_fc1() {
    let rows = all_rows(&sample());
    let on = |k: &str| double_click(rows.iter().find(|n| n.k == k).unwrap());
    assert_eq!(on("s:s1"), DoubleClick::Open("s1".into()));
    assert_eq!(on("j:j1"), DoubleClick::Open("j1".into()));
    assert_eq!(on("b:body1"), DoubleClick::Rename);
    assert_eq!(on("e:e1"), DoubleClick::Rename);
    assert_eq!(on("o:XY"), DoubleClick::Nothing);
    assert_eq!(on("f:Sketches"), DoubleClick::Nothing);
}

#[test]
fn f2_renames_the_one_selected_row() {
    let rows = all_rows(&sample());
    let sel = |keys: &[&str]| Selection { keys: keys.iter().map(|k| k.to_string()).collect(), anchor: None };
    assert_eq!(f2_rename(&sel(&["s:s1"]), &rows).map(|n| n.rename.clone()), Some(Some(Rename::Feature("s1".into()))));
    assert_eq!(f2_rename(&sel(&["b:body1"]), &rows).map(|n| n.k.as_str()), Some("b:body1"));
    assert!(f2_rename(&sel(&["s:s1", "s:s2"]), &rows).is_none(), "two rows picked, nothing to rename");
    assert!(f2_rename(&sel(&["o:XY"]), &rows).is_none(), "an origin plane has no name to change");
    assert!(f2_rename(&sel(&[]), &rows).is_none());
}

fn head(k: &str, label: &str, icon: &'static str, count: usize, collapsed: bool) -> Node {
    Node { kind: Kind::Folder { count, collapsed, members: Vec::new() }, ..Node::row(k.into(), 0, label.into(), icon) }
}

fn eyed(k: &str, label: &str, icon: &'static str, category: Category, visible: bool) -> Node {
    let mut row = Node::row(k.into(), 1, label.into(), icon);
    row.eye = Some(eye(category, row.id(), visible));
    row
}

fn feature(k: &str, label: &str, icon: &'static str, category: Category, visible: bool) -> Node {
    let row = eyed(k, label, icon, category, visible);
    Node { rename: Some(Rename::Feature(row.id().into())), ..row }
}

#[test]
fn a_folded_folder_never_builds_its_rows_and_an_open_one_builds_them_once() {
    let calls = std::cell::Cell::new(0);
    let three = || {
        calls.set(calls.get() + 1);
        ["s:a", "s:b", "s:c"].map(|k| Node::row(k.into(), 1, k.into(), "sketch")).to_vec()
    };
    let mut folded = Collapse::default();
    folded.toggle("f:Sketches");
    let mut out = Vec::new();
    folder(&mut out, &folded, ("Sketches", "Sketches", "sketch"), 3, "None yet", three);
    assert_eq!(out, [head("f:Sketches", "Sketches", "sketch", 3, true)]);
    assert_eq!(calls.get(), 0);

    let mut out = Vec::new();
    folder(&mut out, &Collapse::default(), ("Sketches", "Sketches", "sketch"), 3, "None yet", three);
    let mut want = vec![head("f:Sketches", "Sketches", "sketch", 3, false)];
    want.extend(["s:a", "s:b", "s:c"].map(|k| Node::row(k.into(), 1, k.into(), "sketch")));
    assert_eq!(out, want);
    assert_eq!(calls.get(), 1);
}

#[test]
fn an_open_folder_with_no_rows_shows_its_empty_text_only_when_it_has_one() {
    let mut out = Vec::new();
    folder(&mut out, &Collapse::default(), ("Lights", "Lights", "light"), 0, "None yet", Vec::new);
    let empty = Node { kind: Kind::Empty, ..Node::row("f:Lights:empty".into(), 1, "None yet".into(), "") };
    assert_eq!(out, [head("f:Lights", "Lights", "light", 0, false), empty]);

    let mut out = Vec::new();
    folder(&mut out, &Collapse::default(), ("Lights", "Lights", "light"), 0, "", Vec::new);
    assert_eq!(out, [head("f:Lights", "Lights", "light", 0, false)]);
}

#[test]
fn folding_sketches_keeps_every_other_row_and_the_head_counts() {
    let d = doc(json!({
        "features": [
            {"id": "s1", "type": "sketch", "name": "Profile"},
            {"id": "dp", "type": "datumPlane"},
            {"id": "s2", "type": "sketch"},
            {"id": "pt", "type": "datumPoint"},
            {"id": "ax", "type": "datumAxis"},
            {"id": "cu", "type": "curve", "points": []},
            {"id": "s3", "type": "sketch"},
        ],
        "sketchVisibility": {"s2": false},
        "planeVisibility": {"pt": false},
        "renderLights": [{"id": "lamp3", "name": "Key", "kind": "spot"}, {"id": "lamp7", "name": "Fill", "visible": false}],
    }));
    let errors = HashSet::new();
    let list =
        |c: &Collapse| nodes(&Inputs { doc: &d, bodies: &[], collapse: c, filter: Filter::All, errors: &errors });
    let origin = ["XY", "XZ", "YZ"].map(|p| {
        let row = eyed(&format!("o:{p}"), &tr!("items.origin.plane", plane = p), "plane", Category::Planes, false);
        Node { dim: true, ..row }
    });
    let sketches = [
        feature("s:s1", "Profile", "sketch", Category::Sketches, true),
        feature("s:s2", "Sketch2", "sketch", Category::Sketches, false),
        feature("s:s3", "Sketch3", "sketch", Category::Sketches, true),
    ];
    let before = |sketch_head: Node| {
        let mut v = vec![head("f:Origin", &t("items.folder.origin"), "origin", 3, false)];
        v.extend(origin.clone());
        v.push(head("f:Planes", &t("items.folder.planes"), "plane", 1, false));
        v.push(feature("p:dp", "Plane1", "plane", Category::Planes, true));
        v.push(head("f:Datums", &t("items.folder.datums"), "datumPoint", 3, false));
        v.push(feature("d:pt", "Point1", "datumPoint", Category::Datums, false));
        v.push(feature("d:ax", "Axis2", "datumAxis", Category::Datums, true));
        v.push(feature("d:cu", "Curve3", "curve", Category::Datums, true));
        v.push(head("f:Bodies", &t("items.folder.bodies"), "body", 0, false));
        v.push(Node { kind: Kind::Empty, ..Node::row("f:Bodies:empty".into(), 1, t("items.empty.bodies"), "") });
        v.push(sketch_head);
        v
    };
    let lights = [
        eyed("l:lamp3", "Key", "light", Category::Lights, true),
        Node { dim: true, ..eyed("l:lamp7", "Fill", "light", Category::Lights, false) },
    ];
    let light_head = head("f:Lights", &t("items.folder.lights"), "light", 2, false);

    let mut open = before(head("f:Sketches", &t("items.folder.sketches"), "sketch", 3, false));
    open.extend(sketches);
    open.push(light_head.clone());
    open.extend(lights.clone());
    assert_eq!(list(&Collapse::default()), open);
    let steps: Vec<_> = features(&d).filter_map(Value::as_object).collect();
    let listed: Vec<_> = steps.iter().map(|f| listed_name(f, &steps)).collect();
    assert_eq!(
        listed,
        ["Profile", "Plane1", "Sketch2", "Point1", "Axis2", "Curve3", "Sketch3"],
        "a panel's list says the same"
    );

    let mut folded = Collapse::default();
    folded.toggle("f:Sketches");
    let mut want = before(head("f:Sketches", &t("items.folder.sketches"), "sketch", 3, true));
    want.push(light_head);
    want.extend(lights);
    assert_eq!(list(&folded), want);
}

#[test]
fn folded_bodies_list_an_assembly_as_its_head_alone() {
    let d = doc(json!({"features": [{"id": "f1", "type": "import", "nodes": [
        {"name": "Robot", "parent": null}, {"name": "Arm", "parent": 0}, {"name": "Base", "parent": 0}]}],
        "bodyVisibility": {"body4": false}}));
    let built = [body("body4", "Arm", Some("f1/1")), body("body9", "Base", Some("f1/2"))];
    let errors = HashSet::new();
    let list =
        |c: &Collapse| nodes(&Inputs { doc: &d, bodies: &built, collapse: c, filter: Filter::Bodies, errors: &errors });
    let mut folded = Collapse::default();
    folded.toggle("f:Bodies");
    assert_eq!(list(&folded), [head("f:Bodies", &t("items.folder.bodies"), "body", 2, true)]);

    let ids = vec!["body4".to_string(), "body9".to_string()];
    let robot = Node {
        kind: Kind::Folder { count: 2, collapsed: true, members: ids.clone() },
        eye: Some(Eye { category: Category::Bodies, key: "g:n:f1/0".into(), ids, visible: true }),
        ..Node::row("n:f1/0".into(), 1, "Robot".into(), "assembly")
    };
    assert_eq!(list(&Collapse::default()), [head("f:Bodies", &t("items.folder.bodies"), "body", 2, false), robot]);
}

#[test]
fn joints_name_their_bodies_while_bodies_is_folded() {
    let d = sample();
    let built = [BodyRef::new("body1", "Box"), BodyRef::new("body2", "Box")];
    let errors = HashSet::new();
    let mut folded = Collapse::default();
    folded.toggle("f:Bodies");
    let list = nodes(&Inputs { doc: &d, bodies: &built, collapse: &folded, filter: Filter::Bodies, errors: &errors });
    let row = |k: &str, label: &str, icon| Node {
        rename: Some(Rename::Feature(k[2..].into())),
        ..Node::row(k.into(), 1, label.into(), icon)
    };
    assert_eq!(
        list,
        [
            head("f:Bodies", &t("items.folder.bodies"), "body", 2, true),
            head("f:Joints", &t("items.folder.joints"), "assembly", 1, false),
            row("j:j1", "Lid → Box", "assembly"),
            head("f:Mechanisms", &t("items.folder.mechanisms"), "mechanism", 1, false),
            row("m:m1", "Mechanism 1", "mechanism"),
        ]
    );
}
