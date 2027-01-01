use std::path::{Path, PathBuf};

use serde_json::{json, Map};

use super::super::features::FeatureKind;
use super::super::texture;
use super::super::ui_tree::{self, Strings};
use super::{build, type_ok};
use crate::i18n::t;
use crate::inspector::{Kind, Rule, TargetKind};
use crate::selection::{Pick, Selection};

fn texture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.Texture")
}

fn texture_form() -> FeatureKind {
    let dir = texture_dir();
    let json = std::fs::read_to_string(dir.join("ui/texture.json")).unwrap();
    {
        let (tree, meta) = super::parse(&json).unwrap();
        build("texture", tree, meta, Strings::read(&dir, "en"))
    }
    .unwrap()
}

fn face(body: &str, x: f32) -> Pick {
    Pick::Face { body: body.into(), face: 0, point: [x, 0., 0.], normal: [0., 0., 1.] }
}

#[test]
fn the_texture_form_has_the_native_rows_in_order() {
    let (form, native) = (texture_form(), &texture::KIND);
    assert_eq!(t(form.name), t(native.name));
    assert_eq!(form.glyph, native.glyph);
    let nums = |k: &FeatureKind| k.nums.iter().map(|(f, l, kind)| (f.to_string(), t(l), *kind)).collect::<Vec<_>>();
    assert_eq!(nums(&form), nums(native));
    let choices = |k: &FeatureKind| {
        k.choices
            .iter()
            .map(|c| (c.field, t(c.label), c.fallback, c.options.iter().map(|(v, l)| (*v, t(l))).collect::<Vec<_>>()))
            .collect::<Vec<_>>()
    };
    assert_eq!(choices(&form), choices(native));
    let toggles = |k: &FeatureKind| k.toggles.iter().map(|x| (x.field, t(x.label), x.fallback)).collect::<Vec<_>>();
    assert_eq!(toggles(&form), toggles(native));
    let files = |k: &FeatureKind| {
        k.files.iter().map(|x| (x.field, t(x.label), t(x.filter.0), x.filter.1.to_vec())).collect::<Vec<_>>()
    };
    assert_eq!(files(&form), files(native));
    let targets = |k: &FeatureKind| {
        k.targets.iter().map(|x| (x.field, t(x.label), x.kind, x.region, x.when_empty.map(t))).collect::<Vec<_>>()
    };
    assert_eq!(targets(&form), targets(native));
}

#[test]
fn the_texture_form_shows_names_and_checks_what_the_native_one_does() {
    let (form, native) = (texture_form(), &texture::KIND);
    let fields: Vec<&str> = native
        .nums
        .iter()
        .map(|n| n.0)
        .chain(native.choices.iter().map(|c| c.field))
        .chain(["invert", "imagePath", "faces", "body"])
        .collect();
    let mut kinds: Vec<Option<&str>> = native.choices[0].options.iter().map(|o| Some(o.0)).collect();
    kinds.push(None);
    for kind in kinds {
        for profile in [Some("facet"), Some("round"), None] {
            for projection in [Some("triplanar"), Some("box"), Some("auto"), None] {
                let mut v = Map::new();
                for (k, x) in [("kind", kind), ("profile", profile), ("projection", projection)] {
                    if let Some(x) = x {
                        v.insert(k.into(), json!(x));
                    }
                }
                for f in &fields {
                    assert_eq!(form.applies(f, &v), native.applies(f, &v), "{f} with {v:?}");
                    assert_eq!(form.label(f, &v).map(t), native.label(f, &v).map(t), "{f} with {v:?}");
                }
            }
        }
    }
    for (f, ..) in native.nums {
        assert_eq!(form.rule(f), native.rule(f), "{f}");
        if *f != "seed" {
            assert_eq!(form.absent(f), native.absent(f), "{f}");
        }
    }
    assert_eq!(form.rule("kind"), native.rule("kind"));
}

