use std::prelude::v1::test;

use gpui::{point, px, AppContext as _, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::*;
use crate::viewport::material::{own_finish, LIBRARY_KEY};

fn entry(id: &str, name: &str, color: &str) -> Value {
    json!({"id": id, "name": name, "color": color, "roughness": 0.3})
}

fn library_node(params: Value) -> Node {
    let g = json!({"nodes": [{"id": "l", "type": LIBRARY, "params": params}, {"id": "o", "type": "output"}],
                   "output": "o"});
    Graph::of_json(&g).unwrap().node("l").unwrap().clone()
}

#[test]
fn the_row_names_the_material_and_warns_once_the_original_is_gone() {
    let lib = [entry("paint", "Yellow paint", "#e0b020")];
    let row = |params: Value| name_row(&library_node(params), &lib);
    let kept = entry("old", "Old paint", "#102030");
    assert_eq!((row(json!({})).warns, row(json!({})).note), (false, None));
    let held = row(json!({"material": "paint", "last": kept}));
    assert_eq!((held.text.as_str(), held.warns, held.note), ("Yellow paint", false, None));
    let gone = row(json!({"material": "old", "last": kept}));
    assert_eq!((gone.text.as_str(), gone.warns), ("Old paint", true));
    assert!(gone.note.unwrap().contains("Old paint"));
    let missing = row(json!({"material": "nowhere"}));
    assert!(missing.warns && missing.note.unwrap().contains("nowhere"));
    let built_in = row(json!({"material": "m-gold"}));
    assert_eq!((built_in.text.as_str(), built_in.warns), ("Gold", false));
}

#[test]
fn mixing_in_puts_what_was_there_on_a_and_the_other_on_b() {
    let own = own_finish(&entry("m", "M", "#ff0000")).unwrap();
    let lib = [entry("paint", "Paint", "#0000ff"), entry("dust", "Dust", "#00ff00")];
    let mut g = Graph::implicit();
    assert!(made_of(&g).is_none() && uses_own(&g) && sides("m", &g, &own, &lib).is_empty());
    mix_in(&mut g, "paint").unwrap();
    let seen = sides("m", &g, &own, &lib);
    let seen: Vec<_> = seen.iter().map(|s| (s.key, s.node.kind.as_str(), s.look.base_color)).collect();
    assert_eq!(seen, [("a", PRINCIPLED, 0xff0000), ("b", LIBRARY, 0x0000ff)]);
    assert!(uses_own(&g));
    mix_in(&mut g, "dust").unwrap();
    let kinds: Vec<_> = sides("m", &g, &own, &lib).iter().map(|s| (s.key, s.node.kind.clone())).collect();
    assert_eq!(kinds, [("a", MIX_MATERIALS.to_string()), ("b", LIBRARY.to_string())]);
    let places: std::collections::HashSet<_> = g.nodes.iter().map(|n| (n.pos.0 as i32, n.pos.1 as i32)).collect();
    assert_eq!(places.len(), g.nodes.len(), "no node lies on another");
}

#[test]
fn the_fields_go_when_the_surface_takes_only_other_materials() {
    let g = |links: Value| {
        let nodes = json!([
            {"id": "p", "type": PRINCIPLED},
            {"id": "l", "type": LIBRARY, "params": {"material": "paint"}},
            {"id": "x", "type": MIX_MATERIALS, "in": links},
            {"id": "o", "type": "output", "in": {"surface": "x"}}
        ]);
        Graph::of_json(&json!({"nodes": nodes, "output": "o"})).unwrap()
    };
    assert!(!uses_own(&g(json!({"a": "l", "b": "l"}))));
    assert!(uses_own(&g(json!({"a": "l", "b": "p"}))));
    assert!(!uses_own(&g(json!({"a": "x", "b": "x"}))), "a stored loop ends");
}

struct Rig<'a> {
    cx: &'a mut VisualTestContext,
    vp: Entity<Viewport>,
}

