use gpui::{point, px, TestAppContext, VisualTestContext};
use serde_json::json;

use super::super::shader_editor::pointer_tests::{rig, Rig, MATERIAL};
use super::{edit_of, glyph, line_of, samples, step, tiles, For, Tile, Way, NAME_W};
use crate::ui::tokens::FS_11;
use crate::viewport::material::{self, Doc, LIBRARY_KEY};
use crate::viewport::shader_graph::{self, layout, Edit, Graph, Socket};
use crate::viewport::shader_source::End;

/// A wave shaping a noise plugged into two inputs, and a hand set clearcoat.
fn doc() -> Doc {
    let nodes = json!([
        {"id": "w", "type": "wave", "x": -620.0, "y": 11.0},
        {"id": "n", "type": "noise", "x": -330.0, "y": 23.0, "params": {"dims": "4d", "scale": 7.25}, "in": {"w": "w"}},
        {"id": "bsdf", "type": "principled", "x": 13.0, "y": -17.0, "in": {"roughness": "n", "metallic": "n"}},
        {"id": "out", "type": "output", "x": 420.0, "y": 0.0, "in": {"surface": "bsdf"}}
    ]);
    let mut d = crate::files::new_document();
    let m = json!({"id": MATERIAL, "name": "A", "color": "#80a010", "roughness": 0.35, "clearcoat": 0.45,
        "surfaceGraph": {"nodes": nodes, "output": "out"}});
    d.insert(LIBRARY_KEY.into(), json!([m]));
    d
}

fn graph() -> Graph {
    shader_graph::of_doc(Some(&doc()), MATERIAL).unwrap()
}

fn input(key: &str) -> For {
    For::Input { to: "bsdf".into(), input: key.into(), panel: true }
}

