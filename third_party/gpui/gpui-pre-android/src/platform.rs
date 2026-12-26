// Modified by FundaCAD: adapted from pgpui-platform-android 0.3.0-pled.2 to NativeActivity and gpui-pre.
//! `Platform` for Android: the event loop on the `android_main` thread and the app-level
//! services (clipboard, links, file picker) that go through the Java half.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use android_activity::{
    AndroidApp, InputStatus, MainEvent, PollEvent,
    input::{InputEvent, KeyAction},
};
use anyhow::{Result, anyhow};
use futures::channel::oneshot;
use gpui::{
    Action, ActivityGuard, AnyWindowHandle, AppLifecyclePhase, BackgroundExecutor, ClipboardItem, CursorStyle,
    DummyKeyboardMapper, ForegroundExecutor, GestureTuning, Keymap, Menu, MenuItem, PathPromptOptions, Platform,
    PlatformDisplay, PlatformGestures, PlatformKeyboardLayout, PlatformKeyboardMapper, PlatformTextSystem,
    PlatformWindow, RunnableVariant, ScrollPhysics, Task, ThermalState, WindowAppearance, WindowParams,
    queue::PriorityQueueReceiver,
};
use gpui_wgpu::CosmicTextSystem;

use crate::{
    callback_slot::CallbackSlot,
    clipboard,
    dispatcher::{self, AndroidDispatcher},
    display::AndroidDisplay,
    java::{self, News},
    keys,
    window::{AndroidWindow, WindowShared},
};

/// Where Android keeps the system fonts.
const SYSTEM_FONTS: &str = "/system/fonts";
/// The system UI font family, GPUI's `.SystemUIFont` fallback.
const SYSTEM_UI_FONT: &str = "Roboto";

/// The frames a window asks for are paced by the swapchain (FIFO presentation blocks until
/// the display's next refresh). This floor only stops a frame request that GPUI throttles itself
/// (an inactive window) from spinning the loop.
const MIN_FRAME_SPACING: Duration = Duration::from_millis(4);
/// How long foreground tasks may run before the loop looks at input and frames again.
const MAIN_QUEUE_BUDGET: Duration = Duration::from_millis(6);

thread_local! {
    /// What the activity said before the window opened.
    pub(crate) static EDGES: Cell<[i32; 4]> = const { Cell::new([0; 4]) };
    pub(crate) static FONT: Cell<f32> = const { Cell::new(1.) };
}

static APP: Mutex<Option<AndroidApp>> = Mutex::new(None);

/// Hands the activity to GPUI. Call it first thing in `android_main`.
pub fn init(app: AndroidApp) {
    // SAFETY: the process has one Java VM, which outlives it. This is what `JavaVM::singleton` gives from now on.
    unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
    java::wake_with(app.create_waker());
    // A previous activity instance may have left its (now stale) handle behind.
    *APP.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(app);
}

/// The platform `gpui_platform::current_platform` selects on Android.
///
/// # Panics
///
/// Panics if [`init`] was not called.
pub fn current_platform(_headless: bool) -> Rc<dyn Platform> {
    let app = app().expect("gpui_android::init(app) must run in android_main before the platform is created");
    Rc::new(AndroidPlatform::new(app))
}

