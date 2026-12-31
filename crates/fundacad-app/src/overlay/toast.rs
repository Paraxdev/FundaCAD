//! Toasts, FundaCAD 1's stores/toasts.ts: a bottom centre stack of at most three, a fourth pushing out the oldest one
//! without a button, so a pending Undo is the last to go.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, SharedString, Window};

use crate::motion::Leave;

pub const MAX: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Info,
    Warning,
    Error,
}

#[derive(Clone)]
pub struct ToastAction {
    pub label: SharedString,
    pub icon: &'static str,
    pub run: Rc<dyn Fn(&mut Window, &mut App)>,
}

pub const NOTICE_TIME_KEY: &str = "a11y.noticeTime";
const LONGER: u32 = 3;

/// How long a toast or the title bar notice stays, FundaCAD 1's ui/noticeTime.ts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoticeTime {
    #[default]
    Normal,
    Longer,
    UntilDismissed,
}

impl NoticeTime {
    pub const ALL: [NoticeTime; 3] = [NoticeTime::Normal, NoticeTime::Longer, NoticeTime::UntilDismissed];

    pub fn id(self) -> &'static str {
        match self {
            NoticeTime::Normal => "normal",
            NoticeTime::Longer => "longer",
            NoticeTime::UntilDismissed => "until-dismissed",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.id() == id)
    }

    pub fn saved() -> Self {
        crate::settings::read::<String>(NOTICE_TIME_KEY).and_then(|id| Self::parse(&id)).unwrap_or_default()
    }

    /// `normal` as chosen, None for no timer.
    pub fn stretch(self, normal: Duration) -> Option<Duration> {
        match self {
            NoticeTime::Normal => Some(normal),
            NoticeTime::Longer => Some(normal * LONGER),
            NoticeTime::UntilDismissed => None,
        }
    }
}

#[derive(Clone)]
pub struct Toast {
    pub message: SharedString,
    pub kind: Kind,
    pub action: Option<ToastAction>,
    /// A second button that keeps this toast away from now on.
    pub never: Option<Rc<dyn Fn(&mut App)>>,
    /// A time of its own, which only ever lengthens the kind's.
    pub own: Option<Duration>,
}

impl Toast {
    pub fn info(message: impl Into<SharedString>) -> Self {
        Self { message: message.into(), kind: Kind::Info, action: None, never: None, own: None }
    }

    pub fn warning(message: impl Into<SharedString>) -> Self {
        Self { message: message.into(), kind: Kind::Warning, action: None, never: None, own: None }
    }

    pub fn error(message: impl Into<SharedString>) -> Self {
        Self { message: message.into(), kind: Kind::Error, action: None, never: None, own: None }
    }

    /// A button, such as Undo, that runs `run` and closes the toast.
    pub fn with_action(
        mut self,
        icon: &'static str,
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some(ToastAction { label: label.into(), icon, run: Rc::new(run) });
        self
    }

    /// A Do not show again button, `run` remembers the answer.
    pub fn or_never(mut self, run: impl Fn(&mut App) + 'static) -> Self {
        self.never = Some(Rc::new(run));
        self
    }

    pub fn lasting(mut self, time: Duration) -> Self {
        self.own = Some(time);
        self
    }

    /// None stays until dismissed. An error is the title bar notice instead.
    pub fn hold(&self) -> Option<Duration> {
        let ms = match (self.action.is_some(), self.kind) {
            (true, _) => 15000,
            (false, Kind::Warning) => 8000,
            (false, Kind::Info) => 5000,
            (false, Kind::Error) => super::notice::HOLD.as_millis() as u64,
        };
        NoticeTime::saved().stretch(Duration::from_millis(ms).max(self.own.unwrap_or_default()))
    }

    fn same(&self, other: &Toast) -> bool {
        self.message == other.message
            && self.kind == other.kind
            && self.action.as_ref().map(|a| &a.label) == other.action.as_ref().map(|a| &a.label)
    }
}

pub struct Item {
    pub id: u64,
    pub toast: Toast,
    /// Bumped when the same toast comes again, so the timer of the earlier push lets it be.
    pub generation: u64,
}

#[derive(Default)]
pub struct Stack {
    pub items: Vec<Item>,
    /// Gone from `items` and fading out, `.toast-out`, each with the place it held.
    leaving: Vec<(usize, Item, Leave)>,
    next: u64,
    /// The card under the pointer, which holds every timer, as FundaCAD 1's stack pauses while hovered.
    hovered: Option<u64>,
    resume_due: bool,
}

/// A toast's id, generation and hold, for a timer to expire it by.
pub type Arm = (u64, u64, Duration);

fn clock(cx: &App) -> Instant {
    cx.background_executor().now()
}

impl Stack {
    #[cfg(test)]
    pub fn push(&mut self, toast: Toast) -> (u64, u64) {
        self.push_at(toast, None)
    }