fn names(list: &[(&'static str, Vec<Tile>)]) -> Vec<&'static str> {
    list.iter().map(|g| g.0).collect()
}

#[test]
fn an_input_lists_the_plain_value_then_the_nodes_there_then_the_kinds_that_fit() {
    let g = graph();
    let all = tiles(&g, &input("coat"), "");
    assert_eq!(names(&all), ["", "here", "patterns", "edges", "colour", "maths", "vectors"]);
    assert_eq!(all[0].1, [Tile::Plain]);
    assert_eq!(all[1].1, [Tile::Node("w".into()), Tile::Node("n".into())]);
    let kinds: Vec<_> = all[2..].iter().flat_map(|g| g.1.clone()).collect();
    assert_eq!(kinds.len(), shader_graph::pluggable(Socket::Float).len());
    assert!(!kinds.contains(&Tile::Kind("bump")), "a surface direction is no number");

    let normal = tiles(&g, &input("normal"), "");
    assert!(!normal.iter().any(|g| g.1.contains(&Tile::Plain)), "a direction has no plain value");
    assert!(normal.iter().any(|g| g.1.contains(&Tile::Kind("bump"))));

    let add = tiles(&g, &For::Add((3.0, 4.0)), "");
    assert_eq!(add.iter().map(|g| g.1.len()).sum::<usize>(), shader_graph::addable().count());
    assert!(!names(&add).contains(&"here"));
}

#[test]
fn typing_leaves_the_tiles_whose_name_holds_it() {
    let g = graph();
    let noise = shader_graph::spec("noise").unwrap().kind;
    let word = super::node_name("noise");
    let found = tiles(&g, &input("coat"), &word.to_uppercase());
    assert_eq!(found, [("here", vec![Tile::Node("n".into())]), ("patterns", vec![Tile::Kind(noise)])]);
    assert!(tiles(&g, &input("coat"), "zzz").is_empty());
}

#[test]
fn arrows_walk_the_grid_over_the_groups_and_stop_at_its_ends() {
    // One tile, then five in rows of three and two, then two.
    let sizes = [1, 5, 2];
    let go = |from, way| step(&sizes, from, way);
    assert_eq!([go(0, Way::Left), go(0, Way::Up), go(0, Way::Down)], [0, 0, 1]);
    assert_eq!([go(3, Way::Down), go(3, Way::Up), go(2, Way::Down)], [5, 0, 5], "the last of a shorter row");
    assert_eq!([go(5, Way::Down), go(5, Way::Up), go(5, Way::Right)], [7, 2, 6]);
    assert_eq!([go(7, Way::Down), go(7, Way::Right)], [7, 7]);
    let lines: Vec<_> = (0..8).map(|k| line_of(&sizes, k)).collect();
    assert_eq!(lines, [0, 1, 1, 1, 2, 2, 3, 3]);
}

#[test]
fn picking_what_is_there_already_writes_nothing() {
    let g = graph();
    assert_eq!(edit_of(&g, &input("roughness"), &Tile::Kind("noise")), None);
    assert_eq!(edit_of(&g, &input("coat"), &Tile::Plain), None);
    let off = Edit::Unlink { to: "bsdf".into(), input: "roughness".into() };
    assert_eq!(edit_of(&g, &input("roughness"), &Tile::Plain), Some(off));
}

#[test]
fn every_kind_has_a_sample_and_an_icon_that_ships() {
    let g = samples();
    for kind in shader_graph::addable() {
        assert_eq!(g.nodes.iter().filter(|n| n.kind == kind).count(), 1, "{kind}");
        assert!(crate::assets::ships(&crate::ui::icon_path(&glyph(kind))), "{kind}");
    }
    for icon in ["unlink", "trash", "node-value"] {
        assert!(crate::assets::ships(&crate::ui::icon_path(icon)), "{icon}");
    }
    let mix = g.nodes.iter().find(|n| n.kind == "mix").unwrap();
    assert!(!mix.links.is_empty(), "a mix shows something mixed");
}

#[test]
fn every_word_of_the_picker_is_there_in_every_language() {
    let keys = ["plain", "here", "change", "disconnect", "remove", "show"];
    let named = ["disconnect.tip", "remove.tip", "remove.shared", "remove.bumps", "remove.bumpsShared"];
    for code in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        let c = crate::i18n::Catalog::new(code, None);
        for k in keys {
            let key = format!("shader.pick.{k}");
            assert_ne!(c.text(&key, &[]), key, "{code}");
        }
        for k in named {
            let line = c.text(&format!("shader.pick.{k}"), &[("name", "Waves 2".into()), ("n", 3.into())]);
            assert!(line.contains("Waves 2") && !line.contains('{'), "{code} {k}: {line}");
        }
    }
}

fn material_now(r: &mut Rig) -> serde_json::Value {
    material::entry(Some(&r.doc()), MATERIAL).unwrap()
}

fn fed(r: &mut Rig, key: &str) -> Option<String> {
    r.graph().principled().unwrap().links.get(key).cloned()
}

fn press(name: &str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name.to_string().leak()).unwrap_or_else(|| panic!("{name} is drawn")).center();
    cx.simulate_click(at, Default::default());
    cx.run_until_parked();
}

/// Enter down and up, buttons act on the second.
fn enter(r: &mut Rig) {
    r.keys("enter");
    let keystroke = gpui::Keystroke::parse("enter").unwrap();
    r.cx.simulate_event(gpui::KeyUpEvent { keystroke });
    r.redraw();
}

/// The panel on the material above.
fn panel(app: &mut TestAppContext) -> Option<Rig<'_>> {
    let mut r = rig(app)?;
    r.open(doc());
    r.run("workspace-render");
    r.show_panel();
    r.cx.simulate_resize(gpui::size(px(1600.), px(2400.)));
    r.redraw();
    Some(r)
}

#[gpui::test]
fn each_pick_from_the_panel_is_one_step_and_undo_takes_it_back(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    let before = r.doc();
    for (row, tile) in [
        ("baseColor", "sp-tile-voronoi"),
        ("baseColor", "sp-tile-node-n"),
        ("roughness", "sp-tile-plain"),
        ("roughness", "sp-tile-wave"),
        ("roughness", "sp-disconnect"),
        ("roughness", "sp-remove"),
    ] {
        press(&format!("rd-plug-{row}"), r.cx);
        assert!(r.picker(), "{row} opens it");
        assert_eq!(r.doc(), before, "opening writes nothing");
        press(tile, r.cx);
        r.redraw();
        assert!(!r.picker(), "{tile} closes it");
        let g = r.graph();
        let feeds = fed(&mut r, row).and_then(|id| g.node(&id).cloned());
        match tile {
            "sp-tile-voronoi" => assert_eq!(feeds.unwrap().kind, "voronoi"),
            "sp-tile-node-n" => assert_eq!((feeds.unwrap().id.as_str(), g.nodes.len()), ("n", 4)),
            "sp-tile-wave" => {
                let new = feeds.unwrap();
                assert_eq!((new.kind.as_str(), new.params.get("scale")), ("wave", Some(&json!(7.25))));
                assert!(g.node("n").is_some(), "it still feeds the other input");
            }
            "sp-remove" => {
                assert!(feeds.is_none() && g.nodes.len() == 2, "the wave fed only the noise");
                assert!(fed(&mut r, "metallic").is_none());
                assert_eq!(material_now(&mut r)["roughness"], json!(0.35), "the plain value is back");
            }
            _ => assert!(feeds.is_none() && g.node("n").is_some(), "{tile} keeps the node"),
        }
        r.undo();
        assert_eq!(r.doc(), before, "{tile} is one step");
    }
}

