// Modified by FundaCAD: adapted from pgpui-platform-android 0.3.0-pled.2 to NativeActivity and gpui-pre.
//! The one window of an Android app: the activity's `ANativeWindow` and a wgpu renderer on it.
//!
//! `WindowShared` is the state both sides see: the platform's event loop feeds it lifecycle,
//! geometry and input; GPUI reaches it through the `AndroidWindow` it owns. The native surface
//! comes and goes with the activity (backgrounding, rotation on some devices), the renderer's
//! device, pipelines and glyph atlas outlive it.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use android_activity::{
    AndroidApp,
    input::{Axis, MotionAction, MotionEvent, Source, ToolType},
};
use anyhow::{Context as _, Result};
use futures::channel::oneshot;
use gpui::{
    Bounds, Capslock, DevicePixels, DispatchEventResult, Edges, FocusId, FrameRequestSource, GpuSpecs, Modifiers,
    Pixels, PlatformAtlas, PlatformDisplay, PlatformInput, PlatformInputHandler, PlatformWindow, Point, PromptButton,
    PromptLevel, RequestFrameOptions, Scene, Size, WindowAppearance, WindowBackgroundAppearance, WindowBounds,
    WindowInsets, WindowVisibility,
    fingers::{Answer, Fingers},
    point, px,
};
use gpui_wgpu::{GpuContext, WgpuRenderer, WgpuSurfaceConfig};
use raw_window_handle as rwh;

use crate::{
    callback_slot::CallbackSlot,
    display, java,
    keyboard::{Composing, Keyboard},
    keys,
    mouse::{Mouse, PadMotion, TipMotion},
    platform::{EDGES, FONT, appearance_of},
    raw_window::RawWindow,
    text::{self, Edit},
};

pub(crate) struct WindowShared {
    app: AndroidApp,
    gpu_context: GpuContext,
    renderer: RefCell<WgpuRenderer>,
    /// The surface's window, `None` between `TerminateWindow` and the next `InitWindow`.
    native: RefCell<Option<RawWindow>>,
    display: Rc<dyn PlatformDisplay>,
    bounds: Cell<Bounds<Pixels>>,
    scale: Cell<f32>,
    /// What the on screen keyboard covers of the surface, in physical pixels. The app is laid out above it.
    covered: Cell<i32>,
    /// What system bars and cutouts cover, left, top, right and bottom in physical pixels.
    edges: Cell<[i32; 4]>,
    font: Cell<f32>,
    visibility: Cell<WindowVisibility>,
    active: Cell<bool>,
    pointer: Cell<Point<Pixels>>,
    modifiers: Cell<Modifiers>,
    fingers: RefCell<Fingers>,
    mouse: RefCell<Mouse>,
    started: Instant,
    input_handler: CallbackSlot<PlatformInputHandler>,
    keyboard: RefCell<Keyboard>,
    composing: RefCell<Composing<FocusId>>,
    frame_wanted: Cell<bool>,
    force_next_frame: Cell<bool>,
    request_frame: CallbackSlot<Box<dyn FnMut(RequestFrameOptions)>>,
    input: CallbackSlot<Box<dyn FnMut(PlatformInput) -> DispatchEventResult>>,
    active_status: CallbackSlot<Box<dyn FnMut(bool)>>,
    visibility_changed: CallbackSlot<Box<dyn FnMut(WindowVisibility)>>,
    resize: CallbackSlot<Box<dyn FnMut(Size<Pixels>, f32)>>,
    insets_changed: CallbackSlot<Box<dyn FnMut(WindowInsets)>>,
    appearance_changed: CallbackSlot<Box<dyn FnMut()>>,
    close: CallbackSlot<Box<dyn FnOnce()>>,
}