#[test]
fn the_texture_form_keeps_faces_on_one_body_as_the_native_one() {
    let (form, native) = (texture_form(), &texture::KIND);
    let face = |b: &str| json!({"body": b, "face": 1});
    for k in [&form, native] {
        let mut f = Map::new();
        assert_eq!(k.short(&f), native.short(&f));
        k.placed(&mut f, "faces", &face("b1")).unwrap();
        assert_eq!(f["body"], "b1", "a face names its body");
        f.insert("faces".into(), json!([face("b1")]));
        assert_eq!(k.short(&f), None);
        let refused = k.placed(&mut f, "faces", &face("b2")).unwrap_err();
        assert_eq!(t(refused), t(native.placed(&mut f.clone(), "faces", &face("b2")).unwrap_err()));
        k.placed(&mut f, "body", &json!("b1")).unwrap();
        assert!(f.contains_key("faces"), "the same body keeps the faces");
        k.placed(&mut f, "body", &json!("b2")).unwrap();
        assert!(!f.contains_key("faces"), "another body lets go of them");
    }
}

#[test]
fn the_texture_form_starts_as_the_native_tool() {
    let form = texture_form();
    let form = form.form.unwrap();
    let doc = Map::new();
    let sels = [
        Selection::default(),
        Selection { picks: vec![Pick::Body { body: "b3".into() }] },
        Selection { picks: vec![face("b4", 1.), face("b3", 2.), face("b4", 3.)] },
    ];
    for sel in sels {
        let (ours, native) = (form.start(&sel), texture::start(&doc, &sel).unwrap());
        assert_eq!(ours.need, native.need, "{sel:?}");
        for (k, v) in native.feature.as_object().unwrap() {
            assert_eq!(ours.feature[k].as_f64().map_or(ours.feature[k].clone(), |x| json!(x)), {
                v.as_f64().map_or(v.clone(), |x| json!(x))
            });
        }
        let ours = ours.feature.as_object().unwrap();
        for k in ["faces", "body"] {
            assert_eq!(ours.get(k), native.feature.get(k), "{k} for {sel:?}");
        }
    }
}

#[test]
fn a_form_is_refused_when_it_names_a_field_twice_or_lacks_a_name() {
    let strings = Strings::default();
    let twice = r#"{"type":"column","id":"r","label":"X","children":[
        {"type":"toggle","id":"a","field":"f","label":"A"},{"type":"toggle","id":"b","field":"f","label":"B"}]}"#;
    assert!(build("thing", ui_tree::parse(twice).unwrap(), Default::default(), strings.clone()).is_err());
    let nameless = r#"{"type":"column","id":"r","children":[{"type":"toggle","id":"a","field":"f","label":"A"}]}"#;
    assert!(build("thing", ui_tree::parse(nameless).unwrap(), Default::default(), strings.clone()).is_err());
    let fine =
        r#"{"type":"column","id":"r","label":"X","children":[{"type":"toggle","id":"a","field":"f","label":"A"}]}"#;
    assert!(build("thing", ui_tree::parse(fine).unwrap(), Default::default(), strings).is_ok());
}

#[test]
fn a_feature_type_names_a_plain_file() {
    assert!(type_ok("texture") && type_ok("print-teardrop") && type_ok("node_body"));
    assert!(!type_ok("") && !type_ok("../texture") && !type_ok("a/b") && !type_ok("a.b"));
    assert!(!type_ok(&"x".repeat(65)));
}

#[test]
fn a_form_reads_its_icon_its_add_at_once_and_the_fields_the_view_gives() {
    let json = r#"{"type": "column", "id": "n", "label": "n", "form": {"glyph": "toolbox/teardrop", "addAtOnce": true,
        "fromView": {"up": "buildDirection"}}, "children": [{"type": "choice", "id": "c1", "label": "x", "field": "up",
        "options": [{"value": "+Z", "label": "+Z"}, {"value": "-Z", "label": "-Z"}], "default": "+Z"}]}"#;
    let (tree, meta) = super::parse(json).unwrap();
    assert_eq!(meta.glyph.as_deref(), Some("toolbox/teardrop"));
    assert!(meta.at_once);
    assert_eq!(meta.from_view, [("up".to_owned(), super::View::BuildDirection)]);
    let k = build("thing", tree, meta, Strings::default()).unwrap();
    assert_eq!(k.glyph, "toolbox/teardrop");
    super::set_build_direction("-X");
    assert_eq!(k.form.unwrap().start(&Selection::default()).feature["up"], "-X");
    super::set_build_direction("+Z");
    let (_, plain) = super::parse(r#"{"type": "column", "id": "n", "label": "n"}"#).unwrap();
    assert_eq!(plain, super::Meta::default());
}