#[gpui::test]
fn the_keys_search_walk_and_pick_and_the_row_has_the_focus_again(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    press("rd-plug-baseColor", r.cx);
    r.keys("escape");
    assert!(!r.picker());
    let before = r.doc();
    enter(&mut r);
    assert!(r.picker(), "the socket has the focus, so Enter opens it again");
    r.cx.simulate_input(&super::node_name("voronoi"));
    r.redraw();
    enter(&mut r);
    assert!(!r.picker());
    let src = fed(&mut r, "baseColor").unwrap();
    assert_eq!(r.graph().node(&src).unwrap().kind, "voronoi");
    r.undo();
    assert_eq!(r.doc(), before);
    enter(&mut r);
    assert!(r.picker(), "after a pick the row has the focus too");
    r.keys("down");
    r.keys("right");
    enter(&mut r);
    assert_eq!(fed(&mut r, "baseColor").as_deref(), Some("n"), "the second node already there");
}

#[gpui::test]
fn leaving_the_panel_by_key_closes_the_picker(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    let before = r.doc();
    for f6 in [true, false] {
        press("rd-plug-baseColor", r.cx);
        assert!(r.picker());
        match f6 {
            true => r.keys("f6"),
            false => r.run("go-menubar"),
        }
        r.redraw();
        assert!(!r.picker(), "F6: {f6}");
        assert_eq!(r.doc(), before, "F6: {f6}");
    }
}

#[gpui::test]
fn a_press_beside_the_picker_only_closes_it(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    let before = r.doc();
    press("rd-plug-baseColor", r.cx);
    press("rd-unplug-roughness", r.cx);
    assert!(!r.picker());
    assert_eq!(r.doc(), before);
    press("rd-unplug-roughness", r.cx);
    assert!(fed(&mut r, "roughness").is_none());
}

#[gpui::test]
fn the_pointer_on_a_tile_tries_it_on_the_picture_and_leaving_writes_nothing(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    let before = r.doc();
    let m = material_now(&mut r);
    let trial = |r: &mut Rig| r.cx.update(|_, cx| super::trial(&m, cx));
    press("rd-plug-baseColor", r.cx);
    r.cx.simulate_mouse_move(point(px(300.), px(300.)), None, Default::default());
    assert_eq!(trial(&mut r), None);
    let tile = r.cx.debug_bounds("sp-tile-voronoi").unwrap();
    r.cx.simulate_mouse_move(tile.center(), None, Default::default());
    r.redraw();
    let tried = trial(&mut r).expect("the tile is tried");
    let g = Graph::of_material(&tried);
    assert_eq!(g.source_of("baseColor").unwrap().kind, "voronoi");
    r.cx.simulate_mouse_move(point(px(300.), px(300.)), None, Default::default());
    r.redraw();
    assert_eq!(trial(&mut r), None);
    r.keys("escape");
    assert_eq!(r.doc(), before);
    let dirty = r.cx.update(|_, cx| r.vp.read(cx).can_undo());
    assert!(!dirty, "nothing to undo");
}

#[gpui::test]
fn show_in_nodes_opens_the_editor_on_the_node(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    press("rd-plug-roughness", r.cx);
    press("sp-show", r.cx);
    r.redraw();
    let e = r.ed();
    assert_eq!((e.material.as_deref(), e.selected), (Some(MATERIAL), vec!["n".to_string()]));
}

