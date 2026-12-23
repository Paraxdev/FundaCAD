//! The whole shell in a test window with a new document open, for tests that need the real wiring.

use std::time::{Duration, Instant};

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::Shell;
use crate::files::Files;
use crate::viewport::Viewport;

/// None where no `fundacad-engine` is built, as in the app's CI job.
pub(crate) fn open(
    app: &mut TestAppContext,
    startup: Option<std::path::PathBuf>,
) -> Option<(Entity<Files>, Entity<Viewport>, &mut VisualTestContext)> {
    if fundacad_client::WorkerCommand::locate().is_err() {
        eprintln!("skipped: no fundacad-engine");
        return None;
    }
    app.executor().allow_parking();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::settings::init(cx);
        crate::i18n::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        crate::commands::bind(cx);
        crate::home::init(cx, false);
        crate::files::set_startup(cx, startup);
    });
    let mut made = None;
    let (_, cx) = app.add_window_view(|window, cx| {
        let v = cx.new(|_| Viewport::new());
        let doc = crate::document::Document::named(crate::files::shown_name(None));
        let shell = cx.new(|cx| Shell::new(v.clone(), doc, window, cx));
        made = Some(v);
        gpui_kit::base::Root::new(shell, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let files = cx.update(|_, cx| crate::files::current(cx)).unwrap();
    Some((files, made.unwrap(), cx))
}

/// Runs the app until `done`, the engine being a process of its own.
pub(crate) fn wait(what: &str, cx: &mut VisualTestContext, mut done: impl FnMut(&gpui::App) -> bool) {
    let began = Instant::now();
    loop {
        cx.executor().advance_clock(Duration::from_millis(120));
        cx.run_until_parked();
        if cx.update(|_, cx| done(cx)) {
            return;
        }
        assert!(began.elapsed() < Duration::from_secs(60), "never came: {what}");
        std::thread::sleep(Duration::from_millis(30));
    }
}
