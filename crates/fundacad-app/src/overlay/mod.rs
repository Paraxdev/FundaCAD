//! What floats over the whole workspace: menus (the menu bar's and right click ones), the command palette, the
//! confirm dialog and the toasts. One entity holds them, the shell draws it last, and anything opened through the
//! functions here takes the keyboard until it closes.

mod confirm;
#[cfg(test)]
#[path = "confirm_layout_tests.rs"]
mod confirm_layout_tests;
#[cfg(test)]
#[path = "held_tests.rs"]
mod held_tests;
#[cfg(test)]
#[path = "keys_tests.rs"]
mod keys_tests;
mod menu;
pub(crate) mod menubar;
#[cfg(test)]
#[path = "modal_layer_tests.rs"]
mod modal_layer_tests;

mod notice;
#[cfg(test)]
#[path = "notice_tests.rs"]
mod notice_tests;
mod palette;
pub mod radial;
mod score;
#[cfg(test)]
#[path = "submenu_tests.rs"]
mod submenu_tests;
#[cfg(test)]
#[path = "palette_toasts_menus_tests.rs"]
mod tests;
mod toast;

use std::collections::VecDeque;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::InputState;

pub use confirm::Choice;
pub use menu::{MenuItem, MenuRow, Run as RowRun};
pub use menubar::{menubar, menus_in_one};
pub use notice::{notice_slot, say_whole};
pub use toast::{Kind as ToastKind, NoticeTime, Toast, ToastAction, NOTICE_TIME_KEY};

use crate::commands::MODAL;
use crate::theme::ActiveTheme as _;
use crate::ui::reach;

/// Drawn here rather than with gpui-kit's menu, dialog and notification: those carry the kit's own look and focus rules,
/// these copy FundaCAD 1's (ContextMenu.vue, ConfirmDialog.vue, the toast stack), give the keyboard back to where it
/// was, and keep the table's keys waiting through the `Modal` key context.
pub struct Overlay {
    menu: Option<menu::OpenMenu>,
    radial: Option<radial::Ring>,
    palette: Option<palette::Palette>,
    confirm: Option<confirm::Confirm>,
    /// Asked while a held question was open, each shown once the one before it is answered.
    waiting: VecDeque<confirm::Confirm>,
    toasts: toast::Stack,
    /// The newest message, without its button, and its console entry, for Show Last Message.
    last: Option<(Toast, Option<u64>)>,
    notice: notice::Slot,
    focus: FocusHandle,
    /// Where the keyboard was before the first overlay opened, given back when the last one closes.
    restore: Option<FocusHandle>,
    /// A press outside the open bar menu closed it, so the same press on its own title must not open it again.
    closed_by: Option<(usize, Point<Pixels>)>,
}

struct Handle(WeakEntity<Overlay>);

impl Global for Handle {}

pub fn init(cx: &mut App) {
    palette::bind(cx);
    confirm::bind(cx);
    crate::commands::register(
        cx,
        "show-last-message",
        crate::i18n::Label::Command("command.showLastMessage"),
        crate::commands::Group::View,
        |_, cx| show_last(cx),
    );
    crate::shell::render_dock::source_picker::bind(cx);
}

/// Made with the shell, which draws it.
pub fn new(cx: &mut App) -> Entity<Overlay> {
    let overlay = cx.new(|cx| Overlay {
        menu: None,
        radial: None,
        palette: None,
        confirm: None,
        waiting: VecDeque::new(),
        toasts: toast::Stack::default(),
        last: None,
        notice: notice::Slot::default(),
        focus: cx.focus_handle(),
        restore: None,
        closed_by: None,
    });
    cx.set_global(Handle(overlay.downgrade()));
    overlay
}

fn handle(cx: &App) -> Option<Entity<Overlay>> {
    cx.try_global::<Handle>()?.0.upgrade()
}