#[gpui::test]
fn a_click_on_a_socket_asks_what_to_plug_in_and_keeps_its_wire(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open(doc());
    r.show_editor();
    let before = r.doc();
    for key in ["roughness", "baseColor"] {
        let at = layout::input_socket(r.graph().principled().unwrap(), key).unwrap();
        let at = r.at(at);
        r.down(at);
        r.up(at);
        assert!(r.picker(), "{key}");
        assert_eq!(r.doc(), before, "{key}");
        // Searched for, as the tile may lie below the list's edge.
        r.cx.simulate_input(&super::node_name("brushed"));
        r.redraw();
        press("sp-tile-brushed", r.cx);
        r.redraw();
        let src = fed(&mut r, key).unwrap();
        assert_eq!(r.graph().node(&src).unwrap().kind, "brushed");
        assert_eq!(r.ed().selected, [src]);
        r.undo();
        assert_eq!(r.doc(), before, "{key} is one step");
    }
}

#[gpui::test]
fn a_wire_let_go_over_nothing_gets_a_node_on_its_end(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open(doc());
    r.show_editor();
    let before = r.doc();
    let free = (-150.0, 380.0);
    let drop = r.at(free);
    let from = r.output("noise");
    let into = layout::input_socket(r.graph().principled().unwrap(), "baseColor").unwrap();
    let into = r.at(into);
    for (start, end) in [(from, End::From("n".into())), (into, End::Into("bsdf".into(), "baseColor".into()))] {
        r.down(start);
        r.held(drop);
        r.up(drop);
        assert!(r.picker(), "{end:?}");
        let hangs = r.cx.update(|_, cx| super::loose(cx)).unwrap();
        assert_eq!(hangs.0, end);
        r.cx.simulate_input(&super::node_name("mix"));
        r.redraw();
        press("sp-tile-mix", r.cx);
        r.redraw();
        let g = r.graph();
        let mix = g.nodes.iter().find(|n| n.kind == "mix").unwrap();
        match end {
            End::From(_) => assert!(mix.links.values().any(|f| f == "n")),
            End::Into(..) => assert_eq!(fed(&mut r, "baseColor").as_ref(), Some(&mix.id)),
        }
        r.undo();
        assert_eq!(r.doc(), before);
        r.down(start);
        r.held(drop);
        r.up(drop);
        r.keys("escape");
        assert_eq!((r.picker(), r.doc() == before), (false, true), "Esc leaves no node");
    }
    // Pulled off an input that was fed, the wire is only taken out.
    let fed_at = layout::input_socket(r.graph().principled().unwrap(), "roughness").unwrap();
    let fed_at = r.at(fed_at);
    r.down(fed_at);
    r.held(drop);
    r.up(drop);
    assert!(!r.picker() && fed(&mut r, "roughness").is_none());
}

#[gpui::test]
fn the_picker_closes_with_what_it_was_opened_for(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    press("rd-plug-roughness", r.cx);
    assert!(r.picker());
    r.run("render-tab-camera");
    r.redraw();
    assert!(!r.picker(), "the panel went away");
    r.show_panel();
    press("rd-plug-roughness", r.cx);
    r.open(doc());
    assert!(!r.picker(), "another document");
}

fn click_input(r: &mut Rig, id: &str, key: &str) {
    let at = layout::input_socket(r.graph().node(id).unwrap(), key).unwrap();
    let at = r.at(at);
    r.click(at);
}

#[gpui::test]
fn the_wire_into_the_surface_cannot_lose_the_material_and_a_click_plugs_it_back(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open(doc());
    r.show_editor();
    let before = r.doc();
    click_input(&mut r, "out", "surface");
    assert!(r.cx.debug_bounds("sp-remove").is_none(), "the material node cannot be removed");
    assert_eq!((r.picker(), r.doc() == before), (true, true));
    r.keys("escape");

    let at = layout::input_socket(r.graph().node("out").unwrap(), "surface").unwrap();
    let at = r.at(at);
    r.drag(at, at + point(px(-37.), px(61.)));
    let g = r.graph();
    assert_eq!((g.nodes.len(), g.node("out").unwrap().links.len()), (4, 0));
    click_input(&mut r, "out", "surface");
    press("sp-tile-node-bsdf", r.cx);
    r.redraw();
    let links = |g: Graph| {
        let mut l = g.links();
        l.sort();
        l
    };
    assert_eq!(links(r.graph()), links(graph()));
}

#[gpui::test]
fn a_wire_let_go_off_an_unfed_input_offers_only_what_can_feed_it(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open(doc());
    r.show_editor();
    let at = layout::input_socket(r.graph().principled().unwrap(), "coat").unwrap();
    let at = r.at(at);
    let free = r.at((-150.0, 380.0));
    r.drag(at, free);
    assert!(r.picker() && r.cx.debug_bounds("sp-tile-plain").is_none());
    enter(&mut r);
    assert_eq!(fed(&mut r, "coat").as_deref(), Some("w"), "Enter takes the first tile");
}

