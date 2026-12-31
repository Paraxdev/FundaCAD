use super::keymap::{apply, conflicts, resolve, Problem, UserKey};
use super::keys::{table, Combo, Ctx, PRIMARY};
use super::{live, predicate, summary};

fn user(id: &str, key: &str) -> UserKey {
    UserKey { id: id.into(), key: key.into(), shift: false, ctrl: false }
}

fn combo(text: &str) -> Combo {
    Combo::parse(text).unwrap()
}

#[test]
fn combos_read_and_write_as_fundacad_1_shows_them() {
    let (shift_h, plus) = (format!("{PRIMARY}shift-h"), format!("{PRIMARY}+"));
    let cases = [
        ("Ctrl+Shift+H", Combo::new("h", true, true), "Ctrl+Shift+H", shift_h.as_str()),
        ("home", Combo::new("home", false, false), "Home", "home"),
        ("Left", Combo::new("arrowleft", false, false), "Left", "left"),
        ("shift+F6", Combo::new("f6", true, false), "Shift+F6", "shift-f6"),
        ("Ctrl++", Combo::new("+", false, true), "Ctrl++", plus.as_str()),
        ("?", Combo::new("?", false, false), "?", "?"),
        ("Esc", Combo::new("escape", false, false), "Escape", "escape"),
    ];
    for (text, parsed, shown, stroke) in cases {
        let c = Combo::parse(text).unwrap();
        assert_eq!((&c, c.to_string().as_str(), c.keystroke().as_str()), (&parsed, shown, stroke), "{text}");
        assert_eq!(Combo::parse(&c.to_string()).unwrap(), c, "{text} round trip");
    }
}

#[test]
fn combos_refuse_alt_unknown_keys_and_modifiers() {
    assert_eq!(Combo::parse("Alt+K"), Err("Alt is read by the tools, pick a key without it".into()));
    assert_eq!(Combo::parse("Ctrl+F13"), Err("Ctrl+F13 is not a key".into()));
    assert_eq!(Combo::parse("Hyper+K"), Err("hyper is not a modifier".into()));
    assert_eq!(Combo::parse("Ctrl+F12").unwrap(), Combo::new("f12", false, true));
}

#[test]
fn the_shipped_table_has_no_clash_and_fixed_rows_first() {
    let rows = table();
    assert_eq!(conflicts(&rows), Vec::<(usize, usize)>::new());
    let fixed = rows.iter().take_while(|r| r.fixed).count();
    assert_eq!(fixed, 17);
    let redo: Vec<String> =
        rows.iter().filter(|r| r.action == "redo").map(|r| r.combo.clone().unwrap().to_string()).collect();
    assert_eq!(redo, vec!["Ctrl+Y", "Ctrl+Shift+Z"], "the menu shows the first, Ctrl+Y as FundaCAD 1");
    assert!(rows[fixed..].iter().all(|r| !r.fixed));
    let sketch = rows.iter().find(|r| r.action == "sketch").unwrap();
    assert_eq!(sketch.id, "sketch|model|S");
}

#[test]
fn no_user_keys_leave_the_table_as_it_is() {
    assert_eq!(apply(table(), &[]), (table(), vec![]));
}

#[test]
fn one_user_key_moves_its_row_first_and_wins_a_clash() {
    let (rows, problems) = apply(table(), &[user("extrude|model|E", "Shift+J")]);
    let first = &rows[0];
    assert_eq!((first.action, first.combo.clone()), ("extrude", Some(combo("Shift+J"))));
    assert_eq!(rows.len(), table().len());
    assert_eq!(problems, vec![]);

    let (rows, problems) = apply(table(), &[user("extrude|model|E", "T")]);
    assert_eq!(rows[0].combo, Some(combo("T")));
    // T is the sketch Trim key, a different context, so it is no clash.
    assert_eq!(problems, vec![]);

    let (rows, problems) = apply(table(), &[user("extrude|model|E", "F")]);
    assert_eq!(problems, vec![]);
    assert_eq!(resolve(&rows, &combo("F"), false).map(|r| r.action), Some("extrude"));
    let fillet = rows.iter().find(|r| r.action == "fillet").unwrap();
    assert_eq!(fillet.combo, None, "the shipped row that had F is unbound, so no clash is left to warn of");
}

