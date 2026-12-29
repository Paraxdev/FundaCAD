//! Path traced chosen again after the tracer stopped, by its row, its button and its command.

use std::prelude::v1::test;

use gpui::{Modifiers, TestAppContext, VisualTestContext};

use super::Pop;
use crate::viewport::trace::avail::{self, Avail};
use crate::viewport::ViewMode;

fn refused(class: Option<&'static str>) -> Avail {
    Avail::Refused { class, storage: None, text: String::new() }
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let b = cx.debug_bounds(selector).unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(b.center(), Modifiers::default());
    cx.run_until_parked();
}

#[test]
fn choosing_path_traced_again_starts_a_tracer_that_stopped() {
    // What the mode reads is one for the process, so the other tests must not see it change.
    const ALONE: &str = "FUNDA_TEST_TRACE_RETRY";
    if std::env::var_os(ALONE).is_none() {
        let name = "shell::view_controls::retry_tests::choosing_path_traced_again_starts_a_tracer_that_stopped";
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name])
            .env(ALONE, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stdout).into_owned();
        assert!(ran.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&ran.stderr));
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = crate::shell::regions::tests::bare(&mut app);
    let show = |cx: &mut VisualTestContext, a: Avail| {
        avail::set(a);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    let mode = |cx: &mut VisualTestContext| cx.read(|cx| vp.read(cx).display().view_mode);
    let realtime = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            vp.update(cx, |v, cx| {
                let mut d = v.display().clone();
                d.view_mode = ViewMode::Realtime;
                v.set_display(d, cx);
            })
        });
        cx.run_until_parked();
    };
    realtime(cx);
    cx.update(|_, cx| {
        shell.update(cx, |s, cx| {
            s.view_ctl.open = Some(Pop::Display);
            cx.notify();
        })
    });
    cx.run_until_parked();

    show(cx, refused(Some("limits")));
    click(cx, "mode-view-pathtraced-blocked");
    assert_eq!((avail::get(), mode(cx)), (refused(Some("limits")), ViewMode::Realtime));

    show(cx, refused(Some("warmup")));
    click(cx, "mode-view-pathtraced-free");
    assert_eq!((avail::get(), mode(cx)), (Avail::Probing, ViewMode::Pathtraced));
    assert!(cx.debug_bounds("mode-view-pathtraced-blocked").is_some(), "it waits for the answer");

    // The mode is on already, choosing it again still asks.
    show(cx, Avail::Fault);
    click(cx, "mode-view-pathtraced-free");
    assert_eq!((avail::get(), mode(cx)), (Avail::Probing, ViewMode::Pathtraced));

    show(cx, refused(None));
    cx.update(|window, cx| crate::commands::run("viewmode-pathtraced", window, cx));
    assert_eq!(avail::get(), Avail::Probing);

    show(cx, Avail::Fault);
    let now = crate::viewport::trace::worker::pref();
    crate::viewport::trace::worker::set_pref(now);
    assert_eq!(avail::get(), Avail::Probing, "the same tracer chosen again");

    // It never traces here: x-ray or wireframe holds it for as long as it is ready.
    let set = |cx: &mut VisualTestContext, f: fn(&mut crate::viewport::Display)| {
        cx.update(|_, cx| vp.update(cx, |v, cx| super::edit_display(v, f, cx)));
        cx.run_until_parked();
    };
    let paused = |cx: &mut VisualTestContext| cx.read(|cx| vp.read(cx).trace_paused());
    set(cx, |d| (d.view_mode, d.xray, d.wireframe) = (ViewMode::Pathtraced, true, true));
    assert_eq!(paused(cx), None, "a tracer still being asked is not paused");
    avail::set(Avail::Ready);
    assert_eq!(paused(cx).as_deref(), Some("paused: x-ray"));
    set(cx, |d| d.xray = false);
    assert_eq!(paused(cx).as_deref(), Some("paused: wireframe"));
    assert_eq!(super::mode_tip(ViewMode::Pathtraced, paused(cx).as_deref()), "Path traced (Z), paused: wireframe");
    assert_eq!(super::mode_tip(ViewMode::Matcap, paused(cx).as_deref()), "Matcap");
    realtime(cx);
    assert_eq!(paused(cx), None);
}
