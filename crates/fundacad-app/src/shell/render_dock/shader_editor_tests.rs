use super::{
    caret_at, field_span, keep_visible, menu_fit, menu_row_span, prune, row_press, scrub_value, slider_range,
    slider_value, toggle_group, track_span, typed_elsewhere, ChoiceMenu, Editor, RowPress, MAX_ZOOM,
};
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
fn slider_rows_map_the_press_across_their_track() {
    let g = Graph::implicit();
    let p = g.principled().unwrap();
    let (lo, hi) = slider_range(p, &Row::Input("roughness")).unwrap();
    assert_eq!((lo, hi), (0.0, 1.0));
    let (x0, x1) = track_span(p);
    assert!(x0 > p.pos.0 && x1 < field_span(p).0 && field_span(p).1 < p.pos.0 + layout::width(p));
    assert_eq!(slider_value(p, x0 - 5.0, lo, hi), 0.0);
    assert_eq!(slider_value(p, x1 + 5.0, lo, hi), 1.0);
    assert_eq!(slider_value(p, (x0 + x1) / 2.0, lo, hi), 0.5);
    assert_eq!(slider_range(p, &Row::Input("baseColor")), None);
    assert_eq!(slider_range(p, &Row::Output("surface")), None);
}

#[test]
fn a_press_on_the_field_types_on_the_track_slides_and_on_the_label_moves_the_card() {
    let g = Graph::implicit();
    let p = g.principled().unwrap();
    let (t0, t1) = track_span(p);
    let (f0, f1) = field_span(p);
    assert_eq!(row_press(p, (f0 + f1) / 2.0, 0.0, 1.0), RowPress::Field);
    assert_eq!(row_press(p, (t0 + t1) / 2.0, 0.0, 1.0), RowPress::Track);
    assert_eq!(row_press(p, p.pos.0 + 20.0, 0.0, 1.0), RowPress::Card);
    assert_eq!(row_press(p, (t0 + t1) / 2.0, 1.0, 2.5), RowPress::Card, "a number field has no track");
    assert_eq!(row_press(p, (f0 + f1) / 2.0, 1.0, 2.5), RowPress::Field);
}

#[test]
fn scrubbing_a_field_moves_a_fraction_as_fast_as_its_track_and_clamps() {
    let (t0, t1) = (0.0, super::TRACK_W);
    assert_eq!(scrub_value(0.2, (t1 - t0) / 2.0, 0.0, 1.0), 0.7);
    assert_eq!(scrub_value(0.2, -100.0, 0.0, 1.0), 0.0);
    assert_eq!(scrub_value(0.9, 100.0, 0.0, 1.0), 1.0);
    let ior = scrub_value(1.45, 20.0, 1.0, 2.5);
    assert!(ior > 1.45 && ior < 1.7, "{ior}");
}

#[test]
fn scrubbing_a_place_starts_fine_enough_for_a_direction_and_still_crosses_its_range() {
    let by = |start: f32, dx: f32| scrub_value(start, dx, -250.0, 250.0);
    assert_eq!([by(0.0, 10.0), by(0.0, -10.0), by(0.3, 20.0)], [0.06, -0.06, 0.8]);
    assert_eq!(by(-250.0, super::SCRUB_SPAN), 250.0);
    assert!((20.0..30.0).contains(&by(0.0, 73.0)));
    assert_eq!(scrub_value(0.0, 20.0, -3.15, 3.15), 0.63, "a turn scrubs evenly");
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
    use crate::viewport::shader_graph::{specs, Param};
    let mut keys = vec![];
    for s in specs() {
        keys.push(format!("shader.node.{}", s.kind));
        keys.extend(s.inputs.iter().map(|i| format!("shader.in.{}", i.key)));
        keys.extend(s.params.iter().map(|p| format!("shader.param.{}", p.0)));
        for p in s.params {
            if let Param::Choice(options) = p.1 {
                keys.extend(options.iter().map(|o| format!("shader.op.{o}")));
            }
        }
    }
    keys.extend(
        ["fac", "color", "normal", "bsdf", "vector", "world", "body", "facing", "view", "x", "y", "z"]
            .map(|k| format!("shader.out.{k}")),
    );
    keys.extend(["roughness", "bump", "color"].map(|k| format!("shader.in.{k}")));
    keys.extend(crate::viewport::shader_graph::ADD_GROUPS.iter().map(|(g, _)| format!("shader.group.{g}")));
    let mut g = Graph::implicit();
    let id = g.add("switch", (0.0, 0.0)).unwrap();
    g.node_mut(&id).unwrap().params.insert("count".into(), serde_json::json!(6));
    keys.extend(g.node(&id).unwrap().inputs().iter().map(|i| format!("shader.in.{}", i.key)));
    keys.push("render.value.tip".into());
    let old = ["bsdf", "principled", "texture", "fresnel", "voronoi", "shader", "fac"];
    for code in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        let c = crate::i18n::Catalog::new(code, None);
        for k in &keys {
            let line = c.text(k, &[]);
            assert!(!line.is_empty() && line != *k, "{code} {k}");
            let low = line.to_lowercase();
            let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).collect();
            assert!(!old.iter().any(|o| words.contains(o)), "{code} {k} still reads {line}");
        }
    }
    let en = crate::i18n::Catalog::new("en", None);
    assert_eq!(en.text("shader.node.principled", &[]), "Material");
    assert_eq!(en.text("shader.out.bsdf", &[]), "Surface");
    assert_eq!(en.text("shader.in.transmission", &[]), "Glass");
}