impl WindowShared {
    /// Opens the window on the activity's current native window.
    pub(crate) fn new(app: AndroidApp, display: Rc<dyn PlatformDisplay>) -> Result<Rc<Self>> {
        let native = app.native_window().context("the activity has no native window to draw on")?;
        let raw = RawWindow(native);
        let size = physical_size(&raw);
        let scale = display::scale_factor(&app, FONT.get(), size.width.0, size.height.0);

        let gpu_context = GpuContext::default();
        let renderer = WgpuRenderer::new(
            gpu_context.clone(),
            &raw,
            WgpuSurfaceConfig { size, transparent: false, preferred_present_mode: None },
            None,
        )?;
        if let Some(specs) = renderer.gpu_specs() {
            log::info!("gpu: {specs:?}");
        }

        let shared = Rc::new(Self {
            app,
            gpu_context,
            renderer: RefCell::new(renderer),
            native: RefCell::new(Some(raw)),
            display,
            bounds: Cell::new(logical_bounds(size, scale, 0)),
            scale: Cell::new(scale),
            covered: Cell::new(0),
            edges: Cell::new(EDGES.get()),
            font: Cell::new(FONT.get()),
            visibility: Cell::new(WindowVisibility::Visible),
            active: Cell::new(true),
            pointer: Cell::new(Point::default()),
            modifiers: Cell::default(),
            fingers: RefCell::default(),
            mouse: RefCell::default(),
            started: Instant::now(),
            keyboard: RefCell::default(),
            composing: RefCell::default(),
            input_handler: CallbackSlot::default(),
            frame_wanted: Cell::new(true),
            force_next_frame: Cell::new(false),
            request_frame: CallbackSlot::default(),
            input: CallbackSlot::default(),
            active_status: CallbackSlot::default(),
            visibility_changed: CallbackSlot::default(),
            resize: CallbackSlot::default(),
            insets_changed: CallbackSlot::default(),
            appearance_changed: CallbackSlot::default(),
            close: CallbackSlot::default(),
        });
        Ok(shared)
    }

    pub(crate) fn frame_wanted(&self) -> bool {
        self.frame_wanted.get() && self.visibility.get().is_visible()
    }

    /// Asks the event loop for a frame; GPUI's frame callback decides whether it draws.
    fn want_frame(&self) {
        self.frame_wanted.set(true);
    }

    /// Delivers a frame request to GPUI.
    pub(crate) fn run_frame(&self) {
        self.frame_wanted.set(false);
        if !self.visibility.get().is_visible() {
            return;
        }
        let forced = self.force_next_frame.replace(false);
        self.request_frame.with(|callback| {
            callback(RequestFrameOptions {
                require_presentation: forced,
                force_render: forced,
                signal_at: None,
                signal_source: FrameRequestSource::LocalSchedule,
            })
        });
    }

    // Input

    /// Sends an event to GPUI and returns how it was handled, `None` while no window callback
    /// is registered.
    fn dispatch(&self, event: PlatformInput) -> Option<DispatchEventResult> {
        self.input.with(|callback| callback(event))
    }

    /// `dispatch` for the recognizer, which goes by what GPUI made of the event.
    fn answer(&self, event: PlatformInput) -> Answer {
        self.dispatch(event).map(|result| Answer { claimed: result.default_prevented }).unwrap_or_default()
    }

    fn now(&self) -> Duration {
        self.started.elapsed()
    }

    pub(crate) fn long_press_wait(&self) -> Option<Duration> {
        self.fingers.borrow().due(self.now())
    }

    pub(crate) fn long_press_tick(&self) {
        self.fingers.borrow_mut().tick(self.now(), &mut |event| self.answer(event));
    }