/// Shows a toast. Before the shell is up it is only logged.
pub fn toast(cx: &mut App, toast: Toast) {
    let level = match toast.kind {
        toast::Kind::Error => log::Level::Error,
        toast::Kind::Warning => log::Level::Warn,
        toast::Kind::Info => log::Level::Info,
    };
    crate::diag::trail::told(level, &toast.message);
    let entry = crate::diag::entries::notice(level, &toast.message);
    let Some(overlay) = handle(cx) else { return };
    crate::shell::announce::toast(&toast, cx);
    overlay.update(cx, |o, cx| {
        o.last = Some((Toast { action: None, never: None, ..toast.clone() }, entry));
        o.push_toast(toast, entry, cx)
    });
}

/// Shows the newest message again. Its button is gone, the step it would undo may be too.
fn show_last(cx: &mut App) {
    let Some(overlay) = handle(cx) else { return };
    overlay.update(cx, |o, cx| {
        let (last, entry) = o.last.clone().unwrap_or_else(|| (Toast::info(crate::i18n::t("toast.noMessages")), None));
        crate::shell::announce::toast(&last, cx);
        o.push_toast(last, entry, cx)
    });
}

/// Asks a question. The answer is the index of the choice picked, None when it was cancelled with Escape.
pub fn confirm(
    window: &mut Window,
    cx: &mut App,
    question: impl Into<SharedString>,
    choices: Vec<Choice>,
) -> async_channel::Receiver<Option<usize>> {
    ask(window, cx, question.into(), choices, false, None, None)
}

/// [`confirm`] that stands only while `still` holds for `of`: one that had to wait and finds it gone by its turn is
/// answered with `otherwise` unasked.
pub fn confirm_while<T: 'static>(
    window: &mut Window,
    cx: &mut App,
    question: impl Into<SharedString>,
    choices: Vec<Choice>,
    of: &Entity<T>,
    still: fn(&T) -> bool,
    otherwise: usize,
) -> async_channel::Receiver<Option<usize>> {
    let of = of.clone();
    let waited: Waited = Box::new(move |window, cx| {
        let watch = cx.observe_in(&of, window, |o, _, window, cx| {
            o.answer_moot(window, cx);
        });
        confirm::Moot { gone: Box::new(move |cx| !still(of.read(cx))), answer: otherwise, _watch: watch }
    });
    ask(window, cx, question.into(), choices, false, Some(waited), None)
}

/// A question no later one may replace, as a replaced one reads as cancelled: those wait for its answer.
pub fn confirm_held(
    window: &mut Window,
    cx: &mut App,
    question: impl Into<SharedString>,
    choices: Vec<Choice>,
) -> async_channel::Receiver<Option<usize>> {
    ask(window, cx, question.into(), choices, true, None, None)
}

/// [`confirm_held`] with a field for a secret, which its first choice takes. The field holds it once that is picked.
pub fn confirm_secret(
    window: &mut Window,
    cx: &mut App,
    question: impl Into<SharedString>,
    choices: Vec<Choice>,
) -> (async_channel::Receiver<Option<usize>>, Entity<InputState>) {
    let input = cx.new(|cx| InputState::new(window, cx).masked(true));
    (ask(window, cx, question.into(), choices, true, None, Some(input.clone())), input)
}

type Waited = Box<dyn FnOnce(&mut Window, &mut Context<Overlay>) -> confirm::Moot>;

fn ask(
    window: &mut Window,
    cx: &mut App,
    question: SharedString,
    choices: Vec<Choice>,
    held: bool,
    waited: Option<Waited>,
    field: Option<Entity<InputState>>,
) -> async_channel::Receiver<Option<usize>> {
    let (tx, rx) = async_channel::bounded(1);
    match handle(cx) {
        Some(overlay) => overlay.update(cx, |o, cx| {
            let mut next = confirm::Confirm::new(question, choices, tx);
            next.held = held;
            next.field = field.map(|f| confirm::Entry::new(f, window, cx));
            if o.confirm.as_ref().is_some_and(|c| c.held) {
                next.moot = waited.map(|w| w(window, cx));
                o.waiting.push_back(next);
            } else {
                o.take_keyboard(window, cx);
                o.confirm = Some(next);
                o.tell_question(cx);
                o.enter_field(window, cx);
                cx.notify();
            }
        }),
        None => {
            let _ = tx.try_send(None);
        }
    }
    rx
}

