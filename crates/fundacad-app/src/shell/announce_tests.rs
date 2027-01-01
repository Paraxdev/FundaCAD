use std::prelude::v1::test;
use std::time::{Duration, Instant};

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{sentence, Door, Handle, Level, Lines, Listening, Said, Seen, Weight};
use crate::overlay::{self, Choice, Toast};
use crate::prefs::announcements::KEY;
use crate::shell::regions::tests::bare;
use crate::shell::test_app::{open, wait};
use crate::tools::Doc;
use crate::viewport::Viewport;

const LONG: Duration = Duration::from_millis(400);

fn said(weight: Weight, of: &'static str, text: &str) -> Said {
    Said { weight, of, text: text.into() }
}

fn texts(lines: &Lines) -> Vec<&str> {
    lines.shown.iter().map(|l| l.text.as_ref()).collect()
}

#[test]
fn each_level_lets_its_own_weights_through() {
    let told = |level| {
        let (mut lines, now) = (Lines::default(), Instant::now());
        for (weight, text) in [(Weight::Error, "e"), (Weight::Result, "r"), (Weight::Detail, "d")] {
            lines.say(said(weight, "x", text), Door::View, level, now);
        }
        lines.tick(now + LONG);
        texts(&lines).join(" ")
    };
    assert_eq!(Level::ALL.map(told), ["", "e", "e r", "e r. d"]);
}

#[test]
fn an_error_is_said_at_once_and_what_comes_together_is_one_line() {
    let (mut lines, now) = (Lines::default(), Instant::now());
    lines.say(said(Weight::Result, "a", "Undid Fillet."), Door::View, Level::Normal, now);
    lines.say(said(Weight::Result, "b", "Click a face · Enter"), Door::View, Level::Normal, now);
    lines.say(said(Weight::Error, "c", "It broke"), Door::View, Level::Normal, now);
    assert_eq!(texts(&lines), ["It broke"]);
    assert!(lines.shown[0].urgent);
    assert!(!lines.tick(now + Duration::from_millis(100)));
    assert!(lines.tick(now + Duration::from_millis(160)));
    assert_eq!(texts(&lines), ["It broke", "Undid Fillet. Click a face. Enter"]);
    assert!(!lines.shown[1].urgent);
    assert!(lines.tick(now + Duration::from_secs(6)));
    assert!(lines.shown.is_empty() && lines.next().is_none());
}

#[test]
fn a_line_both_doors_carry_is_heard_once_and_a_repeat_again() {
    let (mut lines, now) = (Lines::default(), Instant::now());
    let line = || said(Weight::Error, "x", "Nothing to undo");
    lines.say(line(), Door::Message, Level::Normal, now);
    lines.say(line(), Door::View, Level::Normal, now);
    assert_eq!(lines.shown.len(), 1);
    lines.say(line(), Door::Message, Level::Normal, now);
    assert_eq!(lines.shown.iter().map(|l| l.seq).collect::<Vec<_>>(), [1, 2]);
    lines.say(line(), Door::View, Level::Normal, now + Duration::from_secs(2));
    assert_eq!(lines.shown.len(), 3);
}

#[test]
fn a_change_that_goes_on_is_said_once_it_rests() {
    let (mut lines, start) = (Lines::default(), Instant::now());
    let mut now = start;
    for n in 0..30 {
        now = start + Duration::from_millis(33 * n);
        lines.say(said(Weight::Detail, "cursor", &format!("at {n}")), Door::View, Level::Verbose, now);
        assert!(!lines.tick(now));
    }
    assert!(lines.tick(now + LONG));
    assert_eq!(texts(&lines), ["at 29"]);
}

#[test]
fn a_sentence_has_no_doubled_stops() {
    assert_eq!(sentence([]), "");
    assert_eq!(sentence(["One.".into(), " ".into(), "two · three.".into()]), "One. two. three.");
}

#[test]
fn another_document_is_not_news_and_a_failed_step_is_named_once() {
    let v = Viewport::new();
    let was = Seen { opened: 1, ..Default::default() };
    let mut now = Seen { failed: vec![("f9".into(), "too large".into())], ..was.clone() };
    now.refused = Some("too large".into());
    let news = was.news(&now, &v);
    assert_eq!(news.len(), 1);
    assert_eq!(news[0].weight, Weight::Error);
    assert!(news[0].text.contains("too large") && news[0].text.contains("f9"), "{}", news[0].text);
    assert!(now.news(&now.clone(), &v).is_empty());
    assert!(now.news(&was, &v).is_empty(), "a mended step is not an error");
    now.opened = 2;
    assert!(was.news(&now, &v).is_empty());
}