    pub(crate) fn handle_motion(&self, event: &MotionEvent<'_>) {
        let modifiers = keys::modifiers(event.meta_state());
        self.modifiers.set(modifiers);
        let hovers = matches!(
            event.action(),
            MotionAction::HoverEnter | MotionAction::HoverMove | MotionAction::HoverExit | MotionAction::Scroll
        );
        // Android may put a finger first, and may renumber the tip when that finger lifts.
        if let Some((index, tip)) =
            event.pointers().enumerate().find(|(_, p)| matches!(p.tool_type(), ToolType::Stylus | ToolType::Eraser))
        {
            let changed = event.pointer_index();
            let action = match event.action() {
                MotionAction::Down | MotionAction::PointerDown => {
                    if index == changed && self.fingers.borrow().touching() {
                        self.fingers.borrow_mut().cancel(self.now(), &mut |event| self.answer(event));
                        self.fingers_lifted();
                    }
                    TipMotion::Down { changed, buttons: event.button_state().0 }
                }
                MotionAction::Up | MotionAction::PointerUp => TipMotion::Up { changed },
                MotionAction::Cancel => TipMotion::Cancel,
                // A tip normally leaves hover range just before contact. Keep its menu open.
                MotionAction::HoverExit => return,
                MotionAction::Scroll => return self.handle_mouse(event, modifiers),
                _ => TipMotion::Move,
            };
            gpui::note_pointer(if tip.tool_type() == ToolType::Eraser {
                gpui::PointerKind::Eraser
            } else {
                gpui::PointerKind::Pen
            });
            let at = self.place(tip.x(), tip.y());
            self.pointer.set(at);
            let events = self.mouse.borrow_mut().tip(index, at, action, modifiers, self.now());
            for event in events {
                self.dispatch(event);
            }
            return;
        }
        let by_mouse = event.source() == Source::Mouse
            || event.pointers().next().is_some_and(|p| p.tool_type() == ToolType::Mouse);
        if self.mouse.borrow().held() && !by_mouse && event.action() != MotionAction::Cancel {
            // A palm cannot move or release a pen that is still in contact.
            return;
        }
        if hovers || by_mouse || self.mouse.borrow().held() {
            if by_mouse {
                gpui::note_pointer(gpui::PointerKind::Mouse);
            }
            self.handle_mouse(event, modifiers);
        } else {
            self.handle_fingers(event);
        }
    }

    fn place(&self, x: f32, y: f32) -> Point<Pixels> {
        let scale = self.scale.get();
        point(px(x / scale), px(y / scale))
    }

    fn handle_mouse(&self, event: &MotionEvent<'_>, modifiers: Modifiers) {
        let Some(pointer) = event.pointers().next() else { return };
        let at = self.place(pointer.x(), pointer.y());
        let buttons = event.button_state().0;
        let on_pad = self.mouse.borrow().on_pad();
        let pad = match event.action() {
            MotionAction::Down if buttons == 0 && pointer.tool_type() == ToolType::Finger => Some(PadMotion::Down),
            MotionAction::Move | MotionAction::PointerDown | MotionAction::PointerUp if on_pad => Some(PadMotion::Move),
            MotionAction::Up if on_pad => Some(PadMotion::Up),
            _ if on_pad => Some(PadMotion::Cancel),
            _ => None,
        };
        if let Some(motion) = pad {
            if matches!(motion, PadMotion::Down) {
                self.pointer.set(at);
            }
            let fingers: Vec<_> = event.pointers().map(|p| self.place(p.x(), p.y())).collect();
            let events = self.mouse.borrow_mut().pad(motion, &fingers, modifiers, self.now());
            for event in events {
                self.dispatch(event);
            }
            if !matches!(motion, PadMotion::Cancel) || event.action() == MotionAction::Cancel {
                return;
            }
        }
        self.pointer.set(at);
        let events = {
            let mut mouse = self.mouse.borrow_mut();
            match event.action() {
                MotionAction::Scroll => {
                    let axis = |a| pointer.axis_value(a);
                    vec![mouse.wheel(at, axis(Axis::Hscroll), axis(Axis::Vscroll), modifiers)]
                }
                // A press leaves the hover too, and its own report follows.
                MotionAction::HoverExit if event.button_state().0 != 0 => return,
                MotionAction::HoverExit => vec![mouse.left(modifiers)],
                MotionAction::Up | MotionAction::Cancel => mouse.at(at, 0, modifiers, self.now()),
                MotionAction::Down => mouse.at(at, event.button_state().0.max(1), modifiers, self.now()),
                _ => mouse.at(at, event.button_state().0, modifiers, self.now()),
            }
        };
        for event in events {
            self.dispatch(event);
        }
    }