fn rig(app: &mut TestAppContext, library: Value) -> Option<Rig<'_>> {
    if fundacad_client::WorkerCommand::locate().is_err() {
        eprintln!("skipped: no fundacad-engine to open a document in");
        return None;
    }
    app.executor().allow_parking();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::settings::init(cx);
        crate::i18n::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        crate::prefs::install(cx);
        crate::commands::bind(cx);
        crate::diag::init(cx);
        crate::home::init(cx, false);
        crate::files::set_startup(cx, None);
        cx.set_global(shader_editor::Editor { hide_previews: true, ..Default::default() });
    });
    let vp = app.new(|_| Viewport::new());
    let shown = vp.clone();
    let (_, cx) = app.add_window_view(|window, cx| {
        crate::shell::Shell::new(shown, crate::document::Document::named("parts".into()), window, cx)
    });
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut d = crate::files::new_document();
    d.insert(LIBRARY_KEY.into(), library);
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| {
            v.open_doc(d, cx).unwrap();
            v.ignore_builds();
        })
    });
    let mut r = Rig { cx, vp };
    r.redraw();
    for command in ["workspace-render", "render-tab-material"] {
        r.cx.update(|window, cx| crate::commands::run(command, window, cx));
        r.redraw();
    }
    Some(r)
}

impl Rig<'_> {
    fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    fn pick(&mut self, id: &str) {
        let id = id.to_string();
        self.cx.update(|_, cx| mat_library::set_picks(mat_library::only(&id), cx));
        self.redraw();
        self.redraw();
    }
    fn shows(&mut self, name: &'static str) -> bool {
        self.cx.debug_bounds(name).is_some()
    }
    fn click(&mut self, name: &'static str) {
        let at = self.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} drawn")).center();
        self.cx.simulate_click(at, Modifiers::default());
        self.redraw();
    }
    fn keys(&mut self, keys: &[&str]) {
        self.cx.simulate_keystrokes(&keys.join(" "));
        self.redraw();
    }
    fn graph(&mut self, id: &str) -> Graph {
        let vp = self.vp.clone();
        self.cx.update(|_, cx| shader_graph::of_doc(vp.read(cx).doc(), id).unwrap())
    }
}

#[test]
fn a_material_is_mixed_from_the_panel_in_one_undo_step_and_its_parts_open() {
    let mut app = TestAppContext::single();
    let lib = json!([entry("steel", "Steel", "#8f959b"), entry("paint", "Paint", "#e0b020")]);
    let Some(mut r) = rig(&mut app, lib) else { return };
    r.pick("steel");
    assert!(!r.shows("rd-part-open-a"));
    r.click("rd-mat-mix");
    assert!(r.cx.read(overlay::menu_open));
    r.click("menu-Paint");
    let g = r.graph("steel");
    let library = g.nodes.iter().find(|n| n.kind == LIBRARY).expect("the picked material came in");
    assert_eq!(library.text("material"), Some("paint"), "the only other one is offered");
    assert!(r.shows("rd-part-open-a") && r.shows("rd-part-change-b") && !r.shows("rd-part-change-a"));
    r.click("rd-part-open-b");
    assert_eq!(r.cx.read(|cx| mat_library::picks(cx).keys.clone()), ["paint"]);
    // Steel is made with paint now, so paint cannot take it.
    r.click("rd-mat-mix");
    r.click("menu-Steel");
    assert!(made_of(&r.graph("paint")).is_none());
    assert!(r.cx.read(overlay::notice).is_some(), "told why");
    let vp = r.vp.clone();
    r.cx.update(|_, cx| vp.update(cx, |v, cx| v.undo(cx)));
    r.redraw();
    assert!(made_of(&r.graph("steel")).is_none(), "one undo takes the whole mix back");
}

#[test]
fn a_library_longer_than_the_menu_is_offered_in_parts() {
    let mut app = TestAppContext::single();
    let lib: Vec<Value> = (0..30).map(|i| entry(&format!("m{i:02}"), &format!("Paint {i:02}"), "#123456")).collect();
    let Some(mut r) = rig(&mut app, json!(lib)) else { return };
    r.pick("m04");
    let vp = r.vp.clone();
    let got = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let put = got.clone();
    r.cx.update(|window, cx| {
        menu(&vp, "m04", point(px(700.), px(90.)), move |id, _| *put.borrow_mut() = id.into(), window, cx)
    });
    r.redraw();
    r.keys(&["down", "down", "right", "down", "enter"]);
    let got = got.borrow().clone();
    assert!(["m13", "m14"].contains(&got.as_str()), "the second part starts past the first twelve: {got}");
}

