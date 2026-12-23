use super::items_params::{fx_text, insert_at, shown};
use crate::items::{Kind, Node};

fn node(k: &str, depth: usize) -> Node {
    Node {
        k: k.into(),
        kind: Kind::Row,
        depth,
        label: String::new(),
        icon: "",
        eye: None,
        rename: None,
        dim: false,
        suppressed: false,
        error: false,
    }
}

#[test]
fn the_section_follows_origin_planes_and_datums() {
    let nodes = [
        node("f:Origin", 0),
        node("o:XY", 1),
        node("f:Planes", 0),
        node("p:dp", 1),
        node("f:Datums", 0),
        node("d:ax", 1),
        node("f:Bodies", 0),
        node("b:1", 1),
    ];
    assert_eq!(insert_at(&nodes), 6);
    assert_eq!(insert_at(&nodes[..6]), 6);
    assert_eq!(insert_at(&nodes[6..]), 0);
}

#[test]
fn a_box_shows_the_languages_own_decimal_mark_and_reads_it_back() {
    for v in [2.625, -0.125, 1500., 0.1 + 0.2, 1234.5] {
        for mark in ['.', ','] {
            let text = shown(v, mark);
            assert_eq!(crate::i18n::read_typed(&text, mark).unwrap().parse::<f64>(), Ok(v), "{text}");
        }
    }
    assert_eq!((shown(2.625, ',').as_str(), shown(2.625, '.').as_str()), ("2,625", "2.625"));
}

#[test]
fn a_derived_value_reads_fx_with_at_most_four_places() {
    assert_eq!(fx_text(40., "mm"), "fx 40 mm");
    assert_eq!(fx_text(-2.5, "mm"), "fx -2.5 mm");
    assert_eq!(fx_text(1. / 3., ""), "fx 0.3333");
}