fn in_view(r: &mut Rig, tile: &Tile) -> bool {
    let list = r.cx.debug_bounds("sp-list").unwrap();
    let b = r.cx.debug_bounds(format!("sp-tile-{}", tile.key()).leak()).unwrap();
    b.top() >= list.top() - px(0.5) && b.bottom() <= list.bottom() + px(0.5)
}

#[gpui::test]
fn the_picker_opens_with_the_plugged_kind_in_view(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    for kind in ["noise", "fresnel", "edge", "occlusion", "mix", "math"] {
        let mut d = doc();
        let plug = Edit::Plug { kind: kind.into(), to: "bsdf".into(), input: "baseColor".into() };
        shader_graph::apply(&mut d, MATERIAL, &plug).unwrap();
        r.open(d);
        r.show_panel();
        press("rd-plug-baseColor", r.cx);
        r.redraw();
        assert!(in_view(&mut r, &Tile::Kind(shader_graph::spec(kind).unwrap().kind)), "{kind}");
        r.keys("escape");
    }
}

#[gpui::test]
fn the_tile_the_arrows_reach_is_always_in_view(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    press("rd-plug-baseColor", r.cx);
    let vp = r.vp.clone();
    let mut seen = vec![];
    for key in ["down", "up"] {
        for _ in 0..20 {
            let (all, active) =
                r.cx.update(|_, cx| (super::listed(&vp, cx).unwrap().2, super::now(cx).unwrap().active));
            let tile = all.into_iter().flat_map(|g| g.1).nth(active).unwrap();
            assert!(in_view(&mut r, &tile), "{key} to {tile:?}");
            seen.push(active);
            r.keys(key);
        }
    }
    assert!(seen.iter().max() > Some(&12), "{seen:?}");
    assert_eq!(seen.last(), Some(&0));
}

#[gpui::test]
fn a_click_on_a_fed_socket_keeps_the_redo_history(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open(doc());
    r.show_editor();
    let vp = r.vp.clone();
    let off = Edit::Unlink { to: "n".into(), input: "w".into() };
    r.cx.update(|_, cx| super::shader_editor::edit(&vp, MATERIAL, off, None, cx));
    r.undo();
    let before = r.doc();
    click_input(&mut r, "bsdf", "roughness");
    assert!(r.picker());
    r.keys("escape");
    assert_eq!(r.doc(), before);
    assert!(r.cx.update(|_, cx| r.vp.read(cx).can_redo()));
}

#[gpui::test]
fn a_wire_comes_off_its_input_once_the_pointer_has_moved(app: &mut TestAppContext) {
    let Some(mut r) = rig(app) else { return };
    r.open(doc());
    r.show_editor();
    let before = r.doc();
    let at = layout::input_socket(r.graph().principled().unwrap(), "roughness").unwrap();
    let at = r.at(at);
    r.down(at);
    r.held(at + point(px(-1.), px(2.)));
    assert_eq!(r.doc(), before, "still a click");
    r.held(at + point(px(-17.), px(44.)));
    assert_eq!(fed(&mut r, "roughness"), None);
    r.held(at + point(px(-1.), px(1.)));
    r.up(at + point(px(-1.), px(1.)));
    assert_eq!((r.picker(), r.doc() == before), (true, true), "brought back it is a click again");
    r.keys("escape");
    // The release may be the first the editor hears of the move.
    r.down(at);
    r.up(at + point(px(-37.), px(91.)));
    assert_eq!((r.picker(), fed(&mut r, "roughness")), (false, None));
    r.undo();
    assert_eq!(r.doc(), before, "one step");
}

#[gpui::test]
fn a_picture_is_picked_from_the_panel_and_its_file_is_asked_for_there(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    assert_eq!(glyph("picture"), "refImage");
    let group = |g: &Graph| {
        let all = tiles(g, &input("baseColor"), "");
        all.iter().find(|(_, of)| of.contains(&Tile::Kind("picture"))).map(|(name, _)| *name)
    };
    assert_eq!(group(&r.graph()), Some("patterns"));
    press("rd-plug-baseColor", r.cx);
    r.cx.simulate_input(&super::node_name("picture"));
    r.redraw();
    press("sp-tile-picture", r.cx);
    r.redraw();
    let src = fed(&mut r, "baseColor").unwrap();
    assert_eq!(r.graph().source_node(&src).unwrap().kind, "picture");
    assert!(r.cx.debug_bounds("rd-sub-baseColor-image").is_some(), "the row that picks its file");
    r.redraw();
    for section in ["rd-sec-coat", "rd-sec-film"] {
        assert!(r.cx.debug_bounds(section).is_some(), "{section}");
    }
}