/// A window with the overlay up, for tests that ask, toast or run commands. Keep the overlay alive while it is used.
#[cfg(test)]
pub fn test_window(app: &mut TestAppContext) -> (&mut VisualTestContext, Entity<Overlay>) {
    let cx = app.add_empty_window();
    let overlay = cx.update(|_, cx| new(cx));
    (cx, overlay)
}

/// Whether a question waits for its answer.
pub fn question_up(cx: &App) -> bool {
    handle(cx).is_some_and(|o| o.read(cx).confirm.is_some())
}

/// The question asked now and its choices, for tests.
#[cfg(test)]
pub fn asking(cx: &App) -> Option<(SharedString, Vec<SharedString>)> {
    let o = handle(cx)?;
    let c = o.read(cx).confirm.as_ref()?;
    Some((c.question.clone(), c.choices.iter().map(|c| c.label.clone()).collect()))
}

/// The title bar's error notice now and how many errors it counts, for tests.
#[cfg(test)]
pub fn notice(cx: &App) -> Option<(SharedString, u32)> {
    let o = handle(cx)?;
    let n = o.read(cx).notice.current.as_ref()?;
    Some((n.message.clone(), n.count))
}

/// The messages of the toasts shown now, oldest first, for tests.
#[cfg(test)]
pub fn toasts(cx: &App) -> Vec<SharedString> {
    handle(cx).map_or_else(Vec::new, |o| o.read(cx).toasts.items.iter().map(|i| i.toast.message.clone()).collect())
}

/// Presses the button of the newest toast, for tests.
#[cfg(test)]
pub fn press_toast(window: &mut Window, cx: &mut App) {
    let item = handle(cx).and_then(|o| o.update(cx, |o, _| o.toasts.items.pop())).expect("a toast is up");
    (item.toast.action.expect("it has a button").run)(window, cx);
}

/// Presses Do not show again on the newest toast, for tests.
#[cfg(test)]
pub fn refuse_toast(cx: &mut App) {
    let item = handle(cx).and_then(|o| o.update(cx, |o, _| o.toasts.items.pop())).expect("a toast is up");
    (item.toast.never.expect("it can be told never to come again"))(cx);
}

/// Presses a key on the question asked now, as GPUI names it ("enter", "escape", "right"), for tests.
#[cfg(test)]
pub fn press(window: &mut Window, cx: &mut App, key: &str) {
    if let Some(o) = handle(cx) {
        o.update(cx, |o, cx| o.confirm_key(key, window, cx));
    }
}

/// Types into the field of the question asked now, for tests.
#[cfg(test)]
pub fn fill(window: &mut Window, cx: &mut App, value: &str) {
    let field = handle(cx).and_then(|o| Some(o.read(cx).confirm.as_ref()?.field.as_ref()?.input.clone()));
    field.expect("the question has a field").update(cx, |s, cx| s.set_value(value, window, cx));
}

/// A right click menu at `position`, a point of the area being drawn or acted on.
pub fn open_menu(window: &mut Window, cx: &mut App, position: Point<Pixels>, rows: Vec<MenuRow>) {
    let Some(overlay) = handle(cx) else { return };
    let at = menu::At::Point(window.from_area_at(position));
    overlay.update(cx, |o, cx| o.open_menu(menu::OpenMenu::new(rows, at), window, cx));
}

/// A menu at `position` that tells `on_active` which row is lit, as the edge choice lights the edge a row names.
pub fn open_menu_lit(
    window: &mut Window,
    cx: &mut App,
    position: Point<Pixels>,
    rows: Vec<MenuRow>,
    on_active: menu::OnActive,
) {
    let Some(overlay) = handle(cx) else { return };
    let mut menu = menu::OpenMenu::new(rows, menu::At::Point(window.from_area_at(position)));
    menu.on_active = Some(on_active);
    overlay.update(cx, |o, cx| o.open_menu(menu, window, cx));
}

/// Closes the open menu if it is a lit one, as the edge choice's is when a rebuild renumbers the edges it names.
pub fn close_menu_lit(window: &mut Window, cx: &mut App) {
    let Some(overlay) = handle(cx) else { return };
    overlay.update(cx, |o, cx| {
        if o.menu.as_ref().is_some_and(|m| m.on_active.is_some()) {
            o.close_menu(window, cx);
        }
    });
}