    /// The id and generation the timer expires it by. The same toast showing already starts its time again.
    /// One pushed out by [`MAX`] fades from `now`, without a clock it just goes.
    pub fn push_at(&mut self, toast: Toast, now: Option<Instant>) -> (u64, u64) {
        if let Some(same) = self.items.iter_mut().find(|i| i.toast.same(&toast)) {
            same.toast = toast;
            same.generation += 1;
            return (same.id, same.generation);
        }
        while self.items.len() >= MAX {
            let gone = self.items.iter().position(|i| i.toast.action.is_none()).unwrap_or(0);
            self.leave(gone, now);
        }
        self.next += 1;
        self.items.push(Item { id: self.next, toast, generation: 0 });
        (self.next, 0)
    }

    #[cfg(test)]
    pub fn dismiss(&mut self, id: u64) -> bool {
        self.dismiss_fading(id, None)
    }

    /// Dismisses it and fades it out where it stood.
    pub fn dismiss_fading(&mut self, id: u64, cx: Option<&App>) -> bool {
        match self.items.iter().position(|i| i.id == id) {
            Some(at) => {
                self.leave(at, cx.map(clock));
                true
            }
            None => false,
        }
    }

    fn leave(&mut self, at: usize, now: Option<Instant>) {
        let item = self.items.remove(at);
        if self.hovered == Some(item.id) {
            self.hovered = None;
            self.resume_due = true;
        }
        if let Some(now) = now {
            self.leaving.push((at, item, Leave::since(now)));
        }
    }

    #[cfg(test)]
    pub fn leaving(&self) -> Vec<u64> {
        self.leaving.iter().map(|(_, i, _)| i.id).collect()
    }

    /// Removes the toast if no later push of it started its time again.
    pub fn expire(&mut self, id: u64, generation: u64, cx: Option<&App>) -> bool {
        if self.hovered.is_some() {
            return false;
        }
        match self.items.iter().position(|i| i.id == id && i.generation == generation) {
            Some(at) => {
                self.leave(at, cx.map(clock));
                true
            }
            None => false,
        }
    }
}

impl Stack {
    /// The timers to start when the pointer leaves the hovered card: each toast gets its whole hold again, as
    /// FundaCAD 1's resume() arms them afresh.
    pub fn hover(&mut self, id: u64, on: bool) -> Vec<Arm> {
        if on {
            self.hovered = Some(id);
        } else if self.hovered == Some(id) {
            self.hovered = None;
            self.resume_due = true;
        }
        self.resume_due()
    }

    /// The timers to start once the hovered card went away under the pointer.
    pub fn resume_due(&mut self) -> Vec<Arm> {
        if !std::mem::take(&mut self.resume_due) || self.hovered.is_some() {
            return Vec::new();
        }
        self.items
            .iter_mut()
            .filter_map(|i| {
                i.generation += 1;
                Some((i.id, i.generation, i.toast.hold()?))
            })
            .collect()
    }
}