    fn handle_fingers(&self, event: &MotionEvent<'_>) {
        let now = self.now();
        let mut fingers = self.fingers.borrow_mut();
        let send = &mut |event| self.answer(event);
        let own = event.pointers().nth(event.pointer_index());
        let place = |p: &android_activity::input::Pointer<'_>| (p.pointer_id() as u64, self.place(p.x(), p.y()));
        match event.action() {
            MotionAction::Down | MotionAction::PointerDown => {
                let Some(pointer) = own else { return };
                if pointer.tool_type() == ToolType::Palm
                    || (gpui::recent_pen() && pointer.tool_type() == ToolType::Finger && pointer.size() > 0.65)
                {
                    return;
                }
                gpui::note_pointer(gpui::PointerKind::Touch);
                let (id, at) = place(&pointer);
                self.pointer.set(at);
                fingers.down(id, at, now, send);
            }
            MotionAction::Move => {
                let moves: Vec<_> = event.pointers().map(|p| place(&p)).filter(|(id, _)| fingers.tracks(*id)).collect();
                if let Some((_, at)) = moves.first() {
                    self.pointer.set(*at);
                }
                fingers.moved(&moves, now, send);
            }
            MotionAction::Up | MotionAction::PointerUp => {
                if let Some((id, at)) = own.as_ref().map(place) {
                    fingers.up(id, at, now, send);
                }
            }
            MotionAction::Cancel => fingers.cancel(now, send),
            _ => {}
        }
        let touching = fingers.touching();
        drop(fingers);
        if !touching {
            self.fingers_lifted();
        }
    }

    fn fingers_lifted(&self) {
        let late = self.keyboard.borrow_mut().lifted();
        if let Some(bottom) = late {
            self.keyboard_covers(bottom);
        }
    }

    pub(crate) fn handle_key(&self, event: PlatformInput) -> bool {
        let typed = match &event {
            PlatformInput::KeyDown(down) => down.keystroke.key_char.clone(),
            _ => None,
        };
        let taken = self.dispatch(event).is_some_and(|result| !result.propagate);
        if !taken {
            if let Some(typed) = typed.filter(|t| t.chars().all(|c| !c.is_control())) {
                return self.input_handler.with(|handler| handler.replace_text_in_range(None, &typed)).is_some();
            }
        }
        taken
    }

    fn press_key(&self, name: &str) {
        for event in text::key(name, None, Modifiers::default()) {
            self.dispatch(event);
        }
    }

    /// What the on screen keyboard typed, for the focused field, or as keys when none has the focus.
    pub(crate) fn handle_edit(&self, edit: Edit) {
        match edit {
            Edit::Commit(text) if text == "\n" => {
                for event in text::typed(&text) {
                    self.dispatch(event);
                }
            }
            Edit::Commit(text) => {
                if self.input_handler.with(|h| h.replace_text_in_range(None, &text)).is_none() {
                    for event in text::typed(&text) {
                        self.dispatch(event);
                    }
                }
            }
            Edit::Compose(text) => {
                self.input_handler.with(|h| h.replace_and_mark_text_in_range(None, &text, None));
            }
            Edit::Settle => {
                self.input_handler.with(|h| h.unmark_text());
            }
            Edit::Delete { before, after } => {
                (0..before).for_each(|_| self.press_key("backspace"));
                (0..after).for_each(|_| self.press_key("delete"));
            }
            Edit::Key { name, modifiers } => {
                for event in text::key(name, None, modifiers) {
                    self.dispatch(event);
                }
            }
        }
        self.want_frame();
    }

    pub(crate) fn sync_keyboard(&self) {
        let handler = self.input_handler.with(|handler| handler.focus_id()).filter(|_| !gpui::virtual_keyboard_held());
        if self.composing.borrow_mut().moves_to(handler.flatten()) {
            java::restart_keyboard(&self.app);
        }
        let field = handler.is_some();
        if let Some(shown) = self.keyboard.borrow_mut().sync(field, self.covered.get() != 0) {
            java::show_keyboard(&self.app, shown);
        }
    }