fn inputs(n: &crate::viewport::shader_graph::Node) -> Vec<&'static str> {
    layout::rows(n).into_iter().filter_map(|r| if let Row::Input(k) = r { Some(k) } else { None }).collect()
}

#[test]
fn the_material_node_folds_its_glass_and_translucency_detail_under_their_lead_rows() {
    let mut g = Graph::implicit();
    let n = g.node("bsdf").unwrap().clone();
    let shut = inputs(&n);
    for k in ["transmission", "subsurface", "baseColor", "normal"] {
        assert!(shut.contains(&k), "{k} shows while folded");
    }
    for (_, rest) in layout::GROUPS {
        assert!(rest.iter().all(|k| !shut.contains(k) && layout::input_socket(&n, k).is_none()));
    }
    let row = Row::Input("transmission");
    let y = layout::row_y(&n, layout::rows(&n).iter().position(|r| *r == row).unwrap()) + 1.0;
    assert_eq!(layout::hit(&g, (n.pos.0 + 10.0, y)), layout::Hit::Row("bsdf".into(), row.clone()));
    assert_eq!(caret_at(&n, &row, n.pos.0 + 10.0), Some("transmission"));
    assert_eq!(caret_at(&n, &row, n.pos.0 + 100.0), None, "the rest of the row stays a slider");
    assert_eq!(caret_at(&n, &Row::Input("metallic"), n.pos.0 + 10.0), None);

    let mut e = Editor::default();
    toggle_group(&mut e, "m", "bsdf", "transmission");
    g.nodes.iter_mut().find(|n| n.id == "bsdf").unwrap().open = vec!["transmission".into()];
    let open = g.node("bsdf").unwrap();
    let shown = inputs(open);
    assert_eq!(shown.len(), shut.len() + layout::GROUPS[0].1.len());
    let at = shown.iter().position(|k| *k == "transmission").unwrap();
    assert_eq!(&shown[at + 1..at + 5], layout::GROUPS[0].1, "the detail sits right under its lead");
    assert!(layout::height(open) > layout::height(&n));
    toggle_group(&mut e, "m", "bsdf", "transmission");
    assert!(e.open.is_empty());
}

#[test]
fn a_linked_detail_input_holds_its_group_open_so_its_wire_has_a_socket() {
    let mut g = Graph::implicit();
    let noise = g.add("noise", (0.0, 0.0)).unwrap();
    g.link(&noise, "bsdf", "ior").unwrap();
    let n = g.node("bsdf").unwrap();
    assert!(layout::is_open(n, "transmission") && !layout::is_open(n, "subsurface"));
    assert!(layout::input_socket(n, "ior").is_some());
}