/// Closes the open menu or ring, whose rows name what the document they were opened over holds.
pub fn close_menus(window: &mut Window, cx: &mut App) {
    let Some(overlay) = handle(cx) else { return };
    overlay.update(cx, |o, cx| {
        o.close_menu(window, cx);
        o.close_radial(window, cx);
    });
}

pub fn menu_open(cx: &App) -> bool {
    handle(cx).is_some_and(|o| o.read(cx).menu.is_some())
}

/// Opens the menu bar's menu at `i`, File first.
pub fn open_bar(window: &mut Window, cx: &mut App, i: usize) {
    let Some(overlay) = handle(cx) else { return };
    overlay.update(cx, |o, cx| o.open_bar(i, window, cx));
}

pub fn toggle_palette(window: &mut Window, cx: &mut App) {
    let Some(overlay) = handle(cx) else { return };
    overlay.update(cx, |o, cx| {
        if o.palette.is_some() {
            o.close_palette(window, cx);
        } else {
            o.take_keyboard(window, cx);
            o.palette = Some(palette::Palette::new(window, cx));
        }
        cx.notify();
    });
}

impl Overlay {
    pub(crate) fn has_notice(&self) -> bool {
        self.notice.current.is_some()
    }

    fn modal(&self) -> bool {
        self.menu.is_some() || self.radial.is_some() || self.palette.is_some() || self.confirm.is_some()
    }

    fn take_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.modal() {
            self.restore = window.focused(cx).filter(|f| *f != self.focus);
        }
        window.focus(&self.focus, cx);
    }

    /// Gives the keyboard back once nothing is open.
    fn release_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal() {
            if self.palette.is_none() {
                window.focus(&self.focus, cx);
            }
            return;
        }
        match self.restore.take() {
            Some(f) => window.focus(&f, cx),
            None => window.blur(cx),
        }
        cx.notify();
    }

    /// `entry` is the console's, which an error leads to.
    fn push_toast(&mut self, toast: Toast, entry: Option<u64>, cx: &mut Context<Self>) {
        if toast.kind == toast::Kind::Error {
            self.show_notice(toast, entry, cx);
            return;
        }
        let hold = toast.hold();
        let (id, generation) = self.toasts.push_at(toast, Some(cx.background_executor().now()));
        let mut arms = self.toasts.resume_due();
        arms.extend(hold.map(|hold| (id, generation, hold)));
        self.arm_toasts(arms, cx);
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let tab = reach::tab(event);
        if tab.is_some() {
            cx.stop_propagation();
        }
        if self.confirm.is_some() {
            self.confirm_key(if tab == Some(true) { "shift-tab" } else { key }, window, cx);
        } else if self.menu.is_some() {
            let typed = &event.keystroke;
            let letter = typed.key_char.as_deref().unwrap_or(key);
            match letter.chars().next().filter(|c| c.is_alphanumeric() && letter.chars().count() == 1) {
                Some(c) if !(typed.modifiers.control || typed.modifiers.platform) => self.menu_letter(c, cx),
                _ => self.menu_key(key, window, cx),
            }
        } else if self.radial.is_some() {
            self.radial_key(key, window, cx);
        }
    }
}

impl Render for Overlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let t = &t;
        let modal = self.modal();
        let mut context = KeyContext::default();
        context.add(MODAL);
        context.add(reach::OWNS_TAB);
        div()
            .absolute()
            .inset_0()
            .when(modal, |d| {
                d.track_focus(&self.focus)
                    .key_context(context)
                    .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.on_key(e, window, cx)))
                    .on_key_up(cx.listener(|this, e: &KeyUpEvent, window, cx| this.radial_key_up(e, window, cx)))
            })
            .child(self.render_toasts(t, window, cx))
            .when_some(self.render_point_menu(t, window, cx), |d, m| d.child(m))
            .when_some(self.render_radial(t, cx), |d, r| d.child(r))
            .when_some(self.render_palette(t, window, cx), |d, p| d.child(p))
            .when_some(self.render_confirm(t, window, cx), |d, c| d.child(c))
    }
}
