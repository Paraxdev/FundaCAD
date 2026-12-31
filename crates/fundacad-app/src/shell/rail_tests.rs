use super::{fit, press_inside, Fit, Foot};

#[test]
fn the_foot_toggles_read_their_own_state_and_measure_is_no_toggle() {
    let isolate = Foot { isolate: true, section: false };
    assert_eq!(["Isolate", "Section View", "Measure"].map(|l| isolate.on(l)), [Some(true), Some(false), None]);
    let section = Foot { isolate: false, section: true };
    assert_eq!(["Isolate", "Section View", "Measure"].map(|l| section.on(l)), [Some(false), Some(true), None]);
    assert_eq!(Foot::default().on("Sketch"), None);
}

#[test]
fn the_rail_compacts_before_it_scrolls() {
    // Search and 19 entries over the Construction foot.
    let at = |h| fit(h, 20, 0, 1);
    assert_eq!(at(1000.), Fit { compact: false, scrolls: false });
    assert_eq!(at(800.), Fit { compact: true, scrolls: false });
    assert_eq!(at(640.), Fit { compact: true, scrolls: true });
}

#[test]
fn group_gaps_count_toward_the_fit() {
    // The sketch rail: Exit Sketching and 17 tools split by 3 gaps.
    assert_eq!(fit(915., 18, 0, 1), Fit { compact: false, scrolls: false });
    assert!(fit(915., 18, 3, 1).compact, "the gaps tip it to compact");
    assert_eq!(fit(760., 18, 3, 1), Fit { compact: true, scrolls: false });
    assert!(fit(710., 18, 3, 1).scrolls);
}

#[test]
fn a_press_counts_inside_only_on_the_rail_or_a_drawn_tile() {
    use gpui::{bounds, point, px, size};
    let rail = Some(bounds(point(px(0.), px(0.)), size(px(60.), px(600.))));
    // A two column flyout whose second column is one tile, the space under it is empty.
    let tiles = [
        bounds(point(px(70.), px(100.)), size(px(120.), px(44.))),
        bounds(point(px(70.), px(150.)), size(px(120.), px(44.))),
        bounds(point(px(204.), px(100.)), size(px(110.), px(44.))),
    ];
    let at = |x: f32, y: f32| press_inside(rail, tiles, point(px(x), px(y)));
    assert!(at(20., 500.), "the rail");
    assert!(at(100., 120.) && at(250., 120.), "a tile");
    assert!(at(100., 147.), "the gap between two tiles");
    assert!(!at(250., 170.), "the empty space under the short column");
    assert!(!at(400., 120.), "the view");
}

/// Esc is bound to the escape command and GPUI runs a binding before any key listener, so a capture_key_down never
/// hears a bound Esc. The flyout listens with a keystroke interceptor, which runs ahead of the keymap.
#[test]
fn a_bound_escape_reaches_an_interceptor_but_not_a_key_listener() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{actions, div, prelude::*, FocusHandle, KeyBinding, TestAppContext};

    actions!(rail_esc_test, [Cancel]);
    struct View {
        focus: FocusHandle,
        log: Rc<RefCell<Vec<&'static str>>>,
    }
    impl Render for View {
        fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let (a, k) = (self.log.clone(), self.log.clone());
            div()
                .size_full()
                .track_focus(&self.focus)
                .key_context("Workspace")
                .on_action(move |_: &Cancel, _, _| a.borrow_mut().push("binding"))
                .capture_key_down(move |_, _, _| k.borrow_mut().push("listener"))
        }
    }

    let mut app = TestAppContext::single();
    let log = Rc::new(RefCell::new(Vec::new()));
    let l = log.clone();
    let (view, cx) = app.add_window_view(|_, cx| View { focus: cx.focus_handle(), log: l });
    cx.update(|window, cx| {
        cx.bind_keys([KeyBinding::new("escape", Cancel, Some("Workspace"))]);
        let focus = view.read(cx).focus.clone();
        window.focus(&focus, cx);
    });
    cx.simulate_keystrokes("escape");
    assert_eq!(*log.borrow(), ["binding"], "the binding takes it and the listener never runs");

    log.borrow_mut().clear();
    let i = log.clone();
    let _closes = cx.update(|_, cx| {
        cx.intercept_keystrokes(move |e, _, cx| {
            if e.keystroke.key == "escape" {
                i.borrow_mut().push("interceptor");
                cx.stop_propagation();
            }
        })
    });
    cx.simulate_keystrokes("escape");
    assert_eq!(log.borrow().first(), Some(&"interceptor"));
    assert!(!log.borrow().contains(&"binding"), "a flyout that closes keeps Esc from the command");
}

