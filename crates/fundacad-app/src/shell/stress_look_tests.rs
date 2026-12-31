//! The Colour map select and the Bands switch under the legend, worked by keyboard with every shortcut bound.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    div, prelude::*, Context, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Render, TestAppContext, VisualTestContext,
    Window,
};
use serde_json::json;

use super::model::{FaceSet, Setup, SupportKind};
use super::{verdict, view, Step, StressPanel};
use crate::commands;
use crate::i18n::Label;
use crate::viewport::stress_overlay::colouring::{Colouring, Ramp};
use crate::viewport::Viewport;

/// The panel under the root the shell gives it, where the shortcuts live.
struct Host(Entity<StressPanel>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().key_context(commands::key_context(cx)).on_action(commands::on_run).child(self.0.clone())
    }
}

fn key(cx: &mut VisualTestContext, name: &'static str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let mut keystroke = Keystroke::parse(name).unwrap();
    if name.chars().count() == 1 {
        keystroke.key_char = Some(name.into());
    }
    cx.simulate_event(KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false });
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

type Ran = Rc<RefCell<Vec<&'static str>>>;

/// Results with a legend up, the first Tab stop being its Colour map, and the shortcuts that ran.
fn results(app: &mut TestAppContext) -> (Entity<StressPanel>, Ran, &mut VisualTestContext) {
    let ran = Ran::default();
    let log = ran.clone();
    app.update(move |cx| {
        gpui_kit::init(cx);
        crate::ui::reach::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        crate::theme::kit::bind(cx);
        commands::bind(cx);
        for id in ["undo", "rectangle", "view-step-up", "view-step-down", "fit"] {
            let log = log.clone();
            commands::register(cx, id, Label::Key("common.cancel"), commands::Group::Edit, move |_, _| {
                log.borrow_mut().push(id)
            });
        }
    });
    let mut made = None;
    let (_, cx) = app.add_window_view(|window, cx| {
        let v = cx.new(|_| Viewport::new());
        let panel = cx.new(|cx| StressPanel::new(v, window, cx));
        made = Some(panel.clone());
        gpui_kit::base::Root::new(cx.new(|_| Host(panel)), window, cx)
    });
    let panel = made.unwrap();
    cx.update(|window, cx| {
        window.activate_window();
        panel.update(cx, |p, cx| {
            let reply = json!({"body": "body1", "surface": {
                "positions": [5, 7, 0, 35, 47, 2, 5, 47, 1], "indices": [0, 1, 2], "vonMises": [3, 8, 13],
            }});
            p.open = true;
            p.setup = Some(Setup::new(Some("body1".into())));
            p.step = Step::Results;
            p.result =
                Some(verdict::format_result(&Default::default(), crate::shell::view_controls::units::unit(), &[]));
            p.drawn = view::Drawn::from_reply(reply.as_object().unwrap());
            cx.notify();
        })
    });
    cx.run_until_parked();
    (panel, ran, cx)
}

#[test]
fn the_look_rows_change_the_colours_by_keyboard_and_are_kept() {
    let mut app = TestAppContext::single();
    let (panel, _, cx) = results(&mut app);
    let colours = |cx: &mut VisualTestContext| cx.update(|_, cx| panel.read(cx).drawn.mesh().unwrap().colors[0]);
    let perceptual = colours(cx);

    key(cx, "tab");
    key(cx, "enter");
    key(cx, "down");
    key(cx, "enter");
    assert_eq!(Colouring::saved(), Colouring { ramp: Ramp::Rainbow, bands: false });
    let rainbow = colours(cx);
    assert_ne!(rainbow, perceptual);

    key(cx, "tab");
    key(cx, "space");
    assert_eq!(Colouring::saved(), Colouring { ramp: Ramp::Rainbow, bands: true });
    assert_ne!(colours(cx), rainbow);
}

