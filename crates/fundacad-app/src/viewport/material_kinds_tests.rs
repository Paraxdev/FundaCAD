use serde_json::{json, Value};

use super::super::material::{self, finish_of, library, Doc, LIBRARY_KEY};
use super::super::material_library::built_in;
use super::{by_key, kind_of, seed, set_kind, KINDS};

fn doc(m: Value) -> Doc {
    let mut d = Doc::new();
    d.insert(LIBRARY_KEY.into(), json!([m]));
    d
}

fn read(d: &Doc) -> Value {
    library(Some(d)).remove(0)
}

#[test]
fn every_kind_reads_back_as_itself_new_and_set_over_any_other() {
    for kind in &KINDS {
        assert_eq!(kind_of(&finish_of(&seed(kind)).unwrap()).key, kind.key);
        for from in &KINDS {
            let mut m = seed(from);
            m["id"] = json!("m-a");
            m["name"] = json!("A");
            let mut d = doc(m);
            set_kind(&mut d, "m-a", kind).unwrap();
            let got = read(&d);
            assert_eq!(kind_of(&finish_of(&got).unwrap()).key, kind.key, "from {}", from.key);
            let mut want = seed(kind);
            for k in ["id", "name", "color"] {
                want[k] = got[k].clone();
            }
            assert_eq!(got, want, "{} leaves nothing of {} behind", kind.key, from.key);
        }
    }
}

#[test]
fn a_kind_keeps_the_color_the_nodes_and_what_it_says_nothing_about() {
    let mut m = built_in("aluminum").unwrap().clone();
    m["ior"] = json!(1.7);
    let mut d = doc(m.clone());
    set_kind(&mut d, "aluminum", by_key("glass").unwrap()).unwrap();
    let got = read(&d);
    for k in ["color", "surfaceGraph", "ior", "group", "name"] {
        assert_eq!(got[k], m[k], "{k}");
    }
    assert_eq!(got["transmissionWeight"], json!(1));
    assert!(set_kind(&mut d, "gone", by_key("metal").unwrap()).is_err());
}

#[test]
fn the_shipped_materials_read_as_what_they_are() {
    let kind = |id: &str| kind_of(&finish_of(built_in(id).unwrap()).unwrap()).key;
    let want = [
        ("aluminum", "metal"),
        ("steel-stainless", "brushed"),
        ("plastic-white", "plastic"),
        ("carpaint-blue", "coated"),
        ("glass", "glass"),
        ("wax", "soft"),
        ("velvet", "fabric"),
        ("terracotta", "clay"),
        ("iridescent", "pearl"),
        ("light-green", "light"),
    ];
    for (id, key) in want {
        assert_eq!(kind(id), key, "{id}");
    }
    assert!(KINDS.iter().all(|k| material::as_hex(&seed(k)["color"]).is_some()));
}