    pub(crate) fn keyboard_covers(&self, bottom: i32) {
        let touching = self.fingers.try_borrow().map_or(true, |f| f.touching());
        let Some(bottom) = self.keyboard.borrow_mut().covers(bottom, touching) else { return };
        if self.covered.replace(bottom) != bottom {
            self.geometry_changed();
        }
    }

    pub(crate) fn edges_covered(&self, edges: [i32; 4]) {
        if self.edges.replace(edges) != edges {
            self.tell_insets();
            self.want_frame();
        }
    }

    pub(crate) fn font_scaled(&self, scale: f32) {
        if self.font.replace(scale) != scale {
            self.geometry_changed();
        }
    }

    /// The keyboard's strip is out of the window already, so `ime` says how much taller the window is without it.
    fn insets(&self) -> WindowInsets {
        let scale = self.scale.get();
        let [left, top, right, bottom] = self.edges.get().map(|v| px(v as f32 / scale));
        let covered = px(self.covered.get() as f32 / scale);
        WindowInsets {
            safe_area: Edges { left, top, right, bottom: (bottom - covered).max(px(0.)) },
            ime: Edges { bottom: covered, ..Edges::default() },
            ..WindowInsets::default()
        }
    }

    fn tell_insets(&self) {
        let insets = self.insets();
        self.insets_changed.with(|callback| callback(insets));
    }

    /// Back is Escape to the app, once the keyboard is out of the way. Unclaimed, the system sends the app to the
    /// background.
    pub(crate) fn handle_back(&self) -> bool {
        if self.covered.get() != 0 {
            java::show_keyboard(&self.app, false);
            return true;
        }
        let mut taken = false;
        for event in text::key("escape", None, Modifiers::default()) {
            taken |= self.dispatch(event).is_some_and(|result| !result.propagate);
        }
        taken
    }

    // Lifecycle and geometry, called by the event loop

    /// `InitWindow`: a new native window after the previous one was terminated.
    pub(crate) fn surface_created(&self) {
        let Some(native) = self.app.native_window() else {
            return;
        };
        let raw = RawWindow(native);
        let size = physical_size(&raw);
        let instance = match self.gpu_context.borrow().as_ref() {
            Some(context) => context.instance.clone(),
            None => {
                log::error!("the GPU context is gone, cannot recreate the surface");
                return;
            }
        };
        let result = self.renderer.borrow_mut().replace_surface(
            &raw,
            WgpuSurfaceConfig { size, transparent: false, preferred_present_mode: None },
            &instance,
        );
        if let Err(error) = result {
            log::error!("failed to recreate the surface: {error:#}");
            return;
        }
        *self.native.borrow_mut() = Some(raw);
        self.apply_geometry(size);
        self.set_visibility(WindowVisibility::Visible);
        self.force_next_frame.set(true);
        self.want_frame();
    }

    /// `TerminateWindow`: the native window is going away; the surface must not outlive it.
    pub(crate) fn surface_destroyed(&self) {
        self.fingers.borrow_mut().cancel(self.now(), &mut |event| self.answer(event));
        self.renderer.borrow_mut().unconfigure_surface();
        self.native.borrow_mut().take();
        self.set_visibility(WindowVisibility::Hidden);
    }

    /// Size, density, insets or theme may have changed.
    pub(crate) fn geometry_changed(&self) {
        let size = self.native.borrow().as_ref().map(physical_size);
        if let Some(size) = size {
            self.apply_geometry(size);
        }
        self.appearance_changed.with(|callback| callback());
    }

    fn apply_geometry(&self, size: Size<DevicePixels>) {
        let scale = display::scale_factor(&self.app, self.font.get(), size.width.0, size.height.0);
        let bounds = logical_bounds(size, scale, self.covered.get());
        if bounds == self.bounds.get() && scale == self.scale.get() {
            return;
        }
        self.renderer.borrow_mut().update_drawable_size(size);
        self.bounds.set(bounds);
        self.scale.set(scale);
        self.tell_insets();
        self.resize.with(|callback| callback(bounds.size, scale));
        self.force_next_frame.set(true);
        self.want_frame();
    }

    pub(crate) fn set_active(&self, active: bool) {
        if self.active.replace(active) != active {
            self.active_status.with(|callback| callback(active));
            self.want_frame();
        }
    }

