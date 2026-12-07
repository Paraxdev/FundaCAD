use super::{slider_range, slider_value, typed_elsewhere, Editor, MAX_ZOOM};
use crate::viewport::shader_graph::layout::{self, Row};
use crate::viewport::shader_graph::Graph;
use gpui::KeyContext;

#[test]
fn zoom_keeps_the_point_under_the_cursor() {
    let mut e = Editor { pan: (40.0, 10.0), zoom: 1.0, ..Editor::default() };
    let at = (200.0, 120.0);
    let before = e.to_graph(at);
    e.zoom_at(at, 1.1);
    let after = e.to_graph(at);
    assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3);
    for _ in 0..100 {
        e.zoom_at(at, 1.1);
    }
    assert_eq!(e.zoom, MAX_ZOOM);
}

#[test]
fn home_frames_every_node_inside_the_area() {
    let g = Graph::implicit();
    let mut e = Editor::default();
    let size = (900.0, 400.0);
    e.frame(&g, size);
    let (x, y, w, h) = layout::bounds(&g).unwrap();
    let (a, b) = (e.to_area((x, y)), e.to_area((x + w, y + h)));
    assert!(a.0 >= 0.0 && a.1 >= 0.0 && b.0 <= size.0 && b.1 <= size.1, "{a:?} {b:?}");
    assert!(e.zoom <= 1.0);
}

#[test]
fn slider_rows_map_the_press_across_the_row() {
    let g = Graph::implicit();
    let p = g.principled().unwrap();
    let (lo, hi) = slider_range(p, &Row::Input("roughness")).unwrap();
    assert_eq!((lo, hi), (0.0, 1.0));
    assert_eq!(slider_value(p, p.pos.0, lo, hi), 0.0);
    assert_eq!(slider_value(p, p.pos.0 + layout::width(p), lo, hi), 1.0);
    assert_eq!(slider_value(p, p.pos.0 + layout::width(p) / 2.0, lo, hi), 0.5);
    assert_eq!(slider_range(p, &Row::Input("baseColor")), None);
    assert_eq!(slider_range(p, &Row::Output), None);
}

#[test]
fn a_linked_input_is_no_slider() {
    let mut g = Graph::implicit();
    let v = g.add("value", (-200.0, 0.0)).unwrap();
    g.link(&v, "bsdf", "metallic").unwrap();
    assert_eq!(slider_range(g.principled().unwrap(), &Row::Input("metallic")), None);
    assert_eq!(slider_range(g.node(&v).unwrap(), &Row::Param("value")), Some((0.0, 1.0)));
}

fn contexts(names: &[&str]) -> Vec<KeyContext> {
    names.iter().map(|n| KeyContext::parse(n).unwrap()).collect()
}

#[test]
fn a_focused_field_keeps_its_keys_but_the_editors_own_input_does_not_count() {
    assert!(!typed_elsewhere(&contexts(&["Workspace Model Input"])));
    assert!(typed_elsewhere(&contexts(&["Workspace Model Input", "Input"])));
    assert!(typed_elsewhere(&contexts(&["Workspace Model", crate::commands::MODAL])));
}

/// Every node, socket and param the editor can draw has its own plain name in every shipped language.
#[test]
fn every_node_part_has_a_plain_name_in_every_language() {
    use crate::viewport::shader_graph::{Param, SPECS};
    let mut keys = vec![];
    for s in &SPECS {
        keys.push(format!("shader.node.{}", s.kind));
        keys.extend(s.inputs.iter().map(|i| format!("shader.in.{}", i.key)));
        keys.extend(s.params.iter().map(|p| format!("shader.param.{}", p.0)));
        for p in s.params {
            if let Param::Choice(options) = p.1 {
                keys.extend(options.iter().map(|o| format!("shader.op.{o}")));
            }
        }
    }
    keys.extend(["fac", "color", "normal", "bsdf"].map(|k| format!("shader.out.{k}")));
    keys.extend(["roughness", "bump", "color"].map(|k| format!("shader.in.{k}")));
    let old = ["bsdf", "principled", "texture", "fresnel", "voronoi", "shader", "fac"];
    for code in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        let c = crate::i18n::Catalog::new(code, None);
        for k in &keys {
            let line = c.text(k, &[]);
            assert!(!line.is_empty() && line != *k, "{code} {k}");
            let low = line.to_lowercase();
            assert!(!old.iter().any(|o| low.contains(o)), "{code} {k} still reads {line}");
        }
    }
    let en = crate::i18n::Catalog::new("en", None);
    assert_eq!(en.text("shader.node.principled", &[]), "Material");
    assert_eq!(en.text("shader.out.bsdf", &[]), "Surface");
    assert_eq!(en.text("shader.in.transmission", &[]), "Glass");
}
