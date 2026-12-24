use std::path::{Path, PathBuf};

use serde_json::json;

use super::{file_row, picks};
use crate::i18n::t as t_;
use crate::viewport::pictures;
use crate::viewport::shader_graph::{Edit, Graph};

fn graph(params: serde_json::Value) -> Graph {
    Graph::of_json(&json!({"nodes": [
        {"id": "p", "type": "picture", "params": params},
        {"id": "out", "type": "output"}
    ], "output": "out"}))
    .unwrap()
}

#[test]
fn the_file_row_asks_then_warns_about_a_picture_that_is_gone() {
    let _turn = pictures::TURN.lock().unwrap_or_else(|p| p.into_inner());
    let row = file_row(graph(json!({})).node("p").unwrap());
    assert_eq!((row.text, row.warns, row.note), (t_("shader.picture.choose"), false, None));
    let hash = "0123456789abcdef0123456789abcde1";
    let g = graph(json!({"image": hash, "name": "brick wall.png"}));
    assert_eq!(file_row(g.node("p").unwrap()).text, t_("shader.picture.loading"));
    pictures::load_now(&std::env::temp_dir().join("fundacad-app-test-no-such-store"));
    let row = file_row(g.node("p").unwrap());
    assert_eq!((row.text, row.warns), (t_("shader.picture.missing"), true));
    assert!(row.note.unwrap().starts_with("brick wall.png: "), "it names the file");
}

#[test]
fn a_drop_takes_the_three_picture_types_only() {
    for name in ["a.png", "a.JPG", "a.jpeg", "a.WebP"] {
        assert!(picks(Path::new(name)), "{name}");
    }
    for name in ["a.funda", "a.hdr", "png", "a.gif"] {
        assert!(!picks(&PathBuf::from(name)), "{name}");
    }
}

#[test]
fn a_file_and_its_name_land_together() {
    let mut g = graph(json!({"width": 7}));
    let values = vec![("image".to_string(), json!("ab")), ("name".to_string(), json!("b.png"))];
    g.apply(&Edit::Params { id: "p".into(), values }).unwrap();
    let n = g.node("p").unwrap();
    assert_eq!((n.text("image"), n.text("name"), n.params["width"].clone()), (Some("ab"), Some("b.png"), json!(7)));
}
