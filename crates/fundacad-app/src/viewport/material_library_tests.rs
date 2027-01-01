use std::collections::HashSet;

use serde_json::{json, Value};

use super::super::material::{self, finish_of, id_of, library, name_of, own_finish, Doc, Field};
use super::super::material_groups::{group_of, SHIPPED};
use super::super::material_library::{built_in, retired, shipped, RETIRED_LENS, SET, SET_KEY};
use super::super::shader_graph::{Graph, GRAPH_KEY};
use super::super::shader_program::{
    blend::Whole, coords, drawn, grain, patterns, script, tools, vectors, weave, CODES,
};
use super::{ASSIGN_KEY, LIBRARY_KEY};

fn doc(list: Vec<Value>) -> Doc {
    let mut d = json!({"version": 10, "parameters": {}, "features": []}).as_object().unwrap().clone();
    if !list.is_empty() {
        d.insert(LIBRARY_KEY.into(), Value::Array(list));
    }
    d
}

fn ids(list: &[Value]) -> Vec<&str> {
    list.iter().filter_map(id_of).collect()
}

/// Set 1 as documents saved before the node graphs hold it.
fn plain_first_set() -> Vec<Value> {
    let mut set = retired()[..22].to_vec();
    for m in &mut set {
        m.as_object_mut().unwrap().remove(GRAPH_KEY);
    }
    set
}

#[test]
fn the_shipped_materials_have_their_own_ids_and_names_and_a_known_group() {
    let set = shipped();
    let own: HashSet<&str> = ids(set).into_iter().collect();
    let names: HashSet<&str> = set.iter().map(name_of).collect();
    assert_eq!((own.len(), names.len()), (set.len(), set.len()));
    assert!(ids(retired()).iter().all(|id| !own.contains(id)), "an old id keeps its old look");
    let groups: HashSet<&str> = set.iter().map(|m| group_of(m).unwrap()).collect();
    assert_eq!(groups, SHIPPED.into_iter().collect());
    let order: Vec<usize> = set.iter().map(|m| SHIPPED.iter().position(|g| Some(*g) == group_of(m)).unwrap()).collect();
    assert!(order.is_sorted(), "each group stands together");
}

#[test]
fn the_shipped_materials_are_in_their_normal_form() {
    for m in shipped() {
        let id = id_of(m).unwrap();
        for field in Field::ALL {
            if let Some(v) = m.get(field.key()).and_then(Value::as_f64) {
                assert_ne!(v as f32, field.default(), "{id} keeps a default {}", field.key());
                let (lo, hi) = field.range();
                assert!((lo..=hi).contains(&(v as f32)), "{id} {} is {v}", field.key());
            }
        }
        assert!(finish_of(m).is_some_and(|f| f.casts_light), "{id}");
    }
}

#[test]
fn every_graph_of_a_built_in_material_is_drawn_whole() {
    let wgsl = fundacad_tracer::GRAPH_WGSL;
    let mut with_graph = 0;
    for (set, m) in [shipped(), retired()].into_iter().flat_map(|s| s.iter().map(move |m| (s, m))) {
        let Some(raw) = m.get(GRAPH_KEY) else { continue };
        let id = id_of(m).unwrap();
        with_graph += 1;
        let g = Graph::of_json(raw).expect(id);
        let whole = Whole::new(id, &g, &own_finish(m).unwrap(), set);
        let program = match whole.draw() {
            Some((_, r)) => {
                assert!(r.too_big.is_empty() && r.undrawn.is_empty(), "{id} leaves {:?} undrawn", r.undrawn);
                r.program
            }
            None => {
                let (program, skipped) = crate::viewport::shader_program::compile_report(&g);
                assert!(skipped.is_empty(), "{id} leaves {skipped:?} undrawn");
                program
            }
        };
        assert!(!program.is_empty(), "{id} compiles to nothing");
        let linked = g.principled().unwrap().links.keys();
        assert!(linked.clone().all(|k| drawn(k)), "{id}: {:?}", linked.collect::<Vec<_>>());
        for i in 0..program.ops() {
            let code = program.0[1 + 2 * i][0];
            let known = [
                &CODES[..],
                &vectors::CODES,
                &tools::CODES,
                &patterns::CODES,
                &coords::CODES,
                &grain::CODES,
                &weave::CODES,
            ]
            .iter()
            .any(|c| c.contains(&code));
            assert!(known, "{id} emits {code}");
            assert!(wgsl.contains(&format!("case {}u", code as u32)), "{id} op {code} is not interpreted");
        }
        let mut laid = g.clone();
        if set != shipped() {
            // The editor lays an old graph out anew where cards that have since grown meet.
            laid.place(&g.arranged());
        }
        assert!(!laid.overlapping(), "{id} lays its cards over each other");
    }
    assert!(with_graph >= 80, "{with_graph}");
}