#[test]
fn the_colour_map_keeps_the_keys_it_answers_from_the_shortcuts() {
    let mut app = TestAppContext::single();
    let (_, ran, cx) = results(&mut app);
    key(cx, "tab");
    for (keys, want) in [
        (&["enter", "r", "enter"][..], Ramp::Rainbow),
        (&["enter", "home", "enter"], Ramp::Perceptual),
        (&["down", "end", "up", "enter"], Ramp::Rainbow),
        (&["g", "enter"], Ramp::Greyscale),
    ] {
        for k in keys {
            key(cx, k);
        }
        assert_eq!((Colouring::saved().ramp, ran.borrow().as_slice()), (want, &[][..]), "{keys:?}");
    }
    key(cx, "ctrl-z");
    assert_eq!(*ran.borrow(), ["undo"], "a chord passes the closed select");
    key(cx, "tab");
    key(cx, "r");
    assert_eq!(*ran.borrow(), ["undo", "rectangle"], "off the select the letter is a shortcut again");
}

#[test]
fn escape_closes_the_colour_map_list_before_the_panel() {
    let mut app = TestAppContext::single();
    let (panel, _, cx) = results(&mut app);
    let open = |cx: &mut VisualTestContext| cx.update(|_, cx| panel.read(cx).open);
    key(cx, "tab");
    key(cx, "enter");
    key(cx, "end");
    key(cx, "escape");
    assert!(open(cx));
    assert_eq!(Colouring::saved().ramp, Ramp::Perceptual);
    key(cx, "escape");
    assert!(!open(cx));
}

#[test]
fn the_shortcuts_work_again_once_the_panel_closes_with_bands_focused() {
    let mut app = TestAppContext::single();
    let Some((_, viewport, cx)) = crate::shell::test_app::open(&mut app, None) else { return };
    let panel = cx.update(|_, cx| cx.global::<super::Panel>().0.clone());
    cx.update(|_, cx| {
        panel.update(cx, |p, cx| {
            let reply = json!({"body": "body1", "surface": {
                "positions": [5, 7, 0, 35, 47, 2, 5, 47, 1], "indices": [0, 1, 2], "vonMises": [3, 8, 13],
            }});
            p.open = true;
            p.setup = Some(Setup::new(Some("body1".into())));
            p.step = Step::Results;
            p.result =
                Some(verdict::format_result(&Default::default(), crate::shell::view_controls::units::unit(), &[]));
            p.drawn = view::Drawn::from_reply(reply.as_object().unwrap());
            cx.notify();
        })
    });
    cx.run_until_parked();
    let bands = cx.debug_bounds("stress-bands").expect("the switch is drawn").center();
    cx.simulate_click(bands, gpui::Modifiers::none());
    cx.run_until_parked();
    key(cx, "escape");
    assert!(!cx.update(|_, cx| panel.read(cx).open));
    key(cx, "r");
    assert!(cx.update(|_, cx| viewport.read(cx).picking_plane()), "R asks for a plane");
}

#[test]
fn tab_on_an_open_color_map_list_closes_it_and_moves_on() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = results(&mut app);
    key(cx, "tab");
    let map = cx.update(|window, cx| window.focused(cx));
    key(cx, "enter");
    assert!(cx.update(|_, cx| crate::ui::select::is_open(cx)));
    key(cx, "tab");
    assert_ne!(cx.update(|window, cx| window.focused(cx)), map);
    assert!(!cx.update(|_, cx| crate::ui::select::is_open(cx)));
}

#[test]
fn the_setup_buttons_stay_inside_the_panel_in_any_language() {
    let mut app = crate::shell::test_app::with_real_letters();
    let (panel, _, cx) = results(&mut app);
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(1400.)));
    cx.update(|_, cx| {
        panel.update(cx, |p, cx| {
            p.step = Step::Setup;
            cx.notify()
        })
    });
    for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::speak(lang);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let mut at = |name| cx.debug_bounds(name).expect(name);
        let panel = at("stress-run");
        for row in [["stress-place-support-1", "stress-set-support-1"], ["stress-place-load-1", "stress-set-load-1"]] {
            let [place, set] = row.map(&mut at);
            for b in [place, set] {
                assert!(b.left() >= panel.left() && b.right() <= panel.right(), "{lang} {row:?}: {b:?} in {panel:?}");
            }
            assert!(!place.intersects(&set), "{lang} {row:?}");
        }
        for (button, icon) in [("stress-place-load-1", "icon-datumPoint"), ("stress-set-load-1", "icon-select-all")] {
            let (b, i) = (at(button), at(icon));
            assert_eq!(b.intersect(&i), i, "{lang} {button} holds its icon");
        }
    }
}