    fn set_visibility(&self, visibility: WindowVisibility) {
        if self.visibility.replace(visibility) != visibility {
            self.visibility_changed.with(|callback| callback(visibility));
        }
    }

    /// `RedrawNeeded` and activity resume: present the current content again.
    pub(crate) fn request_redraw(&self) {
        self.force_next_frame.set(true);
        self.want_frame();
    }

    /// The activity is being destroyed.
    pub(crate) fn close(&self) {
        if let Some(callback) = self.close.take() {
            callback();
        }
    }
}

/// The surface's size in physical pixels.
fn physical_size(window: &RawWindow) -> Size<DevicePixels> {
    Size { width: DevicePixels(window.0.width()), height: DevicePixels(window.0.height()) }
}

fn logical_bounds(size: Size<DevicePixels>, scale: f32, covered: i32) -> Bounds<Pixels> {
    Bounds {
        origin: Point::default(),
        size: Size {
            width: px(size.width.0 as f32 / scale),
            height: px((size.height.0 - covered).max(1) as f32 / scale),
        },
    }
}

pub(crate) struct AndroidWindow {
    shared: Rc<WindowShared>,
}

impl AndroidWindow {
    pub(crate) fn new(shared: Rc<WindowShared>) -> Self {
        Self { shared }
    }
}

impl Drop for AndroidWindow {
    fn drop(&mut self) {
        // Release the surface before the native window can go away.
        self.shared.renderer.borrow_mut().destroy();
    }
}

impl rwh::HasWindowHandle for AndroidWindow {
    fn window_handle(&self) -> Result<rwh::WindowHandle<'_>, rwh::HandleError> {
        let native = self.shared.native.borrow();
        let window = native.as_ref().ok_or(rwh::HandleError::Unavailable)?;
        let handle = rwh::AndroidNdkWindowHandle::new(window.0.ptr().cast());
        // Safety: the pointer is the activity's window, valid until `TerminateWindow`, which the
        // platform handles before the window is released; callers only use the handle briefly.
        Ok(unsafe { rwh::WindowHandle::borrow_raw(handle.into()) })
    }
}

impl rwh::HasDisplayHandle for AndroidWindow {
    fn display_handle(&self) -> Result<rwh::DisplayHandle<'_>, rwh::HandleError> {
        Ok(rwh::DisplayHandle::android())
    }
}

impl PlatformWindow for AndroidWindow {
    fn bounds(&self) -> Bounds<Pixels> {
        self.shared.bounds.get()
    }

    fn is_maximized(&self) -> bool {
        false
    }

    fn window_bounds(&self) -> WindowBounds {
        WindowBounds::Fullscreen(self.shared.bounds.get())
    }

    fn content_size(&self) -> Size<Pixels> {
        self.shared.bounds.get().size
    }

    // The activity's window is always the whole screen.
    fn resize(&mut self, _size: Size<Pixels>) {}

    fn scale_factor(&self) -> f32 {
        self.shared.scale.get()
    }

    fn appearance(&self) -> WindowAppearance {
        appearance_of(&self.shared.app)
    }

