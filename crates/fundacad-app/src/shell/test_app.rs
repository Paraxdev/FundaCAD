//! The whole shell in a test window with a new document open, for tests that need the real wiring.

use std::time::{Duration, Instant};

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::Shell;
use crate::files::Files;
use crate::viewport::Viewport;

/// The real letters where the platform can be asked for them without a window, else the test platform's.
pub(crate) fn with_real_letters() -> TestAppContext {
    #[cfg(windows)]
    let app = {
        use gpui::Platform as _;
        let platform = gpui_windows::WindowsPlatform::new(false).unwrap();
        let app = TestAppContext::build_with_text_system(gpui::TestDispatcher::new(0), None, platform.text_system());
        app.update(crate::theme::fonts::register);
        app
    };
    #[cfg(not(windows))]
    let app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    app
}

/// None where no `fundacad-engine` is built, as in the app's CI job.
pub(crate) fn open(
    app: &mut TestAppContext,
    startup: Option<std::path::PathBuf>,
) -> Option<(Entity<Files>, Entity<Viewport>, &mut VisualTestContext)> {
    open_shell(app, startup).map(|(files, viewport, _, cx)| (files, viewport, cx))
}

type Opened<'a> = (Entity<Files>, Entity<Viewport>, Entity<Shell>, &'a mut VisualTestContext);

/// As `open`, with the shell itself.
pub(crate) fn open_shell(app: &mut TestAppContext, startup: Option<std::path::PathBuf>) -> Option<Opened<'_>> {
    open_shell_on(app, startup.into_iter().collect())
}

/// As `open_shell`, started with several files.
pub(crate) fn open_shell_on(app: &mut TestAppContext, startup: Vec<std::path::PathBuf>) -> Option<Opened<'_>> {
    if fundacad_client::WorkerCommand::locate().is_err() {
        eprintln!("skipped: no fundacad-engine");
        return None;
    }
    app.executor().allow_parking();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::ui::reach::init(cx);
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
        made = Some((v, shell.clone()));
        gpui_kit::base::Root::new(shell, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let files = cx.update(|_, cx| crate::files::current(cx)).unwrap();
    let (viewport, shell) = made.unwrap();
    Some((files, viewport, shell, cx))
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

thread_local! {
    /// Holds the next panorama back until its sender is dropped.
    pub static LIGHT_GATE: std::cell::Cell<Option<async_channel::Receiver<()>>> = const { std::cell::Cell::new(None) };
}