mod model {
    use super::super::model::*;

    fn press(g: &str, variants: bool) -> HoldEvent {
        HoldEvent::Press { group: g.into(), variants }
    }

    #[test]
    fn the_rail_mode_follows_sketch_then_tool_then_selection() {
        assert_eq!(mode(true, true, true), Mode::Sketch);
        assert_eq!(mode(false, true, true), Mode::Running);
        assert_eq!(mode(false, false, true), Mode::Selection);
        assert_eq!(mode(false, false, false), Mode::Model);
    }

    #[test]
    fn a_click_runs_the_face_and_a_hold_opens_then_picks() {
        let (s, e) = hold_step(&Hold::Idle, press("p", true));
        assert_eq!(e, Effect::None);
        assert_eq!(hold_step(&s, HoldEvent::Release { over: None }), (Hold::Idle, Effect::RunDefault("p".into())));
        let (open, e) = hold_step(&s, HoldEvent::Hold);
        assert_eq!(e, Effect::Open("p".into()));
        let over = Some(("p".into(), "primitive-sphere".into()));
        assert_eq!(
            hold_step(&open, HoldEvent::Release { over }),
            (Hold::Idle, Effect::Pick { group: "p".into(), action: "primitive-sphere".into() })
        );
        assert_eq!(hold_step(&open, HoldEvent::Release { over: None }), (Hold::Idle, Effect::Close));
    }

    #[test]
    fn a_cancel_drops_a_press_quietly_and_closes_an_open_flyout() {
        let (pressing, _) = hold_step(&Hold::Idle, press("p", true));
        assert_eq!(hold_step(&pressing, HoldEvent::Cancel), (Hold::Idle, Effect::None));
        let (open, _) = hold_step(&pressing, HoldEvent::Hold);
        assert_eq!(hold_step(&open, HoldEvent::Cancel), (Hold::Idle, Effect::Close));
    }

    #[test]
    fn a_category_never_opens_from_a_hold_and_a_press_elsewhere_closes() {
        let (s, _) = hold_step(&Hold::Idle, press("c", false));
        assert_eq!(hold_step(&s, HoldEvent::Hold).1, Effect::None);
        let open = Hold::Open { group: "c".into() };
        assert_eq!(hold_step(&open, press("d", true)).1, Effect::Close);
        assert_eq!(
            hold_step(&Hold::Idle, HoldEvent::ContextMenu { group: "p".into(), variants: true }).1,
            Effect::Open("p".into())
        );
        assert_eq!(hold_step(&Hold::Idle, HoldEvent::Release { over: None }), (Hold::Idle, Effect::None));
    }

    #[test]
    fn a_press_on_the_face_that_owns_the_open_flyout_closes_it_and_still_runs() {
        let (open, _) = hold_step(&Hold::Idle, HoldEvent::ContextMenu { group: "p".into(), variants: true });
        let (s, e) = hold_step(&open, press("p", true));
        assert_eq!(e, Effect::Close);
        assert_eq!(hold_step(&s, HoldEvent::Release { over: None }), (Hold::Idle, Effect::RunDefault("p".into())));
    }