#[test]
fn a_form_refuses_settings_it_does_not_know() {
    let with = |form: &str| format!(r#"{{"type": "column", "id": "n", "label": "n", "form": {form}}}"#);
    for bad in [
        r#"{"glyph": "../etc"}"#,
        r#"{"glyph": "a/b/c"}"#,
        r#"{"glyph": ""}"#,
        r#"{"addAtOnce": 1}"#,
        r#"{"fromView": {"up": "camera"}}"#,
        r#"{"other": true}"#,
        r#"[]"#,
    ] {
        assert!(super::parse(&with(bad)).is_err(), "{bad}");
    }
    let num = r#"{"type": "column", "id": "n", "label": "n", "form": {"fromView": {"d": "buildDirection"}},
        "children": [{"type": "number", "id": "c2", "label": "x", "field": "d"}]}"#;
    let (tree, meta) = super::parse(num).unwrap();
    assert!(build("thing", tree, meta, Strings::default()).is_err(), "only a choice takes the build direction");
    let both = r#"{"type": "column", "id": "n", "label": "n", "children": [{"type": "target", "id": "c3", "label": "x", "field": "f", "pick": "faces"},
        {"type": "target", "id": "c4", "label": "x", "field": "b", "pick": "bodies", "max": 8}]}"#;
    let (tree, meta) = super::parse(both).unwrap();
    assert!(build("thing", tree, meta, Strings::default()).is_err(), "many bodies beside faces is refused");
}

#[test]
fn an_optional_target_never_leaves_the_form_short_and_a_hint_names_what_to_pick() {
    let json = r#"{"type": "column", "id": "n", "label": "n", "children": [
        {"type": "target", "id": "c5", "label": "x", "field": "faces", "pick": "faces", "hint": "pick the hole"}]}"#;
    let (tree, meta) = super::parse(json).unwrap();
    let k = build("thing", tree, meta, Strings::default()).unwrap();
    assert_eq!(k.short(&Map::new()).as_deref(), Some("pick the hole"));
    let picked = json!({"faces": [{"kind": "face"}]});
    assert_eq!(k.short(picked.as_object().unwrap()), None);
    let json = r#"{"type": "column", "id": "n", "label": "n", "children": [
        {"type": "target", "id": "c6", "label": "x", "field": "bodies", "pick": "bodies", "min": 0, "max": 64}]}"#;
    let (tree, meta) = super::parse(json).unwrap();
    let k = build("thing", tree, meta, Strings::default()).unwrap();
    assert_eq!(k.short(&Map::new()), None);
    let s = k.form.unwrap().start(&Selection { picks: vec![face("b1", 1.), Pick::Body { body: "b2".into() }] });
    assert_eq!(s.feature["bodies"], json!(["b1", "b2"]));
    assert!(s.need.is_empty());
    assert!(k.form.unwrap().start(&Selection::default()).need.is_empty(), "none picked is the active body");
    assert!(k.form.unwrap().needs_body(), "optional bodies still need one to act on");
}