#[test]
fn metals_stay_below_the_clip_of_the_key_light() {
    let linear = |hex: &Value| {
        let c = material::as_hex(hex).unwrap();
        let ch = |s: u32| f64::from((c >> s) & 0xff) / 255.0;
        let lin = |v: f64| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * lin(ch(16)) + 0.7152 * lin(ch(8)) + 0.0722 * lin(ch(0))
    };
    for id in ["aluminum", "aluminum-brushed"] {
        let m = built_in(id).unwrap();
        let tone = m[GRAPH_KEY]["nodes"].as_array().unwrap().iter().find(|n| n["id"] == "tone").expect(id);
        for k in ["colorA", "colorB"] {
            assert!(linear(&tone["params"][k]) <= 0.41, "{id} {k} is too bright for a metal under the key light");
        }
    }
}

#[test]
fn a_document_without_a_library_offers_the_shipped_one_and_the_old_ones_it_wears() {
    assert_eq!(library(Some(&doc(vec![]))), shipped());
    let mut d = doc(vec![]);
    d.insert(ASSIGN_KEY.into(), json!({"b1": "m-oak"}));
    let got = library(Some(&d));
    assert_eq!(got[..shipped().len()], *shipped());
    assert_eq!(ids(&got[shipped().len()..]), ["m-oak"]);
}

#[test]
fn an_older_set_gives_way_and_leaves_what_is_worn_or_was_changed() {
    let mut british = plain_first_set();
    british[0]["name"] = json!("Aluminium");
    let marked = RETIRED_LENS.iter().enumerate().skip(1).map(|(i, n)| (Some(i + 1), retired()[..*n].to_vec()));
    for (mark, mut old) in [(None, plain_first_set()), (None, british)].into_iter().chain(marked) {
        old[4]["color"] = json!("#123456");
        old.push(json!({"id": "m-mine", "name": "Mine", "color": "#112233"}));
        let mut d = doc(old.clone());
        if let Some(mark) = mark {
            d.insert(SET_KEY.into(), json!(mark));
        }
        d.insert(ASSIGN_KEY.into(), json!({"b1": "m-wood"}));
        let got = library(Some(&d));
        assert_eq!(ids(&got[..3]), ["m-gold", "m-wood", "m-mine"], "set {mark:?}");
        assert_eq!((&got[0], &got[1]), (&old[4], &old[12]), "as they were stored");
        assert_eq!(got[3..], *shipped());
    }
}

#[test]
fn an_untouched_older_set_worn_by_nothing_leaves_the_document_at_the_next_edit() {
    let mut d = doc(plain_first_set());
    d.insert(ASSIGN_KEY.into(), json!({"b1": "m-wood"}));
    material::unassign(&mut d, &["m-wood".into()]);
    material::assign(&mut d, &["b1".into()], None);
    assert!(!ids(&library(Some(&d))).contains(&"m-gold"));
}

#[test]
fn a_selection_someone_made_gains_nothing() {
    let own = vec![json!({"id": "m-mine", "name": "Mine", "color": "#112233"})];
    assert_eq!(library(Some(&doc(own.clone()))), own);
    let mut d = doc(retired()[..8].to_vec());
    d.insert(SET_KEY.into(), json!(4));
    assert_eq!(library(Some(&d)), retired()[..8], "a set cut down to a few is one's own");
}