impl super::Overlay {
    pub(super) fn arm_toasts(&mut self, arms: Vec<Arm>, cx: &mut gpui::Context<Self>) {
        for (id, generation, hold) in arms {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(hold).await;
                let _ = this.update(cx, |o, cx| {
                    if o.toasts.expire(id, generation, Some(&**cx)) {
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    /// `.toast-stack`: bottom centre of the stretch the cards leave free, newest last. A toast pops in, `.toast`,
    /// and fades out where it stood.
    pub(super) fn render_toasts(
        &mut self,
        t: &crate::theme::Theme,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> gpui::AnyElement {
        use crate::theme::{S_2, T_TOAST_OUT};
        use gpui::*;
        // Over the status line and the tool's prompt pill, in the same free stretch of the row, so none runs into another
        // or the rail.
        let (left, right) = crate::shell::status::span(crate::shell::stage_w(window));
        let dock = crate::shell::dock_reserved();
        let (left, right) = (left + dock.0, right + dock.1);
        let clear = crate::shell::tool_chrome::pill::prompt_clear(window.viewport_size().height / px(1.));
        let bottom = px(64.).max(crate::shell::status::reach()).max(px(clear));
        let mut stack = div()
            .absolute()
            .bottom(bottom)
            .left(px(left))
            .right(px(right))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(S_2));
        let mut leaving: Vec<(usize, AnyElement)> = Vec::new();
        self.toasts.leaving.retain_mut(|(at, item, leave)| match leave.opacity(T_TOAST_OUT, window, cx) {
            Some(o) => {
                leaving.push((*at, toast_card(t, item, false, cx).opacity(o).into_any_element()));
                true
            }
            None => false,
        });
        let mut shown: Vec<AnyElement> = self
            .toasts
            .items
            .iter()
            .map(|item| {
                let id = item.id;
                let el = toast_card(t, item, true, cx).on_hover(cx.listener(move |this, on: &bool, _, cx| {
                    let arms = this.toasts.hover(id, *on);
                    this.arm_toasts(arms, cx);
                }));
                crate::motion::pop_in(("toast-in", item.id), el).into_any_element()
            })
            .collect();
        // Reversed, so each removal is undone in turn and two that left one after another keep their order.
        for (at, el) in leaving.into_iter().rev() {
            shown.insert(at.min(shown.len()), el);
        }
        stack = stack.children(shown);
        stack.into_any_element()
    }
}

impl super::Overlay {
    fn dismiss_toast(&mut self, id: u64, cx: &mut gpui::Context<Self>) {
        if self.toasts.dismiss_fading(id, Some(&**cx)) {
            let arms = self.toasts.resume_due();
            self.arm_toasts(arms, cx);
            cx.notify();
        }
    }
}

/// A card on its way out is not `live`: it keeps its look and lets clicks through.
fn toast_card(
    t: &crate::theme::Theme,
    item: &Item,
    live: bool,
    cx: &mut gpui::Context<super::Overlay>,
) -> gpui::Stateful<gpui::Div> {
    use crate::theme::{FS_BODY, R_LG, S_2, S_3, S_4};
    use crate::ui::tokens::focus_outline;
    use gpui::prelude::FluentBuilder as _;
    use gpui::*;
    let id = item.id;
    let border: Hsla = match item.toast.kind {
        Kind::Info => t.line.into(),
        Kind::Warning => rgb(0xd2a83b).into(),
        Kind::Error => t.error.into(),
    };
    let bg: Hsla = if item.toast.kind == Kind::Error { t.error_tint.into() } else { t.panel_2.into() };
    let text = div().debug_selector(|| "toast-text".into()).child(item.toast.message.clone());
    let action = item.toast.action.clone().map(|a| toast_link(t, ("toast-action", id), a, id, live, cx));
    let never = item.toast.never.clone().map(|run| {
        let label = crate::i18n::t("toast.never").into();
        let a = ToastAction { label, icon: "mute", run: Rc::new(move |_, cx| run(cx)) };
        toast_link(t, ("toast-never", id), a, id, live, cx)
    });
    crate::ui::text(t, FS_BODY)
        .id(("toast", id))
        .when(live, |d| d.occlude())
        .flex()
        .items_center()
        .gap(px(S_4))
        .max_w(px(560.))
        .py(px(S_3))
        .px(px(S_4))
        .rounded(px(R_LG))
        .squircle()
        .bg(bg)
        .border_1()
        .border_color(border)
        .shadow(t.shadow_3.clone())
        .map(|d| match never {
            None => d.child(text.flex_1().min_w_0()).children(action),
            // Two buttons beside the text leave a phone no room for it.
            Some(never) => {
                let links = div().flex().flex_wrap().gap(px(S_2)).children(action).child(never);
                let lines = div().flex_1().min_w_0().flex().flex_col().gap(px(S_2)).child(text).child(links);
                // A card sized by its content takes the buttons for one line and runs out of the window.
                d.when(crate::ui::compact::on(), |d| d.w_full()).child(lines)
            }
        })
        .when(item.toast.hold().is_none(), |d| {
            let ring = focus_outline(t);
            let close = crate::ui::icon_button(t, ("toast-dismiss", id), "close", 24., 12., t.text_dim)
                .debug_selector(|| "toast-dismiss".into());
            d.child(close.when(live, |b| {
                b.tab_index(0)
                    .focus_visible(|s| s.shadow(ring))
                    .cursor_pointer()
                    .tooltip(crate::ui::tooltip::text(crate::i18n::t("toast.dismiss")))
                    // Else the press takes the focus out of a field being typed in.
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    // The press goes on to the card, which closes the toast; a key press ends here.
                    .on_click(cx.listener(move |this, _, _, cx| this.dismiss_toast(id, cx)))
            }))
        })
        .when(live, |d| d.on_click(cx.listener(move |this, _, _, cx| this.dismiss_toast(id, cx))))
}

/// A button of toast `id`, which closes it and runs `a`.
fn toast_link(
    t: &crate::theme::Theme,
    key: (&'static str, u64),
    a: ToastAction,
    id: u64,
    live: bool,
    cx: &mut gpui::Context<super::Overlay>,
) -> gpui::AnyElement {
    use crate::theme::{Rgb, R_MD, S_2};
    use gpui::prelude::FluentBuilder as _;
    use gpui::*;
    let link = div()
        .id(key)
        .debug_selector(|| key.0.into())
        .flex_none()
        .flex()
        .items_center()
        .gap(px(crate::ui::tokens::S_1_5))
        .px(px(S_2))
        .rounded(px(R_MD))
        .squircle()
        .text_color(t.accent)
        .child(crate::ui::icon(a.icon, crate::ui::tokens::S_4, t.accent))
        .child(a.label.clone());
    let link = link.when(live, |l| {
        l.cursor_pointer().on_click(cx.listener(move |this, _, window, cx| {
            this.toasts.dismiss_fading(id, Some(&**cx));
            let arms = this.toasts.resume_due();
            this.arm_toasts(arms, cx);
            cx.notify();
            let run = a.run.clone();
            window.defer(cx, move |window, cx| run(window, cx));
        }))
    });
    let bg = ("toast-link-bg", id * 2 + u64::from(key.0 == "toast-never"));
    crate::motion::hover_bg(bg, link, Rgb::TRANSPARENT, t.accent_wash).into_any_element()
}