#[test]
fn a_form_that_stands_alone_starts_with_nothing_picked_and_takes_one_picked_face() {
    let form = |form: &str, max: u32| {
        let json = format!(
            r#"{{"type": "column", "id": "n", "label": "n", "form": {form}, "children": [
            {{"type": "target", "id": "c7", "label": "x", "field": "face", "pick": "faces", "min": 0, "max": {max}}}]}}"#
        );
        let (tree, meta) = super::parse(&json)?;
        build("thing", tree, meta, Strings::default())
    };
    let picks = vec![face("b1", 1.5), face("b1", 4.)];
    let sel = Selection { picks: picks.clone() };
    let one = form(r#"{"standsAlone": true}"#, 1).unwrap().form.unwrap();
    assert!(!one.needs_body());
    let s = one.start(&Selection::default());
    assert!(s.need.is_empty() && s.feature.get("face").is_none(), "{s:?}");
    let s = one.start(&sel);
    assert!(s.need.is_empty());
    assert_eq!(s.feature["face"], picks[0].selector().unwrap());
    let many = form(r#"{"standsAlone": true}"#, 8).unwrap().form.unwrap().start(&sel);
    assert_eq!(many.feature["face"], json!([picks[0].selector().unwrap(), picks[1].selector().unwrap()]));
    let plain = form("{}", 1).unwrap().form.unwrap();
    assert!(plain.needs_body());
    assert_eq!(plain.start(&Selection::default()).need.len(), 1, "without the key it asks for its face");
    let json = r#"{"type": "column", "id": "n", "label": "n", "form": {"standsAlone": true}, "children": [
        {"type": "target", "id": "c8", "label": "x", "field": "face", "pick": "faces"}]}"#;
    let (tree, meta) = super::parse(json).unwrap();
    assert!(build("thing", tree, meta, Strings::default()).is_err(), "it needs a face to build");
}

fn organic_form() -> FeatureKind {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.Organic");
    let json = std::fs::read_to_string(dir.join("ui/organic.json")).unwrap();
    let (tree, meta) = super::parse(&json).unwrap();
    build("organic", tree, meta, Strings::read(&dir, "en")).unwrap()
}

#[test]
fn the_organic_form_repeats_nine_rows_for_every_node_with_the_geometrys_rules() {
    let form = organic_form();
    assert_eq!(t(form.name), "Node body");
    assert_eq!(form.glyph, "organic/nodeBody");
    assert_eq!(form.nums.iter().map(|(f, _, kind)| (*f, *kind)).collect::<Vec<_>>(), [("blend", Kind::Length)]);
    let c = &form.choices[0];
    assert_eq!((c.field, c.fallback), ("operation", "new"));
    assert_eq!(c.options.iter().map(|(v, _)| *v).collect::<Vec<_>>(), ["new", "join", "cut", "intersect"]);
    assert_eq!(form.targets.iter().map(|x| (x.field, x.kind)).collect::<Vec<_>>(), [("targets", TargetKind::Body)]);
    let f = json!({"nodes": [
        {"id": "n1", "x": 0, "sx": 5}, {"id": "n7", "sx": 2}, {"x": 3}, {"id": "a.b"}, {"id": "n2"},
    ]});
    let f = f.as_object().unwrap();
    let rows = form.more(f);
    assert_eq!(rows.len(), 27);
    assert_eq!((rows[0].0.as_str(), rows[0].1.as_str(), rows[0].2), ("nodes.n1.x", "Node 1 X", Kind::Length));
    assert_eq!((rows[12].0.as_str(), rows[12].1.as_str()), ("nodes.n7.sx", "Node 2 Radius X"));
    assert_eq!(
        (rows[26].0.as_str(), rows[26].1.as_str()),
        ("nodes.n2.rz", "Node 5 Turn Z"),
        "the place counts every item"
    );
    assert!(rows.iter().all(|r| !r.0.starts_with("nodes.a.b")));
    assert!(form.more(&Map::new()).is_empty());
    assert_eq!(form.rule("blend"), Rule { at_least: Some(0.), ..Rule::default() });
    assert_eq!(form.absent("blend"), Some(0.));
    for leaf in ["sx", "sy", "sz"] {
        assert_eq!(form.rule(&format!("nodes.n7.{leaf}")), Rule { positive: true, ..Rule::default() }, "{leaf}");
    }
    for field in ["nodes.n1.x", "nodes.n2.rz"] {
        assert_eq!(form.rule(field), Rule::default(), "{field}");
        assert!(form.applies(field, f), "{field}");
    }
}