fn listen(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        cx.set_global(Listening);
        window.refresh();
    });
    cx.run_until_parked();
    heard(cx);
}

/// What was said since the last look.
fn heard(cx: &mut VisualTestContext) -> Vec<String> {
    cx.executor().advance_clock(LONG);
    cx.run_until_parked();
    cx.update(|_, cx| {
        let a = cx.global::<Handle>().0.upgrade().unwrap();
        a.update(cx, |a, _| a.lines.shown.drain(..).map(|l| l.text.to_string()).collect())
    })
}

fn change<R>(
    v: &Entity<Viewport>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut Viewport, &mut gpui::Context<Viewport>) -> R,
) -> R {
    let out = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            cx.notify();
            f(v, cx)
        })
    });
    cx.run_until_parked();
    out
}

#[gpui::test]
fn nothing_is_kept_while_no_screen_reader_runs(app: &mut TestAppContext) {
    let (v, _, cx) = bare(app);
    change(&v, cx, |v, cx| v.say("Saved".into(), cx));
    cx.update(|_, cx| overlay::toast(cx, Toast::error("It broke")));
    assert!(heard(cx).is_empty());
    let (on, seen) = cx.update(|_, cx| {
        let a = cx.global::<Handle>().0.upgrade().unwrap();
        let a = a.read(cx);
        (a.on, a.seen.clone())
    });
    assert!(!on && seen == Seen::default());
    listen(cx);
    change(&v, cx, |_, _| ());
    assert!(heard(cx).is_empty(), "what stood before is not news");
}

#[gpui::test]
fn messages_and_results_are_heard_and_the_level_is_taken_at_once(app: &mut TestAppContext) {
    let (v, _, cx) = bare(app);
    listen(cx);
    cx.update(|_, cx| overlay::toast(cx, Toast::error("It broke")));
    assert_eq!(heard(cx), ["It broke"]);
    change(&v, cx, |v, cx| v.say("Saved".into(), cx));
    assert_eq!(heard(cx), ["Saved"]);
    for _ in 0..5 {
        change(&v, cx, |_, _| ());
    }
    assert!(heard(cx).is_empty(), "a redraw alone says nothing");
    cx.update(|_, cx| crate::settings::set(cx, KEY, &Level::Errors.id()));
    change(&v, cx, |v, cx| v.say("Saved again".into(), cx));
    cx.update(|_, cx| overlay::toast(cx, Toast::error("It broke")));
    assert_eq!(heard(cx), ["It broke"]);
}

#[gpui::test]
fn a_question_behind_another_is_silent_until_it_is_asked(app: &mut TestAppContext) {
    let (_, _, cx) = bare(app);
    listen(cx);
    let ask = |cx: &mut VisualTestContext, question: &'static str| {
        cx.update(|window, cx| overlay::confirm_held(window, cx, question, vec![Choice::primary("OK")]))
    };
    let _first = ask(cx, "Save it?");
    let _second = ask(cx, "Delete it?");
    assert_eq!(heard(cx), ["Save it?"]);
    cx.update(|window, cx| overlay::press(window, cx, "enter"));
    assert_eq!(heard(cx), ["Delete it?"]);
}

fn box_and(more: &[Value]) -> Doc {
    let mut doc = crate::files::new_document();
    let mut steps = vec![json!({"id": "f1", "type": "box", "length": 30.0, "width": 24.0, "height": 20.0})];
    steps.extend_from_slice(more);
    doc.insert("features".into(), json!(steps));
    doc
}

fn settled(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    wait("the engine", cx, |cx| v.read(cx).shows_model() && !v.read(cx).building());
}

#[gpui::test]
fn a_failing_fillet_is_heard_with_its_reason(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    listen(cx);
    change(&v, cx, |v, cx| v.open_doc(box_and(&[]), cx)).unwrap();
    settled(&v, cx);
    heard(cx);
    let edge = json!({"kind": "edge", "by": "nearest", "point": [15.0, 12.0, 0.0], "body": "body1"});
    let fillet = json!({"id": "f2", "type": "fillet", "radius": 90.0, "edges": [edge]});
    let add = move |d: &mut Doc| {
        d["features"].as_array_mut().unwrap().push(fillet.clone());
        Ok(())
    };
    change(&v, cx, |v, cx| v.edit_step(None, None, add, cx)).unwrap();
    settled(&v, cx);
    let lines = heard(cx).join("\n");
    assert!(lines.contains("Fillet 1, failed: ") && lines.matches("failed").count() == 1, "{lines}");
}