fn fixture() -> Graph {
    Graph::of_json(&serde_json::json!({"nodes": [
        {"id": "n", "type": "noise"},
        {"id": "c", "type": "colorramp", "in": {"t": "n"}},
        {"id": "b", "type": "bump", "in": {"height": "n"}},
        {"id": "bsdf", "type": "principled", "in": {"baseColor": "c", "roughness": "n", "normal": "b"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"}))
    .unwrap()
}

fn opened(n: &crate::viewport::shader_graph::Node) -> crate::viewport::shader_graph::Node {
    let mut n = n.clone();
    n.open = layout::GROUPS.iter().map(|(lead, _)| lead.to_string()).collect();
    n
}

#[test]
fn a_graph_without_positions_lays_out_in_columns_with_room_between_every_card() {
    let g = fixture();
    let rects: Vec<_> = g.nodes.iter().map(|n| layout::rect(&opened(n))).collect();
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            let apart_x = a.0 + a.2 + layout::COL_GAP <= b.0 + 0.01 || b.0 + b.2 + layout::COL_GAP <= a.0 + 0.01;
            let apart_y = a.1 + a.3 + layout::ROW_GAP <= b.1 + 0.01 || b.1 + b.3 + layout::ROW_GAP <= a.1 + 0.01;
            let same_col = (a.0 - b.0).abs() < 0.01 || a.0 + a.2 > b.0 && b.0 + b.2 > a.0;
            assert!(apart_x || (same_col && apart_y), "{a:?} {b:?}");
        }
    }
    let x = |id: &str| g.node(id).unwrap().pos.0;
    assert!(x("n") < x("c") && x("c") == x("b") && x("b") < x("bsdf") && x("bsdf") < x("out"));
    assert!(!g.overlapping());
}

#[test]
fn a_graph_the_user_arranged_stays_put_unless_its_cards_overlap() {
    let mut g = fixture();
    let kept = g.clone();
    g.place(&[]);
    assert_eq!(g, kept);
    let mut stored = serde_json::json!({"nodes": [
        {"id": "bsdf", "type": "principled", "x": 0.0, "y": 0.0},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}, "x": 600.0, "y": 300.0}
    ], "output": "out"});
    let g = Graph::of_json(&stored).unwrap();
    assert_eq!(g.node("out").unwrap().pos, (600.0, 300.0));
    assert!(!g.overlapping());
    stored["nodes"][1]["x"] = 100.0.into();
    stored["nodes"][1]["y"] = 20.0.into();
    let g = Graph::of_json(&stored).unwrap();
    assert!(g.overlapping());
    let mut laid = g.clone();
    laid.place(&g.arranged());
    assert!(!laid.overlapping());
}

mod look {
    use super::super::*;
    use crate::theme::palette::NOIR_ID;
    use crate::ui::tokens::tests::theme;
    use crate::ui::tokens::{Fc1Colors, DISABLED};
    use std::prelude::v1::test;

    #[test]
    fn a_node_is_the_kits_solid_card_with_a_mint_outline_on_top_when_selected() {
        let t = theme(NOIR_ID);
        let card = node_look(&t);
        let solid = crate::motion::layer(t.float_bg_solid, t.viewport_bg);
        assert_eq!((card.bg, card.edge, card.opacity), (solid, t.float_line(), 1.0));
        assert_eq!(outline_look(&t, false), None);
        let outline = outline_look(&t, true).unwrap();
        assert_eq!((outline.edge, outline.bg.a, outline.radius), (t.accent, 0.0, card.radius));
    }

    #[test]
    fn a_muted_node_dims_its_contents_but_its_card_stays_opaque() {
        assert_eq!(content_opacity(false), 1.0);
        assert_eq!(content_opacity(true), DISABLED);
        assert_eq!(node_look(&theme(NOIR_ID)).bg.a, 1.0);
    }

    #[test]
    fn sockets_wires_and_marks_take_theme_colours() {
        let t = theme(NOIR_ID);
        assert_eq!(socket_colour(&t, Socket::Shader), t.accent);
        assert_eq!(socket_colour(&t, Socket::Float), t.text_dim);
        let all = [Socket::Float, Socket::Whole, Socket::Color, Socket::Vector, Socket::Normal, Socket::Shader];
        for (i, a) in all.iter().enumerate() {
            assert!(
                all[..i].iter().all(|b| socket_colour(&t, *b) != socket_colour(&t, *a)),
                "{a:?} looks like another"
            );
        }
        let g = Graph::implicit();
        assert_eq!(mark_colour(&t, g.principled().unwrap()), t.accent);
        assert_eq!(mark_colour(&t, g.node(&g.output).unwrap()), t.accent);
        assert_eq!(grid_colour(&t, 0), t.float_line());
        assert_eq!(grid_colour(&t, 1), t.toggle_hover());
    }

    #[test]
    fn a_value_row_is_the_inspectors_number_field() {
        let t = theme(NOIR_ID);
        let rest = field_look(&t, false);
        assert_eq!((rest.bg, rest.edge), (t.panel_2, t.line_strong));
        assert_eq!(field_look(&t, true).edge, t.edge_hover());
    }

    #[test]
    fn selected_nodes_draw_last_and_take_the_press_first() {
        let mut g = Graph::implicit();
        let a = g.add("value", (0.0, 0.0)).unwrap();
        let b = g.add("value", (20.0, 10.0)).unwrap();
        let order = |g: &Graph| g.nodes.iter().map(|n| n.id.clone()).collect::<Vec<_>>();
        let s = stacked(&g, std::slice::from_ref(&a));
        assert_eq!(order(&s).last(), Some(&a));
        assert_eq!(order(&s).len(), g.nodes.len());
        let inside = (25.0, 30.0);
        assert!(matches!(layout::hit(&g, inside), layout::Hit::Row(id, _) | layout::Hit::Header(id) if id == b));
        assert!(matches!(layout::hit(&s, inside), layout::Hit::Row(id, _) | layout::Hit::Header(id) if id == a));
    }
}

fn noise(kind: &str) -> crate::viewport::shader_graph::Node {
    let mut g = Graph::implicit();
    let id = g.add("noise", (0.0, 0.0)).unwrap();
    let mut n = g.node(&id).unwrap().clone();
    n.params.insert("kind".into(), serde_json::json!(kind));
    n
}

#[test]
fn a_choice_field_opens_a_list_of_every_option_on_the_one_shown() {
    use super::{choice_anchor, choice_options, open_choice};
    let n = noise("ridged");
    let options = choice_options(&n, "kind").unwrap();
    assert!(options.len() > 2 && options.contains(&"ridged"));
    let open = open_choice(&n, "kind").unwrap();
    assert_eq!((open.node.as_str(), open.key.as_str()), (n.id.as_str(), "kind"));
    assert_eq!(options[open.active], "ridged");
    assert_eq!(open_choice(&noise("nonsense"), "kind").unwrap().active, 0, "an unknown option shows the first");
    assert!(choice_options(&n, "scale").is_none() && open_choice(&n, "scale").is_none());
    let k = layout::rows(&n).iter().position(|r| *r == Row::Param("kind")).unwrap();
    let (x, y) = choice_anchor(&n, "kind").unwrap();
    assert!(x > n.pos.0 && x < n.pos.0 + layout::width(&n));
    assert!(y > layout::row_y(&n, k) && y <= layout::row_y(&n, k) + layout::ROW, "under the field, inside its row");
}

#[test]
fn a_colour_swatch_stays_inside_its_row_at_every_zoom() {
    use super::swatch_size;
    let mut g = Graph::implicit();
    let id = g.add("rgb", (0.0, 0.0)).unwrap();
    let n = g.node(&id).unwrap();
    assert!(!layout::previewable(n), "a plain colour shows no picture over its swatch");
    for z in [0.4, 1.0, 2.0] {
        let (w, h) = swatch_size(z);
        assert!(h <= layout::ROW * z && h > 0.5 * layout::ROW * z, "{z}: {h}");
        assert!(w + 2.0 * super::ROW_PAD * z < layout::width(n) * z, "{z}: {w}");
    }
}

/// Undo runs in the engine process. The app's CI job builds no `fundacad-engine`, so these tests skip there and run
/// wherever one sits beside the test binary or FUNDACAD_ENGINE_EXE names it.
pub(super) fn no_engine() -> bool {
    let missing = fundacad_client::WorkerCommand::locate().is_err();
    if missing {
        eprintln!("skipped: no fundacad-engine to undo in");
    }
    missing
}

#[test]
fn picking_an_option_sets_it_as_one_undo_step() {
    if no_engine() {
        return;
    }
    use gpui::{AppContext as _, TestAppContext};

    use crate::viewport::material::LIBRARY_KEY;
    use crate::viewport::shader_graph::{self, Edit};
    use crate::viewport::Viewport;

    let mut doc = crate::files::new_document();
    doc.insert(LIBRARY_KEY.into(), serde_json::json!([{"id": "m-a", "name": "A", "color": "#808080"}]));
    shader_graph::apply(&mut doc, "m-a", &Edit::Add { kind: "noise".into(), pos: (-200.0, 0.0) }).unwrap();
    let app = TestAppContext::single();
    let vp = app.update(|cx| cx.new(|_| Viewport::new()));
    app.update(|cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let kind = |cx: &gpui::App| {
        let doc = vp.read(cx).doc();
        let lib = crate::viewport::material::library(doc);
        let g = Graph::of_material(&lib[0]);
        let n = g.nodes.iter().find(|n| n.kind == "noise").unwrap();
        (n.id.clone(), n.choice("kind"))
    };
    let (id, before) = app.update(|cx| kind(cx));
    app.update(|cx| super::pick_choice(&vp, "m-a", &id, "kind", "ridged", cx));
    app.update(|cx| super::pick_choice(&vp, "m-a", &id, "kind", "hybrid", cx));
    assert_eq!(app.update(|cx| kind(cx)).1, "hybrid");
    app.update(|cx| vp.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(app.update(|cx| kind(cx)).1, "ridged", "each pick is a step of its own");
    app.update(|cx| vp.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(app.update(|cx| kind(cx)).1, before);
}

#[test]
fn a_node_preview_toggle_is_view_state_and_ignored_while_all_are_hidden() {
    if no_engine() {
        return;
    }
    use gpui::{AppContext as _, TestAppContext};

    use crate::viewport::material::LIBRARY_KEY;
    use crate::viewport::shader_graph::{self, Edit};
    use crate::viewport::Viewport;

    let mut doc = crate::files::new_document();
    doc.insert(
        LIBRARY_KEY.into(),
        serde_json::json!([{"id": "m-a", "name": "A", "color": "#808080"}, {"id": "m-b", "name": "B", "color": "#808080"}]),
    );
    for m in ["m-a", "m-b"] {
        shader_graph::apply(&mut doc, m, &Edit::Add { kind: "noise".into(), pos: (-200.0, 0.0) }).unwrap();
    }
    let app = TestAppContext::single();
    let vp = app.update(|cx| cx.new(|_| Viewport::new()));
    app.update(|cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let shown = |m: &str, cx: &gpui::App| {
        let (g, _) = super::graph_of(&vp, m, cx).unwrap();
        let n = g.nodes.iter().find(|n| n.kind == "noise").unwrap();
        (n.id.clone(), layout::preview_shown(n))
    };
    let (id, before) = app.update(|cx| shown("m-a", cx));
    assert!(before);
    let stored = app.update(|cx| vp.read(cx).doc().cloned());
    let changes = app.update(|cx| vp.read(cx).changes());
    app.update(|cx| cx.default_global::<Editor>().toggle_preview("m-a", &id));
    assert!(!app.update(|cx| shown("m-a", cx)).1);
    assert!(app.update(|cx| shown("m-b", cx)).1, "another material's node of the same id keeps its preview");
    app.update(|cx| {
        let v = vp.read(cx);
        assert_eq!(v.doc().cloned(), stored, "the document is not changed");
        assert_eq!(v.changes(), changes);
        assert!(!v.can_undo(), "no undo step");
    });

    app.update(|cx| {
        let e = cx.global_mut::<Editor>();
        e.hide_previews = true;
        e.toggle_preview("m-a", &id);
        e.hide_previews = false;
    });
    assert!(!app.update(|cx| shown("m-a", cx)).1, "a press while all are hidden does nothing");
}

#[test]
fn the_add_list_walks_from_one_group_into_the_next() {
    use crate::viewport::shader_graph::search_groups;
    let groups = search_groups("", |k| k.to_string());
    let items = crate::viewport::shader_graph::search("", |k| k.to_string());
    let last_pattern = groups[0].1.len() - 1;
    assert_eq!(items[last_pattern], *groups[0].1.last().unwrap());
    assert_eq!(items[last_pattern + 1], groups[1].1[0], "down from a group's last row lands on the next group");
    let (top, bottom) = menu_row_span(&groups, last_pattern + 1);
    let (_, above) = menu_row_span(&groups, last_pattern);
    assert_eq!(top, above, "the first row of a group brings its caption into view");
    assert_eq!(bottom - top, super::GROUP_H + crate::ui::tokens::MENU_DENSE_ROW);
}

#[test]
fn the_add_list_scrolls_just_enough_to_keep_the_highlighted_row_in_view() {
    let view = 100.0;
    assert_eq!(keep_visible(0.0, (40.0, 72.0), view), 0.0, "a row in view does not scroll");
    assert_eq!(keep_visible(0.0, (90.0, 122.0), view), 22.0, "a row below scrolls up to the bottom edge");
    assert_eq!(keep_visible(60.0, (20.0, 52.0), view), 20.0, "a row above scrolls down to the top edge");
    let groups = crate::viewport::shader_graph::search_groups("", |k| k.to_string());
    let last = crate::viewport::shader_graph::search("", |k| k.to_string()).len() - 1;
    let span = menu_row_span(&groups, last);
    let to = keep_visible(0.0, span, view);
    assert!(span.0 >= to && span.1 <= to + view);
}

#[test]
fn the_add_menu_fits_the_editor_and_its_list_scrolls_past_the_room() {
    let (top, list) = menu_fit(200.0, 300.0, 600.0);
    assert!(list < 600.0 && top >= crate::theme::S_2);
    assert!(top + list + super::SEARCH_H < 300.0, "{top} {list}");
    let (top, list) = menu_fit(20.0, 900.0, 120.0);
    assert_eq!((top, list), (20.0, 120.0), "a short list opens where asked at its own height");
}

#[test]
fn a_slider_drag_and_a_typed_value_are_one_undo_step_each() {
    if no_engine() {
        return;
    }
    use gpui::{AppContext as _, TestAppContext};

    use crate::viewport::material::LIBRARY_KEY;
    use crate::viewport::shader_graph::{self, Edit};
    use crate::viewport::Viewport;

    let mut doc = crate::files::new_document();
    doc.insert(
        LIBRARY_KEY.into(),
        serde_json::json!([{"id": "m-a", "name": "A", "color": "#808080", "roughness": 0.3}]),
    );
    shader_graph::apply(&mut doc, "m-a", &Edit::Add { kind: "noise".into(), pos: (-200.0, 0.0) }).unwrap();
    let app = TestAppContext::single();
    let vp = app.update(|cx| cx.new(|_| Viewport::new()));
    app.update(|cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let read = |cx: &gpui::App| {
        let (g, f) = super::graph_of(&vp, "m-a", cx).unwrap();
        let n = g.nodes.iter().find(|n| n.kind == "noise").unwrap();
        let p = g.principled().unwrap();
        (n.id.clone(), p.id.clone(), n.value("roughness", &f), p.value("roughness", &f))
    };
    let (noise, bsdf, before, mat_before) = app.update(|cx| read(cx));
    app.update(|cx| {
        let (g, _) = super::graph_of(&vp, "m-a", cx).unwrap();
        let n = g.node(&noise).unwrap().clone();
        for v in [0.1, 0.2, 0.3, 0.9] {
            super::write_value(&vp, "m-a", &n, "roughness", v, cx);
        }
        super::close_step(&vp, cx);
    });
    assert_eq!(app.update(|cx| read(cx)).2, 0.9);
    app.update(|cx| vp.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(app.update(|cx| read(cx)).2, before, "the whole drag is one step");

    app.update(|cx| {
        let (g, _) = super::graph_of(&vp, "m-a", cx).unwrap();
        let p = g.node(&bsdf).unwrap().clone();
        super::write_value(&vp, "m-a", &p, "roughness", 0.5, cx);
        super::set_typed(&vp, "m-a", &bsdf, "roughness", 0.75, cx);
    });
    assert_eq!(app.update(|cx| read(cx)).3, 0.75);
    app.update(|cx| vp.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(app.update(|cx| read(cx)).3, 0.5, "a typed value does not fold into the drag before it");
    app.update(|cx| vp.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(app.update(|cx| read(cx)).3, mat_before);
}

#[test]
fn a_whole_number_row_steps_by_one_and_shows_no_fraction() {
    if no_engine() {
        return;
    }
    use gpui::{AppContext as _, TestAppContext};

    use crate::viewport::material::LIBRARY_KEY;
    use crate::viewport::shader_graph::{self, Edit};
    use crate::viewport::Viewport;

    let mut doc = crate::files::new_document();
    doc.insert(LIBRARY_KEY.into(), serde_json::json!([{"id": "m-a", "name": "A", "color": "#808080"}]));
    shader_graph::apply(&mut doc, "m-a", &Edit::Add { kind: "switch".into(), pos: (-200.0, 0.0) }).unwrap();
    let app = TestAppContext::single();
    let vp = app.update(|cx| cx.new(|_| Viewport::new()));
    app.update(|cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let read = |cx: &gpui::App| {
        let (g, _) = super::graph_of(&vp, "m-a", cx).unwrap();
        g.nodes.iter().find(|n| n.kind == "switch").unwrap().clone()
    };
    let n = app.update(|cx| read(cx));
    for (key, v, want, text) in [("count", 3.4, 3, "3"), ("pick", 2.6, 3, "3"), ("i1", 0.4, 0, "0.40")] {
        app.update(|cx| super::write_value(&vp, "m-a", &n, key, v, cx));
        let now = app.update(|cx| read(cx));
        let stored = now.params[key].as_f64().unwrap() as f32;
        assert_eq!(super::shown(&now, key, stored), text, "{key}");
        assert!(key == "i1" || stored == want as f32, "{key}: {stored}");
    }
    app.update(|cx| super::set_typed(&vp, "m-a", &n.id, "pick", 1.7, cx));
    assert_eq!(app.update(|cx| read(cx)).params["pick"].as_f64(), Some(2.0));
}

#[test]
fn view_state_of_a_deleted_node_is_pruned_so_a_new_node_with_its_id_starts_fresh() {
    let g = Graph::implicit();
    let mut e = Editor::default();
    for m in ["m", "other"] {
        e.toggle_preview(m, "bsdf");
        e.toggle_preview(m, "gone");
        toggle_group(&mut e, m, "bsdf", "transmission");
        toggle_group(&mut e, m, "gone", "transmission");
    }
    e.selected = vec!["bsdf".into(), "gone".into()];
    prune(&mut e, "m", &g);
    assert_eq!(e.selected, vec!["bsdf".to_string()]);
    assert!(!e.hidden.contains(&("m".into(), "gone".into())));
    assert!(e.hidden.contains(&("m".into(), "bsdf".into())));
    assert!(e.hidden.contains(&("other".into(), "gone".into())), "another material's nodes are not this graph's");
    assert!(!e.open.iter().any(|(m, id, _)| m == "m" && id == "gone"));
    assert!(e.open.iter().any(|(m, id, _)| m == "m" && id == "bsdf"));
    assert!(e.open.iter().any(|(m, id, _)| m == "other" && id == "gone"));
}

#[test]
fn a_group_opened_in_one_material_stays_shut_in_another() {
    let mut e = Editor::default();
    toggle_group(&mut e, "a", "bsdf", "transmission");
    assert_eq!(e.open, vec![("a".to_string(), "bsdf".to_string(), "transmission".to_string())]);
    toggle_group(&mut e, "b", "bsdf", "transmission");
    assert_eq!(e.open.len(), 2);
}

#[test]
fn an_open_choice_list_whose_node_or_param_is_gone_is_closed() {
    let g = Graph::implicit();
    let mut e = Editor {
        choice: Some(ChoiceMenu { node: "noise".into(), key: "kind".into(), active: 0 }),
        ..Editor::default()
    };
    prune(&mut e, "m", &g);
    assert!(e.choice.is_none(), "no node");
    e.choice = Some(ChoiceMenu { node: "bsdf".into(), key: "kind".into(), active: 0 });
    prune(&mut e, "m", &g);
    assert!(e.choice.is_none(), "the node has no such list");
}