    fn display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        Some(self.shared.display.clone())
    }

    fn mouse_position(&self) -> Point<Pixels> {
        self.shared.pointer.get()
    }

    fn modifiers(&self) -> Modifiers {
        self.shared.modifiers.get()
    }

    fn capslock(&self) -> Capslock {
        Capslock::default()
    }

    fn set_input_handler(&mut self, input_handler: PlatformInputHandler) {
        self.shared.input_handler.set(input_handler);
    }

    fn take_input_handler(&mut self) -> Option<PlatformInputHandler> {
        self.shared.input_handler.take()
    }

    fn prompt(
        &self,
        _level: PromptLevel,
        _msg: &str,
        _detail: Option<&str>,
        _answers: &[PromptButton],
    ) -> Option<oneshot::Receiver<usize>> {
        None
    }

    fn activate(&self) {}

    fn is_active(&self) -> bool {
        self.shared.active.get()
    }

    fn visibility(&self) -> WindowVisibility {
        self.shared.visibility.get()
    }

    fn is_hovered(&self) -> bool {
        false
    }

    fn background_appearance(&self) -> WindowBackgroundAppearance {
        WindowBackgroundAppearance::Opaque
    }

    fn set_title(&mut self, _title: &str) {}

    fn set_background_appearance(&self, _background_appearance: WindowBackgroundAppearance) {}

    fn minimize(&self) {}

    fn zoom(&self) {}

    fn toggle_fullscreen(&self) {}

    fn is_fullscreen(&self) -> bool {
        true
    }

    fn frame_waker(&self) -> Option<Rc<dyn Fn()>> {
        // Weak: the waker lives in GPUI's invalidator, which the frame callback also holds.
        let shared = Rc::downgrade(&self.shared);
        Some(Rc::new(move || {
            if let Some(shared) = shared.upgrade() {
                shared.want_frame();
            }
        }))
    }

    fn schedule_frame(&self) {
        self.shared.want_frame();
    }

    fn on_request_frame(&self, callback: Box<dyn FnMut(RequestFrameOptions)>) {
        self.shared.request_frame.set(callback);
    }

    fn on_input(&self, callback: Box<dyn FnMut(PlatformInput) -> DispatchEventResult>) {
        self.shared.input.set(callback);
    }

    fn on_active_status_change(&self, callback: Box<dyn FnMut(bool)>) {
        self.shared.active_status.set(callback);
    }

    fn on_visibility_change(&self, callback: Box<dyn FnMut(WindowVisibility)>) {
        self.shared.visibility_changed.set(callback);
    }

    fn on_hover_status_change(&self, _callback: Box<dyn FnMut(bool)>) {}

    fn on_resize(&self, callback: Box<dyn FnMut(Size<Pixels>, f32)>) {
        self.shared.resize.set(callback);
    }

    fn insets(&self) -> WindowInsets {
        self.shared.insets()
    }

    fn on_insets_changed(&self, callback: Box<dyn FnMut(WindowInsets)>) {
        self.shared.insets_changed.set(callback);
    }

    fn on_moved(&self, _callback: Box<dyn FnMut()>) {}

    fn on_display_changed(&self, _callback: Box<dyn FnMut()>) {}

    fn on_should_close(&self, _callback: Box<dyn FnMut() -> bool>) {}

    fn on_hit_test_window_control(&self, _callback: Box<dyn FnMut() -> Option<gpui::WindowControlArea>>) {}

    fn on_close(&self, callback: Box<dyn FnOnce()>) {
        self.shared.close.set(callback);
    }

    fn on_appearance_changed(&self, callback: Box<dyn FnMut()>) {
        self.shared.appearance_changed.set(callback);
    }

    fn draw(&self, scene: &Scene) {
        let mut renderer = self.shared.renderer.borrow_mut();
        if renderer.device_lost() {
            let native = self.shared.native.borrow().clone();
            if let Some(native) = native {
                if let Err(error) = renderer.recover(&native) {
                    log::warn!("GPU recovery failed, retrying on the next frame: {error:#}");
                }
            }
            self.shared.force_next_frame.set(true);
            self.shared.want_frame();
            return;
        }
        if !renderer.draw(scene) {
            log::debug!("a frame was not presented");
        }
        if renderer.needs_redraw() {
            self.shared.force_next_frame.set(true);
            self.shared.want_frame();
        }
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.shared.renderer.borrow().sprite_atlas().clone()
    }

    // Subpixel text assumes a fixed pixel grid; phones rotate and use OLED panels.
    fn is_subpixel_rendering_supported(&self) -> bool {
        false
    }

    fn gpu_specs(&self) -> Option<GpuSpecs> {
        self.shared.renderer.borrow().gpu_specs()
    }

    fn update_ime_position(&self, _bounds: Bounds<Pixels>) {}

    fn show_soft_keyboard(&self) {
        self.shared.keyboard.borrow_mut().ask();
    }

    fn hide_soft_keyboard(&self) {
        self.shared.keyboard.borrow_mut().rest();
    }
}
