use gpui::{AppContext as _, Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;

use super::{BRANCH, MESSAGE};
use crate::home::versions::{branch_names, live_summary, Summary};
use crate::shell::Shell;
use crate::viewport::Viewport;

fn doc(width: i64) -> fundacad_client::Doc {
    let mut d = crate::files::new_document();
    d.insert("features".into(), json!([{ "id": "f1", "type": "box", "width": width, "depth": 5, "height": 5 }]));
    d
}

struct Win<'a> {
    vp: Entity<Viewport>,
    shell: Entity<Shell>,
    cx: &'a mut VisualTestContext,
    _files: Entity<crate::files::Files>,
}

impl Win<'_> {
    fn enter(&mut self, key: &str, text: &str) {
        self.cx.update(|window, cx| {
            let input = self.shell.read(cx).fields[key].input.clone();
            input.update(cx, |i, cx| i.set_value("", window, cx));
            window.focus(&input.focus_handle(cx), cx);
        });
        self.cx.simulate_input(text);
        self.cx.simulate_keystrokes("enter");
        self.cx.run_until_parked();
    }

    fn click(&mut self, name: &'static str) {
        let at = self.cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")).center();
        self.cx.simulate_click(at, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn history(&mut self) -> Summary {
        self.cx.update(|_, cx| live_summary(self.vp.read(cx).doc().unwrap()))
    }

    fn width(&mut self) -> Option<i64> {
        self.cx.update(|_, cx| self.vp.read(cx).doc().unwrap()["features"][0]["width"].as_i64())
    }

    fn set_width(&mut self, to: i64) {
        self.cx.update(|_, cx| {
            self.vp.update(cx, |v, cx| {
                let f = move |d: &mut fundacad_client::Doc| {
                    d["features"][0]["width"] = json!(to);
                    Ok(())
                };
                v.edit_step(None, None, f, cx).unwrap()
            })
        });
        self.cx.run_until_parked();
    }

    fn told(&mut self) -> Vec<String> {
        self.cx.update(|_, cx| crate::overlay::toasts(cx).iter().map(|s| s.to_string()).collect())
    }
}

fn opened(app: &mut TestAppContext) -> Option<Win<'_>> {
    let (vp, shell, cx) = crate::shell::regions::tests::with_bodies(app, doc(10), Vec::new())?;
    let files = cx.update(|window, cx| {
        let files = cx.new(|cx| crate::files::Files::new(vp.clone(), window, cx));
        crate::files::set_current(cx, &files);
        crate::commands::run("versions", window, cx);
        files
    });
    cx.run_until_parked();
    Some(Win { vp, shell, cx, _files: files })
}

#[gpui::test]
fn enter_saves_a_version_with_its_message_and_says_so_when_nothing_changed(app: &mut TestAppContext) {
    let Some(mut w) = opened(app) else { return };
    w.enter(MESSAGE, "First fit");
    let s = w.history();
    assert_eq!(s.versions.iter().map(|v| v.message.as_str()).collect::<Vec<_>>(), ["First fit"]);
    assert!(w.told().is_empty());
    w.enter(MESSAGE, "Again");
    assert_eq!(w.history().versions.len(), 1);
    assert_eq!(w.told(), ["Nothing has changed since the last version"]);

    w.set_width(20);
    w.enter(MESSAGE, "Wider");
    w.cx.update(|_, cx| w.vp.update(cx, |v, cx| v.undo(cx)));
    assert_eq!((w.width(), w.history().versions.len()), (Some(10), 2), "an undo leaves the versions");
}

#[gpui::test]
fn an_edit_put_back_to_before_a_save_keeps_the_version(app: &mut TestAppContext) {
    let Some(mut w) = opened(app) else { return };
    w.enter(MESSAGE, "First fit");
    let before = w.cx.update(|_, cx| w.vp.read(cx).doc().unwrap().clone());
    w.set_width(20);
    w.enter(MESSAGE, "Wider");
    w.cx.update(|_, cx| {
        w.vp.update(cx, |v, cx| {
            let f = move |d: &mut fundacad_client::Doc| {
                d.clone_from(&before);
                Ok(())
            };
            v.edit_step(None, None, f, cx).unwrap()
        })
    });
    assert_eq!((w.width(), w.history().versions.len()), (Some(10), 2));
}

#[gpui::test]
fn an_older_version_opens_and_a_branch_starts_from_it_in_one_undo_step_each(app: &mut TestAppContext) {
    let Some(mut w) = opened(app) else { return };
    w.enter(MESSAGE, "Narrow");
    w.set_width(20);
    w.enter(MESSAGE, "Wide");

    w.click("version-1");
    w.click("version-restore");
    assert_eq!((w.width(), w.history().versions.len()), (Some(10), 2));
    w.cx.update(|_, cx| w.vp.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(w.width(), Some(20));

    w.click("version-branch-off");
    w.enter(BRANCH, "main");
    assert_eq!(branch_names(&w.history()), ["main"], "a name that is taken starts nothing");
    w.enter(BRANCH, "narrow lid");
    assert_eq!(branch_names(&w.history()), ["narrow-lid", "main"]);
    assert_eq!(w.width(), Some(10));
    w.cx.update(|_, cx| w.vp.update(cx, |v, cx| v.undo(cx)));
    assert_eq!((w.width(), w.history().current), (Some(20), "main".to_string()));
    assert_eq!(w.told(), Vec::<String>::new());
}

#[gpui::test]
fn a_version_waits_for_the_open_edit_of_a_rounding(app: &mut TestAppContext) {
    let Some(mut w) = opened(app) else { return };
    w.cx.update(|window, cx| {
        w.vp.update(cx, |v, cx| {
            let round = |d: &mut fundacad_client::Doc| {
                let edge = json!([{"kind": "edge", "by": "nearest", "point": [5.0, 2.5, 0.0], "body": "body1"}]);
                let f = json!({"id": "f2", "type": "fillet", "radius": 1.0, "edges": edge});
                d["features"].as_array_mut().unwrap().push(f);
                Ok(())
            };
            v.edit_step(None, None, round, cx).unwrap();
            assert!(v.open_blend_step("f2", window, cx));
        })
    });
    w.enter(MESSAGE, "Half way");
    assert!(w.history().versions.is_empty());
    assert_eq!(w.told(), [crate::i18n::t("document.version.finishFirst")]);
}