#[gpui::test]
fn the_sources_that_read_edges_go_in_and_out_like_the_others(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    let before = r.doc();
    let edges = tiles(&graph(), &input("roughness"), "").into_iter().find(|g| g.0 == "edges").unwrap().1;
    assert_eq!(edges, ["fresnel", "edge", "occlusion"].map(|k| Tile::Kind(shader_graph::spec(k).unwrap().kind)));
    for (kind, tile, row) in [
        ("edge", "sp-tile-edge", "rd-sub-roughness-width"),
        ("occlusion", "sp-tile-occlusion", "rd-sub-roughness-reach"),
    ] {
        assert_eq!(glyph(kind), format!("node-{kind}"), "an icon of its own");
        assert!(samples().nodes.iter().any(|n| n.kind == kind), "{kind} has a picture");
        for away in ["sp-disconnect", "sp-remove"] {
            press("rd-plug-roughness", r.cx);
            r.cx.simulate_input(&super::node_name(kind));
            r.redraw();
            press(tile, r.cx);
            r.redraw();
            let src = fed(&mut r, "roughness").unwrap();
            assert_eq!(r.graph().source_node(&src).unwrap().kind, kind);
            let control = row.replace("rd-sub-", "rd-row-");
            assert!(r.cx.debug_bounds(control.leak()).is_some(), "{kind} shows its settings");
            press("rd-plug-roughness", r.cx);
            press(away, r.cx);
            r.redraw();
            assert_eq!(fed(&mut r, "roughness"), None, "{kind} {away}");
            assert_eq!(r.graph().nodes.iter().any(|n| n.kind == kind), away == "sp-disconnect", "{kind} {away}");
            r.undo();
            r.undo();
            assert_eq!(r.doc(), before, "{kind} {away} is one step, as is plugging it in");
        }
    }
}

#[gpui::test]
fn a_choice_of_a_plugged_source_is_picked_from_a_list(app: &mut TestAppContext) {
    let Some(mut r) = panel(app) else { return };
    press("rd-plug-roughness", r.cx);
    r.cx.simulate_input(&super::node_name("math"));
    r.redraw();
    press("sp-tile-math", r.cx);
    r.redraw();
    press("rd-sub-roughness-op", r.cx);
    r.redraw();
    let list = crate::ui::look::child_id(&"rd-sub-roughness-op".into(), 1);
    press(&crate::ui::look::child_id(&list, 2).to_string(), r.cx);
    r.redraw();
    let src = fed(&mut r, "roughness").unwrap();
    assert_eq!(r.graph().source_node(&src).unwrap().choice("op"), "multiply");
}

#[test]
fn no_word_of_a_tile_name_is_wider_than_its_tile() {
    // The test platform's own letters are all one width.
    let letters = std::sync::Arc::new(gpui_wgpu::CosmicTextSystem::new("Space Grotesk"));
    let mut app = TestAppContext::build_with_text_system(gpui::TestDispatcher::new(0), None, letters);
    app.update(crate::theme::fonts::register);
    let cx = app.add_empty_window();
    let wide = |word: &str, cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            let run = gpui::TextRun {
                len: word.len(),
                font: gpui::font(crate::theme::UI_FONT),
                color: Default::default(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window.text_system().shape_line(word.to_string().into(), px(FS_11), &[run], None).width
        })
    };
    let mut cut = vec![];
    // Japanese and Chinese wrap between any two letters.
    for lang in ["en", "de", "es", "fr"] {
        crate::i18n::speak(lang);
        for kind in shader_graph::addable() {
            for word in super::node_name(kind).split([' ', '-']) {
                let w = wide(word, cx);
                if w > px(NAME_W) {
                    cut.push(format!("{lang} {word} {w:?}"));
                }
            }
        }
    }
    crate::i18n::speak("en");
    assert!(cut.is_empty(), "{NAME_W}: {cut:?}");
}