pub(crate) fn app() -> Option<AndroidApp> {
    APP.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

pub struct AndroidPlatform(Rc<PlatformState>);

struct PlatformState {
    app: AndroidApp,
    background_executor: BackgroundExecutor,
    foreground_executor: ForegroundExecutor,
    text_system: Arc<dyn PlatformTextSystem>,
    main_receiver: RefCell<PriorityQueueReceiver<RunnableVariant>>,
    display: Rc<AndroidDisplay>,
    window: RefCell<Option<Weak<WindowShared>>>,
    window_handle: Cell<Option<AnyWindowHandle>>,
    quit: Cell<bool>,
    last_frame: Cell<Instant>,
    on_quit: CallbackSlot<Box<dyn FnMut() -> bool>>,
    on_lifecycle: CallbackSlot<Box<dyn FnMut(AppLifecyclePhase)>>,
    on_memory_warning: CallbackSlot<Box<dyn FnMut()>>,
}

impl AndroidPlatform {
    fn new(app: AndroidApp) -> Self {
        let (dispatcher, main_receiver) = AndroidDispatcher::new(app.create_waker());
        let dispatcher = Arc::new(dispatcher);
        let text_system = Arc::new(CosmicTextSystem::new_with_font_dir(SYSTEM_UI_FONT, Path::new(SYSTEM_FONTS)));
        Self(Rc::new(PlatformState {
            display: Rc::new(AndroidDisplay::new(app.clone())),
            app,
            background_executor: BackgroundExecutor::new(dispatcher.clone()),
            foreground_executor: ForegroundExecutor::new(dispatcher),
            text_system,
            main_receiver: RefCell::new(main_receiver),
            window: RefCell::new(None),
            window_handle: Cell::new(None),
            quit: Cell::new(false),
            last_frame: Cell::new(Instant::now()),
            on_quit: CallbackSlot::default(),
            on_lifecycle: CallbackSlot::default(),
            on_memory_warning: CallbackSlot::default(),
        }))
    }
}

impl PlatformState {
    fn window(&self) -> Option<Rc<WindowShared>> {
        self.window.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// Runs foreground tasks for up to [`MAIN_QUEUE_BUDGET`]. Returns whether more are waiting.
    fn run_main_queue(&self) -> bool {
        let started = Instant::now();
        loop {
            let next = self.main_receiver.borrow_mut().try_pop();
            match next {
                Ok(Some(runnable)) => dispatcher::run(runnable),
                Ok(None) | Err(_) => return false,
            }
            if started.elapsed() > MAIN_QUEUE_BUDGET {
                return !self.main_receiver.borrow().is_empty();
            }
        }
    }

    fn handle_poll_event(&self, event: PollEvent<'_>) {
        match event {
            PollEvent::Main(event) => self.handle_main_event(event),
            PollEvent::Wake | PollEvent::Timeout => {}
            _ => {}
        }
    }

    fn handle_main_event(&self, event: MainEvent<'_>) {
        let window = self.window();
        match event {
            MainEvent::InitWindow { .. } => {
                if let Some(window) = window {
                    window.surface_created();
                }
            }
            MainEvent::TerminateWindow { .. } => {
                if let Some(window) = window {
                    window.surface_destroyed();
                }
            }
            MainEvent::WindowResized { .. }
            | MainEvent::ConfigChanged { .. }
            | MainEvent::ContentRectChanged { .. }
            | MainEvent::InsetsChanged { .. } => {
                if let Some(window) = window {
                    window.geometry_changed();
                }
            }
            MainEvent::RedrawNeeded { .. } => {
                if let Some(window) = window {
                    window.request_redraw();
                }
            }
            MainEvent::GainedFocus => {
                if let Some(window) = window {
                    window.set_active(true);
                }
            }
            MainEvent::LostFocus => {
                if let Some(window) = window {
                    window.set_active(false);
                }
            }
            MainEvent::Start => self.notify_lifecycle(AppLifecyclePhase::Foreground),
            MainEvent::Resume { .. } => self.notify_lifecycle(AppLifecyclePhase::Active),
            MainEvent::Pause => self.notify_lifecycle(AppLifecyclePhase::Inactive),
            MainEvent::Stop => self.notify_lifecycle(AppLifecyclePhase::Background),
            MainEvent::LowMemory => {
                self.on_memory_warning.with(|callback| callback());
            }
            MainEvent::Destroy => {
                self.notify_lifecycle(AppLifecyclePhase::Disconnected);
                self.on_quit.with(|callback| callback());
                if let Some(window) = window {
                    window.close();
                }
                self.quit.set(true);
            }
            MainEvent::InputAvailable | MainEvent::SaveState { .. } => {}
            _ => {}
        }
    }

    fn notify_lifecycle(&self, phase: AppLifecyclePhase) {
        self.on_lifecycle.with(|callback| callback(phase));
    }

    fn handle_input(&self) {
        let Some(window) = self.window() else {
            return;
        };
        let Ok(mut events) = self.app.input_events_iter() else {
            return;
        };
        while events.next(|event| match event {
            InputEvent::MotionEvent(motion) => {
                window.handle_motion(motion);
                InputStatus::Handled
            }
            InputEvent::KeyEvent(key) => {
                if keys::is_back(key) {
                    // The down edge has to pass unhandled, or the system never tells the activity of an unclaimed back.
                    let claimed = key.action() == KeyAction::Up && window.handle_back();
                    return if claimed { InputStatus::Handled } else { InputStatus::Unhandled };
                }
                match keys::translate(&self.app, key).map(|input| window.handle_key(input)) {
                    Some(true) => InputStatus::Handled,
                    Some(false) | None => InputStatus::Unhandled,
                }
            }
            _ => InputStatus::Unhandled,
        }) {}
    }

    /// How long the loop may sleep before the next frame is due; `None` blocks until an event.
    fn frame_wait(&self, window: Option<&WindowShared>) -> Option<Duration> {
        window
            .filter(|window| window.frame_wanted())
            .map(|_| MIN_FRAME_SPACING.saturating_sub(self.last_frame.get().elapsed()))
    }

    fn handle_news(&self) {
        let window = self.window();
        for news in java::news() {
            match (news, &window) {
                (News::Files(request, paths), _) => crate::files::answered(request, paths),
                (News::Text(edit), Some(window)) => window.handle_edit(edit),
                (News::Keyboard(bottom), Some(window)) => window.keyboard_covers(bottom),
                (News::Edges(edges), Some(window)) => window.edges_covered(edges),
                (News::Font(scale), Some(window)) => window.font_scaled(scale),
                (News::Edges(edges), None) => EDGES.set(edges),
                (News::Font(scale), None) => FONT.set(scale),
                (_, None) => {}
            }
        }
    }

    fn run_frame_if_due(&self) {
        let Some(window) = self.window() else {
            return;
        };
        if window.frame_wanted() && self.frame_wait(Some(&window)) == Some(Duration::ZERO) {
            self.last_frame.set(Instant::now());
            window.run_frame();
        }
    }
}

/// Dark when the system is in night mode.
pub(crate) fn appearance_of(app: &AndroidApp) -> WindowAppearance {
    match app.config().ui_mode_night() {
        ndk::configuration::UiModeNight::Yes => WindowAppearance::Dark,
        _ => WindowAppearance::Light,
    }
}

struct AndroidKeyboardLayout;

impl PlatformKeyboardLayout for AndroidKeyboardLayout {
    fn id(&self) -> &str {
        "android-default"
    }

    fn name(&self) -> &str {
        "Android"
    }
}

/// Scroll feel of Android's `OverScroller`; GPUI's other defaults are close to the platform's
/// (8 dp touch slop, 500 ms long press).
struct AndroidGestures;

impl PlatformGestures for AndroidGestures {
    fn tuning(&self) -> GestureTuning {
        GestureTuning { scroll_physics: ScrollPhysics::android(), ..GestureTuning::default() }
    }
}

fn unsupported_task<T: 'static>(what: &'static str) -> Task<Result<T>> {
    Task::ready(Err(anyhow!("{what} is not there on Android")))
}

impl Platform for AndroidPlatform {
    fn platform_info(&self) -> gpui::PlatformInfo {
        gpui::PlatformInfo { os: gpui::OperatingSystem::Android, target: gpui::PlatformTarget::Native }
    }

    fn background_executor(&self) -> BackgroundExecutor {
        self.0.background_executor.clone()
    }

    fn foreground_executor(&self) -> ForegroundExecutor {
        self.0.foreground_executor.clone()
    }

    fn text_system(&self) -> Arc<dyn PlatformTextSystem> {
        self.0.text_system.clone()
    }

    /// Runs the activity's main loop until it is destroyed or the app quits.
    ///
    /// `on_finish_launching` runs once the activity has a native window, so the app can open its
    /// window right away.
    fn run(&self, on_finish_launching: Box<dyn 'static + FnOnce()>) {
        let state = &self.0;
        let mut launch = Some(on_finish_launching);
        let mut more_queued = false;
        while !state.quit.get() {
            let window = state.window();
            let press = window.as_ref().and_then(|window| window.long_press_wait());
            let timeout = if more_queued {
                Some(Duration::ZERO)
            } else {
                match (state.frame_wait(window.as_deref()), press) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                }
            };
            drop(window);

            state.app.poll_events(timeout, |event| state.handle_poll_event(event));
            state.handle_news();
            state.handle_input();
            if let Some(window) = state.window() {
                window.long_press_tick();
            }

            if launch.is_some() && state.app.native_window().is_some() {
                if let Some(launch) = launch.take() {
                    launch();
                }
            }
            more_queued = state.run_main_queue();
            state.run_frame_if_due();
            if let Some(window) = state.window() {
                window.sync_keyboard();
            }
        }
    }

    fn quit(&self) {
        self.0.quit.set(true);
    }

    fn restart(&self, _binary_path: Option<PathBuf>, _arguments: Vec<std::ffi::OsString>) {
        log::warn!("restart is not supported on Android");
    }

    fn activate(&self, _ignoring_other_apps: bool) {}

    fn hide(&self) {}

    fn hide_other_apps(&self) {}

    fn unhide_other_apps(&self) {}

    fn displays(&self) -> Vec<Rc<dyn PlatformDisplay>> {
        vec![self.0.display.clone()]
    }

    fn primary_display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        Some(self.0.display.clone())
    }

    fn on_displays_changed(&self, _callback: Box<dyn FnMut()>) {}

    fn active_window(&self) -> Option<AnyWindowHandle> {
        self.0.window_handle.get()
    }

    fn open_window(&self, handle: AnyWindowHandle, _options: WindowParams) -> Result<Box<dyn PlatformWindow>> {
        if self.0.window().is_some() {
            return Err(anyhow!("an Android activity has exactly one window"));
        }
        let shared = WindowShared::new(self.0.app.clone(), self.0.display.clone())?;
        *self.0.window.borrow_mut() = Some(Rc::downgrade(&shared));
        self.0.window_handle.set(Some(handle));
        Ok(Box::new(AndroidWindow::new(shared)))
    }

    fn window_appearance(&self) -> WindowAppearance {
        appearance_of(&self.0.app)
    }

    fn open_url(&self, url: &str) {
        java::call_with_text(&self.0.app, jni::jni_str!("openUrl"), url);
    }

    fn on_open_urls(&self, _callback: Box<dyn FnMut(Vec<String>)>) {}

    fn register_url_scheme(&self, _url: &str) -> Task<Result<()>> {
        unsupported_task("registering a URL scheme (an intent filter in the manifest)")
    }

    fn prompt_for_paths(&self, options: PathPromptOptions) -> oneshot::Receiver<Result<Option<Vec<PathBuf>>>> {
        let picked = crate::files::pick(options.multiple);
        let (sender, receiver) = oneshot::channel();
        self.0
            .foreground_executor
            .spawn(async move {
                let paths = picked.await.unwrap_or_default();
                sender.send(Ok((!paths.is_empty()).then_some(paths))).ok();
            })
            .detach();
        receiver
    }

    fn prompt_for_new_path(
        &self,
        _directory: &Path,
        suggested_name: Option<&str>,
    ) -> oneshot::Receiver<Result<Option<PathBuf>>> {
        let picked = crate::files::create(suggested_name.unwrap_or_default());
        let (sender, receiver) = oneshot::channel();
        self.0
            .foreground_executor
            .spawn(async move {
                sender.send(Ok(picked.await.unwrap_or_default().pop())).ok();
            })
            .detach();
        receiver
    }

    fn can_select_mixed_files_and_dirs(&self) -> bool {
        false
    }

    fn reveal_path(&self, path: &Path) {
        crate::files::share(path);
    }

    fn open_with_system(&self, path: &Path) {
        crate::files::share(path);
    }

    fn on_quit(&self, callback: Box<dyn FnMut() -> bool>) {
        self.0.on_quit.set(callback);
    }

    fn on_reopen(&self, _callback: Box<dyn FnMut()>) {}

    fn on_system_sleep(&self, _callback: Box<dyn FnMut()>) {}

    fn on_system_wake(&self, _callback: Box<dyn FnMut()>) {}

    fn on_app_lifecycle(&self, callback: Box<dyn FnMut(AppLifecyclePhase)>) {
        self.0.on_lifecycle.set(callback);
    }

    fn on_memory_warning(&self, callback: Box<dyn FnMut()>) {
        self.0.on_memory_warning.set(callback);
    }

    fn gestures(&self) -> Option<Rc<dyn PlatformGestures>> {
        Some(Rc::new(AndroidGestures))
    }

    fn set_menus(&self, _menus: Vec<Menu>, _keymap: &Keymap) {}

    fn set_dock_menu(&self, _menu: Vec<MenuItem>, _keymap: &Keymap) {}

    fn on_app_menu_action(&self, _callback: Box<dyn FnMut(&dyn Action)>) {}

    fn on_will_open_app_menu(&self, _callback: Box<dyn FnMut()>) {}

    fn on_validate_app_menu_command(&self, _callback: Box<dyn FnMut(&dyn Action) -> bool>) {}

    fn thermal_state(&self) -> ThermalState {
        ThermalState::Nominal
    }

    fn on_thermal_state_change(&self, _callback: Box<dyn FnMut()>) {}

    fn prevent_idle_sleep(&self, _reason: &str) -> Task<Result<ActivityGuard>> {
        Task::ready(Ok(ActivityGuard::noop()))
    }

    fn app_path(&self) -> Result<PathBuf> {
        Ok(std::env::current_exe()?)
    }

    fn path_for_auxiliary_executable(&self, name: &str) -> Result<PathBuf> {
        Err(anyhow!("an Android app has no auxiliary executable {name:?}"))
    }

    fn set_cursor_style(&self, _style: CursorStyle) {}

    fn hide_cursor_until_mouse_moves(&self) {}

    fn is_cursor_visible(&self) -> bool {
        false
    }

    fn should_auto_hide_scrollbars(&self) -> bool {
        true
    }

    fn read_from_clipboard(&self) -> Option<ClipboardItem> {
        clipboard::read(&self.0.app).map(ClipboardItem::new_string)
    }

    fn write_to_clipboard(&self, item: ClipboardItem) {
        if let Some(text) = item.text() {
            clipboard::write(&self.0.app, &text);
        }
    }

    fn write_credentials(&self, _url: &str, _username: &str, _password: &[u8]) -> Task<Result<()>> {
        unsupported_task("credential storage (the Android Keystore)")
    }

    fn read_credentials(&self, _url: &str) -> Task<Result<Option<(String, Vec<u8>)>>> {
        Task::ready(Ok(None))
    }

    fn delete_credentials(&self, _url: &str) -> Task<Result<()>> {
        Task::ready(Ok(()))
    }

    fn keyboard_layout(&self) -> Box<dyn PlatformKeyboardLayout> {
        Box::new(AndroidKeyboardLayout)
    }

    fn keyboard_mapper(&self) -> Rc<dyn PlatformKeyboardMapper> {
        Rc::new(DummyKeyboardMapper)
    }

    fn on_keyboard_layout_change(&self, _callback: Box<dyn FnMut()>) {}
}