#[test]
fn the_keys_pick_from_the_menu_the_mix_chip_opens() {
    let mut app = TestAppContext::single();
    let lib = json!([entry("steel", "Steel", "#8f959b"), entry("paint", "Paint", "#e0b020")]);
    let Some(mut r) = rig(&mut app, lib) else { return };
    r.pick("steel");
    r.click("rd-mat-mix");
    r.keys(&["down", "enter"]);
    assert!(!r.cx.read(overlay::menu_open));
    assert!(made_of(&r.graph("steel")).is_some());
}

#[test]
fn two_drags_of_the_amount_undo_one_at_a_time() {
    let mut app = TestAppContext::single();
    let lib = json!([entry("steel", "Steel", "#8f959b"), entry("paint", "Paint", "#e0b020")]);
    let Some(mut r) = rig(&mut app, lib) else { return };
    r.pick("steel");
    r.click("rd-mat-mix");
    r.click("menu-Paint");
    let amount = |r: &mut Rig| {
        r.graph("steel").nodes.iter().find(|n| n.kind == MIX_MATERIALS).map(|n| n.number("t", 0.5)).unwrap()
    };
    let drag = |r: &mut Rig, to: f32| {
        let b = r.cx.debug_bounds("rd-mat-mix-amount").expect("the amount's slider");
        let at = |f: f32| point(b.origin.x + b.size.width * f, b.center().y);
        r.cx.simulate_mouse_down(at(0.5), MouseButton::Left, Modifiers::default());
        for f in [0.5 + (to - 0.5) * 0.5, to] {
            r.cx.simulate_mouse_move(at(f), MouseButton::Left, Modifiers::default());
        }
        r.cx.simulate_mouse_up(at(to), MouseButton::Left, Modifiers::default());
        r.redraw();
    };
    let undo = |r: &mut Rig| {
        let vp = r.vp.clone();
        r.cx.update(|_, cx| vp.update(cx, |v, cx| v.undo(cx)));
        r.redraw();
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.02;
    drag(&mut r, 0.8);
    drag(&mut r, 0.2);
    assert!(near(amount(&mut r), 0.2));
    undo(&mut r);
    assert!(near(amount(&mut r), 0.8), "the first drag stays: {}", amount(&mut r));
    undo(&mut r);
    assert!(near(amount(&mut r), 0.5), "a whole drag is one step");
}

#[test]
fn a_sides_name_has_the_row_above_its_buttons_to_itself() {
    let mut app = TestAppContext::single();
    let lib = json!([entry("steel", "Steel", "#8f959b"), entry("paint", "Chipped paint on steel", "#e0b020")]);
    let Some(mut r) = rig(&mut app, lib) else { return };
    r.pick("steel");
    r.click("rd-mat-mix");
    r.click("menu-Chipped paint on steel");
    let mut at = |name| r.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} drawn"));
    let (name, change, open) = (at("rd-part-name-b"), at("rd-part-change-b"), at("rd-part-open-b"));
    assert!(name.bottom() <= change.top() && name.bottom() <= open.top(), "{name:?} {change:?} {open:?}");
    assert!(name.size.width > change.size.width + open.size.width, "{name:?}");
}

#[test]
fn a_mix_leaves_the_groups_where_they_are() {
    let mut g = crate::viewport::shader_graph::Graph::implicit();
    let noise = g.add("noise", (-700.0, 40.0)).unwrap();
    g.group(std::slice::from_ref(&noise));
    let before = g.clone();
    super::mix_in(&mut g, "steel").unwrap();
    let moved = |id: &str| before.node(id).unwrap().pos != g.node(id).unwrap().pos;
    let ids: Vec<&str> = before.nodes.iter().map(|n| n.id.as_str()).filter(|id| moved(id)).collect();
    assert_eq!(ids, [g.output.as_str()], "only the output makes room");
    assert!(!g.overlapping());
}