#[test]
fn two_user_keys_on_one_key_clash_and_a_fixed_row_keeps_its_key() {
    let keys = [user("extrude|model|E", "J"), user("fillet|model|F", "J")];
    let (rows, problems) = apply(table(), &keys);
    assert_eq!(problems, vec![Problem::Conflict { key: "J".into(), first: "Extrude", second: "Fillet" }]);
    assert_eq!(resolve(&rows, &combo("J"), false).map(|r| r.action), Some("extrude"));

    let (rows, problems) = apply(table(), &[user("sketch|model|S", "Shift+H")]);
    assert_eq!(problems, vec![]);
    assert_eq!(rows.iter().find(|r| r.action == "show-all-bodies").unwrap().combo, None);
    assert_eq!(rows.iter().find(|r| r.action == "hide-selected").unwrap().combo, Some(combo("H")));
}

#[test]
fn fundacad_1_entries_keep_their_modifiers() {
    let read: Vec<UserKey> = serde_json::from_str(
        r#"[{"id": "extrude|model|E", "key": "j", "ctrl": true, "shift": true}, {"id": "fillet|model|F", "key": "g"}]"#,
    )
    .unwrap();
    assert_eq!(read[0], UserKey { id: "extrude|model|E".into(), key: "j".into(), shift: true, ctrl: true });
    let (rows, problems) = apply(table(), &read);
    assert_eq!(problems, vec![]);
    let got: Vec<_> = rows.iter().take(2).map(|r| (r.action, r.combo.clone())).collect();
    assert_eq!(got, vec![("extrude", Some(combo("Ctrl+Shift+J"))), ("fillet", Some(combo("G")))]);
    assert_eq!(serde_json::to_string(&user("a|model|Q", "Ctrl+Q")).unwrap(), r#"{"id":"a|model|Q","key":"Ctrl+Q"}"#);
}

#[test]
fn keys_the_app_holds_outside_the_table_are_refused() {
    let held = ["Tab", "Ctrl+`", "Ctrl+=", "Ctrl++", "Ctrl+-", "Ctrl+0", "Ctrl+Shift+1", "Ctrl+Shift+2", "?"];
    let keys: Vec<UserKey> = held.iter().map(|k| user("move|model|M", k)).collect();
    let (rows, problems) = apply(table(), &keys);
    let by: Vec<(String, &str)> = problems
        .iter()
        .map(|p| match p {
            Problem::Reserved { key, by, .. } => (key.clone(), *by),
            other => panic!("{other:?}"),
        })
        .collect();
    let want = [
        ("Tab", "Box select filter"),
        ("Ctrl+`", "Console"),
        ("Ctrl+=", "Interface size"),
        ("Ctrl++", "Interface size"),
        ("Ctrl+-", "Interface size"),
        ("Ctrl+0", "Interface size"),
        ("Ctrl+Shift+1", "Items"),
        ("Ctrl+Shift+2", "History"),
        ("?", "Shortcut help"),
    ];
    assert_eq!(by, want.iter().map(|(k, b)| (k.to_string(), *b)).collect::<Vec<_>>());
    assert_eq!(rows, table(), "no refused key moved a row");
    let (_, problems) = apply(table(), &[user("move|model|M", "Ctrl+9")]);
    assert_eq!(problems, vec![]);
}

#[test]
fn single_key_shortcuts_off_leaves_only_ctrl_and_named_keys() {
    let rows = table();
    let of = |action: &str| rows.iter().find(|r| r.action == action).unwrap();
    let cases = [
        ("sketch", false),
        ("show-all-bodies", false),
        ("shortcut-help", false),
        ("save", true),
        ("front", true),
        ("fit", true),
        ("escape", true),
        ("region-next", true),
        ("next-face", true),
    ];
    for (action, kept) in cases {
        assert_eq!(live(of(action), false), kept, "{action}");
        assert!(live(of(action), true), "{action}");
    }
}

#[test]
fn many_user_keys_report_each_problem_and_apply_the_rest() {
    let keys = [
        user("measure|model|I", ""),
        user("nothing|model|Q", "Q"),
        user("undo|global|Ctrl+Z", "Ctrl+U"),
        user("move|model|M", "Ctrl+S"),
        user("fillet|model|F", "Alt+F"),
        user("chamfer|model|B", "Shift+B"),
    ];
    let (rows, problems) = apply(table(), &keys);
    assert_eq!(
        problems,
        vec![
            Problem::Unknown { id: "nothing|model|Q".into() },
            Problem::Reserved { id: "undo|global|Ctrl+Z".into(), key: "Ctrl+Z".into(), by: "Undo" },
            Problem::Reserved { id: "move|model|M".into(), key: "Ctrl+S".into(), by: "Save" },
            Problem::Unreadable {
                id: "fillet|model|F".into(),
                why: "Alt is read by the tools, pick a key without it".into()
            },
        ]
    );
    let changed: Vec<_> = rows.iter().take(2).map(|r| (r.action, r.combo.clone())).collect();
    assert_eq!(changed, vec![("chamfer", Some(combo("Shift+B"))), ("measure", None)]);
    assert_eq!(resolve(&rows, &combo("I"), false).map(|r| r.action), None);
    assert_eq!(resolve(&rows, &combo("M"), false).map(|r| r.action), Some("move"));
}

#[test]
fn a_key_resolves_by_context() {
    let rows = table();
    assert_eq!(resolve(&rows, &combo("S"), false).map(|r| r.action), Some("sketch"));
    assert_eq!(resolve(&rows, &combo("L"), true).map(|r| r.action), Some("line"));
    assert_eq!(resolve(&rows, &combo("T"), false).map(|r| r.action), None);
    assert_eq!(resolve(&rows, &combo("Ctrl+Z"), true).map(|r| r.action), Some("undo"));
}

#[test]
fn ctrl_shift_digits_fold_the_items_and_history_cards_in_both_workspaces() {
    let rows = table();
    let got: Vec<_> = ["Ctrl+Shift+1", "Ctrl+Shift+2", "Ctrl+1", "Ctrl+Shift+3"]
        .iter()
        .map(|k| {
            let c = combo(k);
            let hit = |sketching| resolve(&rows, &c, sketching).map(|r| (r.action, r.fixed, predicate(r)));
            (c.keystroke(), hit(false), hit(true))
        })
        .collect();
    let global = |a| Some((a, true, "Workspace && !Modal".to_string()));
    let front = Some(("front", false, "Workspace && !Modal".to_string()));
    assert_eq!(
        got,
        vec![
            (format!("{PRIMARY}shift-1"), global("toggle-items"), global("toggle-items")),
            (format!("{PRIMARY}shift-2"), global("toggle-history"), global("toggle-history")),
            (format!("{PRIMARY}1"), front.clone(), front),
            (format!("{PRIMARY}shift-3"), None, None),
        ]
    );
}

#[test]
fn bare_keys_wait_for_text_fields_and_every_key_for_overlays() {
    let rows = table();
    let of = |action: &str, ctx: Ctx| predicate(rows.iter().find(|r| r.action == action && r.context == ctx).unwrap());
    assert_eq!(of("sketch", Ctx::Model), "Model && !Input && !TypesAhead && !Modal");
    assert_eq!(of("line", Ctx::Sketch), "Sketch && !Input && !TypesAhead && !Modal");
    assert_eq!(of("save", Ctx::Global), "Workspace && !Modal");
    assert_eq!(of("palette", Ctx::Global), "Workspace && !Modal");
    assert_eq!(of("front", Ctx::Global), "Workspace && !Modal");
    assert_eq!(of("boolean-subtract", Ctx::Model), "Model && !Input && !Modal");
    assert_eq!(of("show-all-bodies", Ctx::Model), "Model && !Input && !TypesAhead && !Modal");
    assert_eq!(of("view-step-up", Ctx::Global), "Workspace && !Input && !TypesAhead && !Modal");
    let down = "Workspace && !Input && !TypesAhead && !RegionMenubar && !Modal";
    assert_eq!(of("view-step-down", Ctx::Global), down, "Down opens the menu bar's menu");
    assert_eq!(of("view-step-down-fine", Ctx::Global), "Workspace && !Input && !TypesAhead && !Modal");
    assert_eq!(of("region-next", Ctx::Global), "Workspace && !Modal");
    assert_eq!(of("region-prev", Ctx::Global), "Workspace && !Modal");
    assert_eq!(of("go-menubar", Ctx::Global), "Workspace && !Modal");
    assert_eq!(of("escape", Ctx::Global), "Workspace && !Input && !Modal");
}

#[test]
fn a_moved_region_key_passes_a_field_unless_it_is_a_character() {
    let on = |key: &str| {
        let mut row = table().into_iter().find(|r| r.action == "region-next").unwrap();
        row.combo = Some(Combo::parse(key).unwrap());
        predicate(&row)
    };
    assert_eq!(on("Shift+F8"), "Workspace && !Modal");
    assert_eq!(on("Ctrl+J"), "Workspace && !Modal");
    assert_eq!(on("J"), "Workspace && !Input && !TypesAhead && !Modal");
    assert_eq!(on("Space"), "Workspace && !Input && !TypesAhead && !RegionMenubar && !Modal");
}

#[test]
fn the_problems_summary_names_the_first_and_counts_the_rest() {
    let unknown = |id: &str| Problem::Unknown { id: id.into() };
    assert_eq!(summary(&[]), None);
    assert_eq!(summary(&[unknown("a|model|Q")]), Some("No shortcut is called a|model|Q".into()));
    assert_eq!(
        summary(&[unknown("a|model|Q"), unknown("b|sketch|W"), unknown("c|global|E")]),
        Some("No shortcut is called a|model|Q, and 2 more".into())
    );
}

mod dispatch {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{AppContext as _, SharedString, TestAppContext};

    use super::super::{available, enabled, last, register, run, run_later, set_enabled, Group};
    use crate::overlay::{test_window, toasts};

    #[test]
    fn run_calls_the_handler_greys_a_disabled_one_and_toasts_a_missing_one() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = test_window(&mut app);
        let calls = Rc::new(Cell::new(0));
        let allowed = Rc::new(Cell::new(true));
        let (c, a) = (calls.clone(), allowed.clone());
        cx.update(|_, cx| {
            register(cx, "fit", "Fit View", Group::View, move |_, _| c.set(c.get() + 1));
            set_enabled(cx, "fit", move |_| a.get());
        });

        cx.update(|window, cx| run("fit", window, cx));
        assert_eq!((calls.get(), cx.update(|_, cx| enabled(cx, "fit"))), (1, true));

        allowed.set(false);
        cx.update(|window, cx| run("fit", window, cx));
        let ids = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| available(cx).iter().map(|c| c.id).collect::<Vec<_>>())
        };
        assert_eq!((calls.get(), cx.update(|_, cx| enabled(cx, "fit")), ids(cx)), (1, false, vec![]));

        allowed.set(true);
        assert_eq!(ids(cx), vec!["fit"]);
        assert_eq!(cx.update(|_, cx| toasts(cx)), Vec::<SharedString>::new());

        cx.update(|window, cx| run("chamfer", window, cx));
        cx.update(|window, cx| run("no-such-id", window, cx));
        assert_eq!(calls.get(), 1);
        assert_eq!(
            cx.update(|_, cx| toasts(cx)),
            vec![
                SharedString::from("Chamfer (bevel) is not in FundaCAD 2 yet"),
                "no-such-id is not in FundaCAD 2 yet".into()
            ]
        );
        assert!(cx.update(|_, cx| enabled(cx, "chamfer")), "a command this build lacks stays enabled");
    }

    #[test]
    fn a_second_register_replaces_the_handler_and_set_enabled_on_a_missing_id_does_nothing() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = test_window(&mut app);
        let hits = Rc::new(Cell::new((0, 0)));
        let (h1, h2) = (hits.clone(), hits.clone());
        cx.update(|_, cx| {
            register(cx, "top", "Top", Group::View, move |_, _| h1.set((h1.get().0 + 1, h1.get().1)));
            register(cx, "top", "Top View", Group::View, move |_, _| h2.set((h2.get().0, h2.get().1 + 1)));
            set_enabled(cx, "ghost", |_| false);
        });
        cx.update(|window, cx| run("top", window, cx));
        assert_eq!(hits.get(), (0, 1));
        let listed = cx.update(|_, cx| available(cx).iter().map(|c| (c.id, c.label.clone())).collect::<Vec<_>>());
        assert_eq!(listed, vec![("top", SharedString::from("Top View"))]);
        assert!(cx.update(|_, cx| enabled(cx, "ghost")));
    }

    #[test]
    fn repeat_keeps_the_last_model_command_and_skips_view_file_step_and_greyed_ones() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = test_window(&mut app);
        let allowed = Rc::new(Cell::new(true));
        let a = allowed.clone();
        cx.update(|_, cx| {
            register(cx, "fillet", "Fillet", Group::Tools, |_, _| {});
            register(cx, "chamfer", "Chamfer", Group::Tools, |_, _| {});
            register(cx, "fit", "Fit View", Group::View, |_, _| {});
            register(cx, "open", "Open", Group::File, |_, _| {});
            register(cx, "undo", "Undo", Group::Edit, |_, _| {});
            register(cx, "palette", "Palette", Group::Tools, |_, _| {});
            set_enabled(cx, "chamfer", move |_| a.get());
        });
        let last = |cx: &mut gpui::VisualTestContext| cx.update(|_, cx| last(cx));
        assert_eq!(last(cx), None);

        cx.update(|window, cx| run("fillet", window, cx));
        assert_eq!(last(cx), Some("fillet"));
        for id in ["fit", "open", "undo", "palette", "no-such-id"] {
            cx.update(|window, cx| run(id, window, cx));
        }
        assert_eq!(last(cx), Some("fillet"));

        allowed.set(false);
        cx.update(|window, cx| run("chamfer", window, cx));
        assert_eq!(last(cx), Some("fillet"));
        allowed.set(true);
        cx.update(|window, cx| run("chamfer", window, cx));
        assert_eq!(last(cx), Some("chamfer"));
    }

    struct Host(u32);

    #[test]
    fn a_command_run_later_from_inside_its_owners_update_updates_the_owner_after() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = test_window(&mut app);
        let host = cx.update(|_, cx| cx.new(|_| Host(0)));
        let weak = host.downgrade();
        cx.update(|_, cx| {
            register(cx, "insert-document", "Insert Document", Group::File, move |_, cx| {
                weak.update(cx, |h, _| h.0 += 1).expect("the host is not being updated when its command runs");
            });
        });
        cx.update(|window, cx| host.update(cx, |_, cx| run_later("insert-document", window, cx)));
        assert_eq!(cx.update(|_, cx| host.read(cx).0), 1);
    }
}

#[test]
fn every_shortcut_label_has_a_line_that_reads_as_it_does_in_english() {
    let en = crate::i18n::Catalog::english();
    let text = |key: &str, args: &[(&str, crate::i18n::Arg)]| en.text(key, args);
    let labels = table().into_iter().map(|r| r.label).chain(super::keys::RESERVED.iter().map(|r| r.1));
    for label in labels {
        assert_eq!(super::keys::said(label, &text).as_deref(), Some(label), "{label}");
    }
}