#[test]
fn the_result_buttons_stay_inside_the_panel_in_any_language() {
    let mut app = crate::shell::test_app::with_real_letters();
    let (panel, _, cx) = results(&mut app);
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(1400.)));
    cx.update(|_, cx| {
        panel.update(cx, |p, cx| {
            let reply = json!({"body": "body1", "surface": {
                "positions": [5, 7, 0, 35, 47, 2, 5, 47, 1], "indices": [0, 1, 2], "vonMises": [3, 8, 13],
                "displacement": [0.1, 0, 0, 0, 0.3, 0, 0, 0, 0.2],
            }});
            p.drawn = view::Drawn::from_reply(reply.as_object().unwrap());
            // Run with another setup, so the results are stale and offer to run again.
            p.ran = Some(super::Ran { setup: Setup::new(None), model: super::model_of(None) });
            cx.notify();
        })
    });
    let names = ["stress-animate", "stress-true-scale", "stress-probe", "stress-rerun"];
    let mut bad = vec![];
    for playing in [false, true] {
        cx.update(|_, cx| panel.update(cx, |p, cx| p.set_animate(playing, cx)));
        for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
            crate::i18n::speak(lang);
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let card = cx.debug_bounds("stress-panel").expect("panel");
            let drawn = names.map(|n| cx.debug_bounds(n).unwrap_or_else(|| panic!("{lang} {n} not drawn")));
            for (i, b) in drawn.iter().enumerate() {
                let inner = gpui::px(crate::theme::S_4 - 0.5);
                if b.left() < card.left() + inner || b.right() > card.right() - inner {
                    bad.push(format!("{lang} {} {b:?} in {card:?}", names[i]));
                }
                if drawn[i + 1..].iter().any(|o| o.intersects(b)) {
                    bad.push(format!("{lang} {} lies on another", names[i]));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn the_row_under_the_pointer_lights_its_faces_and_the_hint_names_what_is_missing() {
    let mut app = TestAppContext::single();
    let (panel, _, cx) = results(&mut app);
    cx.update(|_, cx| {
        panel.update(cx, |p, cx| {
            let body = fundacad_client::Body {
                id: "body1".into(),
                positions: vec![0., 0., 0., 1., 0., 0., 1., 1., 0.],
                indices: vec![0, 1, 2],
                face_ids: vec![0],
                ..Default::default()
            };
            p.viewport.update(cx, |v, _| v.show_only(std::sync::Arc::new(body)));
            let mut s = Setup::new(Some("body1".into()));
            let face = json!({"by": "nearest", "point": [0.7, 0.3, 0]});
            s.supports[0].faces = FaceSet::of_selectors(vec![face]);
            p.setup = Some(s);
            p.step = Step::Setup;
            cx.notify();
        })
    });
    cx.run_until_parked();
    let lit = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| panel.read(cx).viewport.read(cx).stress_lit().map(|l| (l.triangles.len(), l.color)))
    };
    let over = |cx: &mut VisualTestContext, name: &'static str| {
        let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} not drawn")).center();
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        cx.run_until_parked();
    };
    assert_eq!(lit(cx), None);
    over(cx, "stress-support-1");
    assert_eq!(lit(cx), Some((1, SupportKind::Fixed.color())));
    over(cx, "stress-load-1");
    assert_eq!(lit(cx), None, "the load has no faces yet");
    over(cx, "stress-support-1");
    let hint = |cx: &mut VisualTestContext| cx.update(|_, cx| panel.read(cx).hint());
    assert_eq!(hint(cx), "The load has no faces yet, place it on the body or use selected faces.");
    let setup = cx.update(|_, cx| panel.read(cx).setup.clone());
    cx.update(|_, cx| {
        panel.update(cx, |p, cx| {
            p.loaded = Some(json!({}));
            p.load(cx);
        })
    });
    assert_eq!(lit(cx), None, "the setup an undo brings back has no faces");
    cx.update(|_, cx| {
        panel.update(cx, |p, cx| {
            p.setup = setup;
            p.sync_lit(cx);
        })
    });
    assert!(lit(cx).is_some());
    cx.update(|_, cx| panel.update(cx, |p, cx| p.close(cx)));
    assert_eq!(lit(cx), None);
}