#[test]
fn a_form_reopens_its_steps_and_waits_while_its_list_is_empty() {
    let k = organic_form();
    let form = k.form.unwrap();
    assert!(form.reopens);
    assert!(!form.needs_body(), "a node body starts on an empty document");
    for (f, waits) in [
        (json!({"type": "organic", "nodes": []}), true),
        (json!({"type": "organic"}), true),
        (json!({"type": "organic", "nodes": [{"id": "n1", "x": 0, "y": 0, "z": 0, "sx": 5}]}), false),
        (json!({"type": "extrude", "nodes": []}), false),
    ] {
        let f = f.as_object().unwrap();
        assert_eq!(form.waiting(f), waits, "{f:?}");
    }
    let plain = r#"{"type": "column", "id": "n", "label": "n"}"#;
    let (tree, meta) = super::parse(plain).unwrap();
    let k = build("thing", tree, meta, Strings::default()).unwrap();
    assert!(!k.form.unwrap().reopens);
    assert!(!k.form.unwrap().waiting(json!({"type": "thing"}).as_object().unwrap()), "no waitsFor never waits");
}

#[test]
fn a_target_that_needs_two_picks_holds_ok_back_until_it_has_them() {
    let json = r#"{"type": "column", "id": "n", "label": "n", "children": [
        {"type": "target", "id": "c1", "label": "x", "field": "faces", "pick": "faces", "min": 2, "hint": "pick two"}]}"#;
    let (tree, meta) = super::parse(json).unwrap();
    let k = build("thing", tree, meta, Strings::default()).unwrap();
    for (faces, short) in [
        (json!(null), true),
        (json!([]), true),
        (json!({"kind": "face"}), true),
        (json!([{"kind": "face"}]), true),
        (json!([{"kind": "face"}, {"kind": "face"}]), false),
    ] {
        let f = json!({"type": "thing", "faces": faces});
        let f = f.as_object().unwrap();
        assert_eq!(k.short(f).as_deref(), short.then_some("pick two"), "{f:?}");
        assert_eq!(k.form.unwrap().waiting(f), short, "{f:?}");
    }
}

#[test]
fn a_form_refuses_a_wait_on_a_field_that_is_not_a_repeated_list() {
    for bad in [r#"{"reopens": "yes"}"#, r#"{"waitsFor": 3}"#, r#"{"waitsFor": ""}"#] {
        let json = format!(r#"{{"type": "column", "id": "n", "label": "n", "form": {bad}}}"#);
        assert!(super::parse(&json).is_err(), "{bad}");
    }
    let json = r#"{"type": "column", "id": "n", "label": "n", "form": {"waitsFor": "d"},
        "children": [{"type": "number", "id": "c2", "label": "x", "field": "d"}]}"#;
    let (tree, meta) = super::parse(json).unwrap();
    assert!(build("thing", tree, meta, Strings::default()).is_err(), "a number is not a list");
}

#[test]
fn the_organic_form_refuses_ok_with_no_node_or_a_flat_one() {
    let k = organic_form();
    let short = |f: serde_json::Value| k.short(f.as_object().unwrap());
    assert_eq!(short(json!({"type": "organic", "nodes": []})).as_deref(), Some("Add at least one node"));
    let n = |sx: serde_json::Value| json!({"type": "organic", "nodes": [{"id": "n1", "x": 0, "y": 0, "z": 0, "sx": sx, "sy": 2, "sz": 2}]});
    let flat = short(n(json!(0))).expect("a radius of 0 is refused");
    assert!(flat.contains("Node 1 Radius X"), "{flat}");
    assert!(short(n(json!(-1))).is_some());
    assert_eq!(short(n(json!(3))), None);
    assert_eq!(short(n(json!("r * 2"))), None, "a bound radius is the engine's to judge");
    let bad = r#"{"type": "column", "id": "n", "label": "n", "form": {"waitsForHint": 3}}"#;
    assert!(super::parse(bad).is_err());
}