#[test]
fn a_shipped_material_someone_deleted_stays_deleted() {
    let mut d = doc(vec![]);
    material::remove(&mut d, &["oak".into(), "gold".into()]);
    assert_eq!(d[SET_KEY], json!(SET));
    let kept = library(Some(&d));
    assert_eq!(kept.len(), shipped().len() - 2);
    material::assign(&mut d, &["b7".into()], Some("walnut"));
    assert_eq!(library(Some(&d)), kept);
    material::assign(&mut d, &["b7".into()], None);
    assert_eq!(library(Some(&d)), kept);
}

#[test]
fn the_library_and_its_mark_leave_a_document_that_changed_nothing() {
    let mut d = doc(vec![]);
    let clean = d.clone();
    material::assign(&mut d, &["b2".into()], Some("gold"));
    assert_eq!(d[SET_KEY], json!(SET));
    material::assign(&mut d, &["b2".into()], None);
    assert_eq!(d, clean);
}

#[test]
fn an_old_material_stays_listed_after_it_is_taken_off() {
    let worn = |key: &str, on: &str| {
        let mut d = doc(Vec::new());
        d.insert(key.into(), json!({ on: "m-wood" }));
        d
    };
    let body = ["b1".to_string()];
    let by_body: [fn(&mut Doc, &[String]); 2] =
        [|d, _| material::unassign(d, &["m-wood".into()]), |d, b| material::assign(d, b, None)];
    for off in by_body {
        let mut d = worn(ASSIGN_KEY, "b1");
        off(&mut d, &body);
        assert_eq!(material::body_material(&d, "b1"), None);
        assert!(material::holds(&d, "m-wood"));
    }
    let by_face: [fn(&mut Doc, &[String]); 2] =
        [|d, b| material::clear_faces(d, b), |d, b| material::assign_faces(d, &[(b[0].clone(), 3)], None)];
    for off in by_face {
        let mut d = worn(material::FACE_KEY, "b1#3");
        off(&mut d, &body);
        assert_eq!(material::face_material(&d, "b1", 3), None);
        assert!(material::holds(&d, "m-wood"));
    }
}

#[test]
fn the_first_starter_set_with_its_old_glasses_gives_way() {
    let mut set = plain_first_set();
    set.truncate(19);
    let old = [
        json!({"id":"m-glass","name":"Glass","color":"#cfe4ee","metalness":0,"roughness":0.05,"opacity":0.25}),
        json!({"id":"m-glass-frosted","name":"Glass, frosted","color":"#e6eef2","metalness":0,"roughness":0.5,"opacity":0.3}),
        json!({"id":"m-glass-tinted","name":"Glass, tinted","color":"#d8efe6","metalness":0,"roughness":0.05,"opacity":0.2,
            "attenuationColor":"#2a8f6a","attenuationDistance":20}),
        json!({"id":"m-diamond","name":"Diamond","color":"#f4f8fb","metalness":0,"roughness":0,"opacity":0.1,"ior":2.42,"dispersion":5}),
        json!({"id":"m-acrylic","name":"Acrylic, clear","color":"#dfeaf0","metalness":0,"roughness":0.15,"opacity":0.45}),
    ];
    for m in old {
        let at = set.iter().position(|x| id_of(x) == id_of(&m)).unwrap();
        set[at] = m;
    }
    assert_eq!(library(Some(&doc(set))), shipped());
}

#[test]
fn a_material_file_keeps_the_scripts_of_its_materials() {
    let scripts = |m: &Value| -> Vec<String> {
        let nodes = m[GRAPH_KEY]["nodes"].as_array().into_iter().flatten();
        nodes.filter_map(|n| n["params"][script::CODE].as_str().map(str::to_string)).collect()
    };
    let own: Vec<Value> = shipped().iter().filter(|m| !scripts(m).is_empty()).cloned().collect();
    assert!(own.len() >= 3, "{:?}", ids(&own));
    for code in own.iter().flat_map(&scripts) {
        assert!(fundacad_osl::Script::read(&code).is_ok() && code.starts_with("// "));
    }
    let (back, problem) = material::parse_library(&material::serialize_library(&own), &[]);
    assert!(problem.is_none());
    assert_eq!(back.iter().map(scripts).collect::<Vec<_>>(), own.iter().map(scripts).collect::<Vec<_>>());
    assert_eq!(ids(&back), ids(&own));
}