    #[test]
    fn a_hover_opened_flyout_closes_after_the_grace_and_a_pressed_one_stays() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let (left, close) = hover_step(true, false, None, t0);
        assert_eq!((left, close), (Some(t0), false), "leaving starts the clock");
        assert!(!hover_step(true, false, left, ms(150)).1, "a diagonal run to the flyout is inside the grace");
        assert_eq!(hover_step(true, true, left, ms(200)), (None, false), "reaching the flyout stops the clock");
        assert!(hover_step(true, false, left, ms(260)).1, "off both past the grace closes");
        assert_eq!(hover_step(false, false, None, ms(5000)), (None, false), "a pressed flyout stays");
        assert_eq!(hover_step(false, false, Some(t0), ms(5000)), (None, false));
    }

    #[test]
    fn escape_closes_any_flyout_but_lets_a_hover_one_and_a_field_keep_the_key() {
        assert_eq!(escape(true, false, false), (true, true), "a pressed flyout eats Esc");
        assert_eq!(escape(true, true, false), (true, false), "a hover flyout closes, the tool still hears Esc");
        assert_eq!(escape(true, false, true), (true, false), "a focused field still gets its Esc");
        assert_eq!(escape(false, false, false), (false, false));
    }

    #[test]
    fn a_flyout_is_one_column_unless_the_window_is_too_short() {
        let modify = [3, 3, 5];
        assert_eq!(pack(&modify, flyout_rows(900.)), vec![vec![(0, 0, 3), (1, 0, 3), (2, 0, 5)]]);
        let short = flyout_rows(2. * FLYOUT_CARD + 8. * flyout_row());
        assert_eq!(short, 8);
        let cols = pack(&modify, short);
        assert_eq!(cols, vec![vec![(0, 0, 3), (1, 0, 3)], vec![(2, 0, 5)]], "a card moves whole to the next column");
        assert_eq!(pack(&[7], 3), vec![vec![(0, 0, 3)], vec![(0, 3, 6)], vec![(0, 6, 7)]], "a card too tall is cut");
        assert_eq!(flyout_rows(10.), 1);
        assert_eq!(pack(&[2, 2], 1), vec![vec![(0, 0, 1)], vec![(0, 1, 2)], vec![(1, 0, 1)], vec![(1, 1, 2)]]);
    }

    #[test]
    fn the_cards_split_at_the_gaps() {
        let none = |_: &str| None;
        let rail = model_rail(&none);
        let modify = find(&rail, "Modify").unwrap();
        let sizes: Vec<usize> = cards(&modify.items).iter().map(|c| c.len()).collect();
        assert_eq!(sizes, [3, 3, 5]);
        let mut tools = Vec::new();
        leaves(&modify.items, &mut tools);
        assert!(tools.windows(3).any(|s| s == ["offset-face", "fill-surface", "thicken"]));
        assert!(tools.iter().any(|id| id == "emboss"));
    }

    #[test]
    fn the_part_rail_is_sketch_then_seven_categories() {
        let none = |_: &str| None;
        let rail = model_rail(&none);
        let keys: Vec<&str> = rail.iter().map(|e| e.key().as_ref()).collect();
        assert_eq!(keys, ["sketch", "Create", "Modify", "Combine", "Transform", "Assemble", "Inspect", "Insert"]);
        assert!(rail[1..].iter().all(|e| matches!(e, Entry::Family(f) if f.style == Style::Category)));
    }

    fn leaves(entries: &[Entry], out: &mut Vec<String>) {
        for e in entries {
            match e {
                Entry::Tool(t) => out.push(t.action.to_string()),
                Entry::Family(f) => leaves(&f.items, out),
                Entry::Gap(_) => {}
            }
        }
    }

    #[test]
    fn every_ribbon_tool_is_reachable_from_the_rail_once() {
        let none = |_: &str| None;
        let mut on_rail = Vec::new();
        leaves(&model_rail(&none), &mut on_rail);
        let mut want: Vec<String> = crate::ribbon::MODEL
            .iter()
            .flat_map(crate::ribbon::leaves)
            .map(|t| t.action.to_string())
            .chain(["sketch".to_string()])
            .collect();
        let n = on_rail.len();
        on_rail.sort();
        on_rail.dedup();
        assert_eq!(on_rail.len(), n, "no tool twice");
        want.sort();
        assert_eq!(on_rail, want);
        for id in ["fam:primitive", "fam:plane", "fam:axis", "fam:surfaces", "fam:pattern", "fam:analyze", "fam:light"]
        {
            assert_eq!(find(&model_rail(&none), id).map(|f| f.style), Some(Style::Variants), "{id}");
        }
    }

    #[test]
    fn a_tool_left_out_takes_its_gap_with_it() {
        let none = |_: &str| None;
        let gone = ["boolean-union", "boolean-subtract", "boolean-intersect", "zebra", "curvature"];
        let rail = without(model_rail(&none), &|a| gone.contains(&a));
        let combine = find(&rail, "Combine").unwrap();
        assert!(combine.items.iter().all(|e| !matches!(e, Entry::Gap(_))), "no leading gap");
        let rail = without(model_rail(&none), &|a| a.starts_with("print") || a == "materials");
        let inspect = find(&rail, "Inspect").unwrap();
        assert!(!matches!(inspect.items.last(), Some(Entry::Gap(_))), "no trailing gap");
        let rail = without(model_rail(&none), &|a| a.starts_with("insert-"));
        let insert = find(&rail, "Insert").unwrap();
        let keys: Vec<&str> = insert.items.iter().map(|e| e.key().as_ref()).collect();
        assert_eq!(keys.iter().filter(|k| k.starts_with("gap:")).count(), 1, "two gaps in a row fold into one");
    }

    #[test]
    fn the_gears_family_holds_its_tools_and_goes_with_them() {
        let none = |_: &str| None;
        let actions = |rail: &[Entry]| -> Option<Vec<String>> {
            let family = find(rail, "fam:gears")?;
            Some(
                family
                    .items
                    .iter()
                    .filter_map(|e| if let Entry::Tool(t) = e { Some(t.action.to_string()) } else { None })
                    .collect(),
            )
        };
        let tools = ["gear", "belt-pulley", "printed-bearing"];
        assert_eq!(actions(&model_rail(&none)).unwrap(), tools);
        assert_eq!(actions(&without(model_rail(&none), &|a| a == "gear")).unwrap(), tools[1..]);
        assert_eq!(actions(&without(model_rail(&none), &|a| tools.contains(&a))), None);
    }

    #[test]
    fn primitive_is_one_variants_family_inside_create() {
        let none = |_: &str| None;
        let rail = model_rail(&none);
        assert_eq!(rail[0].key().as_ref(), "sketch");
        let p = find(&rail, "fam:primitive").expect("primitive family");
        assert_eq!(p.style, Style::Variants);
        assert!(p.items.len() >= 4);
        assert_eq!(face_of(p, None, |_| true).map(|t| t.action.as_ref()), Some("primitive-box"));
        assert_eq!(face_of(p, Some("primitive-torus"), |_| true).map(|t| t.action.as_ref()), Some("primitive-torus"));
        assert_eq!(family_of(&rail, "primitive-sphere").map(|f| f.id.as_ref()), Some("fam:primitive"));
    }

    #[test]
    fn the_selection_offers_follow_its_winning_kind() {
        let edges = Counts { edge: 2, face: 1, ..Default::default() };
        assert_eq!(offers(edges), vec!["fillet", "chamfer", "pipe", "fill-surface"]);
        let bodies = Counts { body: 2, ..Default::default() };
        let o = offers(bodies);
        assert_eq!(&o[..2], &["fillet", "chamfer"]);
        assert!(o.contains(&"boolean-union"));
        assert!(!offers(Counts { body: 1, ..Default::default() }).contains(&"boolean-union"));
        assert!(offers(Counts::default()).is_empty());
        assert!(offers(Counts { face: 1, ..Default::default() }).contains(&"presspull"));
    }
}

#[test]
fn the_print_tile_holds_the_printing_commands_and_hides_without_them() {
    use super::model::{print_family, Entry};
    let hint = |_: &str| None;
    assert!(print_family(&[("save", "Save".into())], "Print".into(), &hint).is_none());
    let built = [("printers", "Printers…".into()), ("send-to-printer", "Send to Printer…".into())];
    let f = print_family(&built, "Print".into(), &hint).unwrap();
    let actions: Vec<&str> = f.items.iter().map(|e| e.key().as_ref()).collect();
    assert_eq!(actions, ["send-to-printer", "printers"]);
    assert!(matches!(&f.items[0], Entry::Tool(t) if t.label == "Send to Printer…" && t.glyph == "printing/print"));
}
